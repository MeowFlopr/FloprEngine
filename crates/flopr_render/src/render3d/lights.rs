use super::culling::Frustum3D;
use super::debug_lines::{push_area_light_gizmo, push_light_gizmo};
use super::local_shadows::{LocalShadowJob, LocalShadowPass};
use super::types::{Light3DGpu, LightBufferGpu, LineVertex3D, MAX_LIGHTS_3D};
use crate::types::srgb_rgba_to_linear;
use flopr_core::{
    EngineWorld, EntityMeta, Light3D, LightKind3D, transform_forward, transform_right, transform_up,
};
use glam::Vec3;

pub(super) struct FrameLights {
    pub sun_dir: Vec3,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub shadows_enabled: bool,
    pub light_buf: LightBufferGpu,
    pub local_shadow_jobs: Vec<LocalShadowJob>,
}

fn emits(color: [f32; 3], intensity: f32) -> bool {
    intensity.is_finite()
        && intensity > 0.0
        && color.iter().all(|v| v.is_finite())
        && color.iter().any(|&v| v > 0.0)
}

fn sanitize_cone(kind: &mut LightKind3D) {
    if let LightKind3D::Spot {
        inner_cone_deg,
        outer_cone_deg,
        ..
    } = kind
    {
        // Keep the GPU falloff, shadow projection and visibility test on the same cone.
        let inner = if inner_cone_deg.is_nan() {
            0.0
        } else {
            inner_cone_deg.clamp(0.0, 88.5)
        };
        let outer = if outer_cone_deg.is_nan() {
            inner + 0.5
        } else {
            outer_cone_deg.clamp(inner + 0.5, 89.0)
        };
        *inner_cone_deg = inner;
        *outer_cone_deg = outer;
    }
}

struct LocalLightItem {
    id: u64,
    lgt: Light3D,
    pos: Vec3,
    fwd: Vec3,
    right_v: Vec3,
    up_v: Vec3,
    dist_sq: f32,
}

impl LocalLightItem {
    fn needs_shadow(&self) -> bool {
        self.lgt.cast_shadows
            && matches!(
                self.lgt.kind,
                LightKind3D::Point { .. } | LightKind3D::Spot { .. } | LightKind3D::Area { .. }
            )
    }

    fn shadow_priority(&self) -> f32 {
        self.lgt.intensity.max(0.0) / (1.0 + self.dist_sq * 0.08)
    }

    fn affects_frustum(&self, frustum: &Frustum3D) -> bool {
        let range = match self.lgt.kind {
            LightKind3D::Directional => return true,
            LightKind3D::Point { range }
            | LightKind3D::Spot { range, .. }
            | LightKind3D::Area { range, .. } => range,
        };
        if !range.is_finite() || !self.pos.is_finite() {
            return false;
        }
        let radius = range.max(0.01);
        match self.lgt.kind {
            LightKind3D::Directional => true,
            LightKind3D::Point { .. } => frustum.intersects_sphere(self.pos, radius),
            LightKind3D::Area { width, height, .. } => {
                let half_w = (width * 0.5).max(0.02);
                let half_h = (height * 0.5).max(0.02);
                frustum.planes.iter().all(|p| {
                    let n = p.truncate();
                    let extent =
                        n.dot(self.right_v).abs() * half_w + n.dot(self.up_v).abs() * half_h;
                    n.dot(self.pos) + p.w + extent + radius >= -1e-4
                })
            }
            LightKind3D::Spot { outer_cone_deg, .. } => {
                let (s, c) = outer_cone_deg.to_radians().sin_cos();
                frustum.planes.iter().all(|p| {
                    let n = p.truncate();
                    let dist = n.dot(self.pos) + p.w;
                    if dist >= 0.0 {
                        return true;
                    }
                    // Maximum projection of a finite spherical sector onto the inward normal.
                    let d = n.dot(self.fwd).clamp(-1.0, 1.0);
                    let reach = if d >= c {
                        1.0
                    } else {
                        (d * c + (1.0 - d * d).sqrt() * s).max(0.0)
                    };
                    dist + radius * reach >= -1e-4 * radius.max(1.0)
                })
            }
        }
    }
}

pub(super) fn gather_lights(
    world: &EngineWorld,
    frustum: &Frustum3D,
    cam_pos: Vec3,
    include_shadows_and_gtao: bool,
    show_camera_bounds: bool,
    debug_verts: &mut Vec<LineVertex3D>,
) -> FrameLights {
    let env = &world.env3d;
    let mut sun_dir = Vec3::from_array(env.sun_direction).normalize_or_zero();
    let mut sun_color = env.sun_color;
    let mut sun_intensity = env.sun_intensity;
    let mut shadows_enabled = include_shadows_and_gtao && env.shadows_enabled;

    let mut light_buf = LightBufferGpu::default();
    let mut light_count = 0usize;
    let mut primary_dir_found = false;
    let mut local_shadow_jobs: Vec<LocalShadowJob> = Vec::new();

    let mut local_lights: Vec<LocalLightItem> = Vec::new();

    for (meta, lgt) in world.ecs.query::<(&EntityMeta, &Light3D)>().iter() {
        if !lgt.enabled || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let primary = !primary_dir_found && matches!(lgt.kind, LightKind3D::Directional);
        let active = emits(lgt.color, lgt.intensity);
        if !active && !primary && !show_camera_bounds {
            continue;
        }
        let wt = world.world_transform(meta.id);
        let pos = Vec3::from_array(wt.position);
        let fwd = Vec3::from_array(transform_forward(&wt)).normalize_or_zero();
        let right_v = Vec3::from_array(transform_right(&wt)).normalize_or_zero();
        let up_v = Vec3::from_array(transform_up(&wt)).normalize_or_zero();

        if show_camera_bounds {
            match lgt.kind {
                LightKind3D::Area { width, height, .. } => {
                    push_area_light_gizmo(
                        debug_verts,
                        pos,
                        fwd,
                        right_v,
                        up_v,
                        width * 0.5,
                        height * 0.5,
                        lgt.color,
                    );
                }
                _ => {
                    let range = match lgt.kind {
                        LightKind3D::Point { range } | LightKind3D::Spot { range, .. } => range,
                        LightKind3D::Directional | LightKind3D::Area { .. } => 0.0,
                    };
                    push_light_gizmo(
                        debug_verts,
                        pos,
                        fwd,
                        lgt.color,
                        matches!(lgt.kind, LightKind3D::Directional),
                        range,
                    );
                }
            }
        }

        if primary {
            primary_dir_found = true;
            sun_dir = if fwd.length_squared() > 1e-5 {
                fwd
            } else {
                sun_dir
            };
            sun_color = lgt.color;
            sun_intensity = lgt.intensity;
            shadows_enabled = include_shadows_and_gtao && env.shadows_enabled && lgt.cast_shadows;
            continue;
        }

        if !active {
            continue;
        }
        let mut lgt = *lgt;
        sanitize_cone(&mut lgt.kind);
        let item = LocalLightItem {
            id: meta.id,
            lgt,
            pos,
            fwd: if fwd.length_squared() > 1e-5 {
                fwd
            } else {
                Vec3::NEG_Z
            },
            right_v,
            up_v,
            dist_sq: (pos - cam_pos).length_squared(),
        };
        if item.affects_frustum(frustum) {
            local_lights.push(item);
        }
    }

    if !emits(sun_color, sun_intensity) {
        sun_intensity = 0.0;
        if !sun_color.iter().all(|v| v.is_finite()) {
            sun_color = [0.0; 3];
        }
    }
    if sun_dir.length_squared() < 1e-6 {
        sun_dir = -Vec3::new(0.45, 0.82, 0.35).normalize();
    }
    shadows_enabled &= sun_intensity > 0.001;
    local_lights.sort_unstable_by(|a, b| {
        b.needs_shadow()
            .cmp(&a.needs_shadow())
            .then_with(|| b.shadow_priority().total_cmp(&a.shadow_priority()))
            .then_with(|| a.dist_sq.total_cmp(&b.dist_sq))
            .then_with(|| a.id.cmp(&b.id))
    });

    for item in local_lights {
        if light_count >= MAX_LIGHTS_3D {
            break;
        }
        let lgt = &item.lgt;
        let lin_col = srgb_rgba_to_linear([lgt.color[0], lgt.color[1], lgt.color[2], 1.0]);
        let shadow_slot = if include_shadows_and_gtao && env.shadows_enabled && item.needs_shadow()
        {
            LocalShadowPass::build_jobs_for_light(
                lgt.kind,
                item.pos,
                item.fwd,
                lgt.shadow_bias.max(0.0001),
                &mut local_shadow_jobs,
            )
        } else {
            -1.0
        };
        let (kind_f, range, inner_c, outer_c, area_r, area_u) = match lgt.kind {
            LightKind3D::Directional => (0.0, 0.0, 0.0, 0.0, [0.0; 4], [0.0; 4]),
            LightKind3D::Point { range } => (1.0, range, 0.0, 0.0, [0.0; 4], [0.0; 4]),
            LightKind3D::Spot {
                range,
                inner_cone_deg,
                outer_cone_deg,
            } => (
                2.0,
                range,
                inner_cone_deg.to_radians().cos(),
                outer_cone_deg.to_radians().cos(),
                [0.0; 4],
                [0.0; 4],
            ),
            LightKind3D::Area {
                width,
                height,
                range,
                double_sided,
            } => (
                3.0,
                range,
                if double_sided { 1.0 } else { 0.0 },
                0.0,
                [
                    item.right_v.x,
                    item.right_v.y,
                    item.right_v.z,
                    (width * 0.5).max(0.02),
                ],
                [
                    item.up_v.x,
                    item.up_v.y,
                    item.up_v.z,
                    (height * 0.5).max(0.02),
                ],
            ),
        };
        light_buf.items[light_count] = Light3DGpu {
            pos_range: [item.pos.x, item.pos.y, item.pos.z, range],
            dir_kind: [item.fwd.x, item.fwd.y, item.fwd.z, kind_f],
            color_int: [
                lin_col[0] * lgt.intensity,
                lin_col[1] * lgt.intensity,
                lin_col[2] * lgt.intensity,
                inner_c,
            ],
            spot_params: [
                outer_c,
                shadow_slot,
                lgt.shadow_bias.max(0.0001),
                lgt.volumetric.max(0.0),
            ],
            area_right_hw: area_r,
            area_up_hh: area_u,
        };
        light_count += 1;
    }
    light_buf.count[0] = light_count as u32;
    FrameLights {
        sun_dir,
        sun_color,
        sun_intensity,
        shadows_enabled,
        light_buf,
        local_shadow_jobs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::EntityData;
    use glam::Mat4;

    fn add_light(world: &mut EngineWorld, pos: [f32; 3], kind: LightKind3D, intensity: f32) {
        let mut data = EntityData::new_empty(0, "Test light");
        data.transform.position = pos;
        data.light3d = Some(Light3D {
            kind,
            intensity,
            color: [1.0; 3],
            cast_shadows: true,
            enabled: true,
            ..Default::default()
        });
        world.spawn_from_data(data);
    }

    fn frame(world: &EngineWorld, shadows: bool) -> FrameLights {
        gather_lights(
            world,
            &Frustum3D::from_view_proj(Mat4::IDENTITY),
            Vec3::ZERO,
            shadows,
            false,
            &mut Vec::new(),
        )
    }

    fn spot(inner_cone_deg: f32, outer_cone_deg: f32) -> LightKind3D {
        LightKind3D::Spot {
            range: 8.0,
            inner_cone_deg,
            outer_cone_deg,
        }
    }

    #[test]
    fn dark_and_backward_lamps_cannot_starve_a_visible_spot() {
        let mut world = EngineWorld::new();
        world.env3d.sun_intensity = 4.0;
        world.env3d.shadows_enabled = true;
        add_light(&mut world, [0.0; 3], LightKind3D::Directional, 0.0);
        for _ in 0..MAX_LIGHTS_3D {
            add_light(
                &mut world,
                [0.0, 0.0, 0.1],
                LightKind3D::Point { range: 12.0 },
                0.0,
            );
            add_light(&mut world, [0.0, 0.0, -0.5], spot(20.0, 40.0), 3.0);
        }
        add_light(&mut world, [0.0, 0.0, 2.0], spot(20.0, 40.0), 3.0);
        let lit = frame(&world, true);
        assert_eq!(lit.sun_intensity, 0.0);
        assert!(!lit.shadows_enabled);
        assert_eq!(lit.light_buf.count[0], 1);
        assert_eq!(lit.light_buf.items[0].spot_params[1], 0.0);
        assert_eq!(lit.local_shadow_jobs.len(), 1);
        let offscreen = frame(&world, false);
        assert_eq!(offscreen.light_buf.count[0], 1);
        assert_eq!(offscreen.light_buf.items[0].spot_params[1], -1.0);
        assert!(offscreen.local_shadow_jobs.is_empty());
    }

    #[test]
    fn area_and_spot_extents_are_not_reduced_to_emitter_position() {
        let mut world = EngineWorld::new();
        let area = LightKind3D::Area {
            range: 0.1,
            width: 4.0,
            height: 1.0,
            double_sided: true,
        };
        add_light(&mut world, [2.95, 0.0, 0.5], area, 1.0);
        add_light(&mut world, [3.2, 0.0, 0.5], area, 1.0);
        add_light(&mut world, [1.5, 0.0, 2.0], spot(15.0, 35.0), 1.0);
        add_light(&mut world, [8.0, 0.0, 1.0], spot(15.0, 35.0), 1.0);
        let lit = frame(&world, true);
        assert_eq!(lit.light_buf.count[0], 2);
        let gpu = &lit.light_buf.items;
        assert_eq!(gpu[0].pos_range[0], 1.5);
        assert_eq!(gpu[1].pos_range[0], 2.95);
    }

    #[test]
    fn invalid_or_reversed_cones_have_consistent_finite_shadow_projection() {
        for (inner, outer) in [(90.0, 95.0), (50.0, 10.0), (f32::NAN, f32::NAN), (0.0, 0.5)] {
            let mut world = EngineWorld::new();
            world.env3d.shadows_enabled = true;
            add_light(&mut world, [0.0, 0.0, 0.0], spot(inner, outer), 1.0);
            let lit = frame(&world, true);
            let lamp = &lit.light_buf.items[0];
            let outer_cos = lamp.spot_params[0];
            assert!(lamp.color_int[3] > outer_cos && outer_cos > 0.0);
            let shadow = &lit.local_shadow_jobs[0];
            assert!(shadow.vp.is_finite());
            let half_angle = outer_cos.acos();
            let edge = Vec3::new(half_angle.tan(), 0.0, -1.0);
            let ndc = shadow.vp.project_point3(edge);
            assert!(
                (ndc.x - 1.0).abs() < 0.002,
                "shadow projection diverged: {ndc:?}"
            );
        }
    }

    #[test]
    fn active_lights_respect_gpu_limits_and_nearest_first() {
        let mut world = EngineWorld::new();
        world.env3d.shadows_enabled = true;
        for i in (0..MAX_LIGHTS_3D + 3).rev() {
            add_light(&mut world, [0.0, 0.0, i as f32 * 0.01], spot(2.0, 3.0), 1.0);
        }
        let lit = frame(&world, true);
        let layers = super::super::types::MAX_LOCAL_SHADOW_LAYERS;
        assert_eq!(lit.light_buf.count[0] as usize, MAX_LIGHTS_3D);
        assert_eq!(lit.local_shadow_jobs.len(), layers);
        for (i, lamp) in lit.light_buf.items.iter().enumerate() {
            assert_eq!(lamp.pos_range[2], i as f32 * 0.01);
            assert_eq!(
                lamp.spot_params[1],
                if i < layers { i as f32 } else { -1.0 }
            );
        }
    }
}
