use crate::render3d::shadow_pass::{
    MaskedShadowDrawRef, ShadowDrawRef, create_depth_shadow_pipeline, draw_shadow_pass_items,
};
use crate::render3d::types::{
    LOCAL_SHADOW_SIZE, LocalShadowUniformGpu, MAX_LOCAL_SHADOW_LAYERS, ShadowCamUniformGpu,
};
use flopr_core::LightKind3D;
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx::perspective, view::look_at_mat4},
};
use std::f32::consts::FRAC_PI_2;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[derive(Clone, Copy)]
pub(crate) struct LocalShadowJob {
    pub vp: Mat4,
    pub bias: f32,
    pub range: f32,
    pub kind: f32,
}

const POINT_FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::NEG_Y),
    (Vec3::NEG_X, Vec3::NEG_Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::NEG_Z),
    (Vec3::Z, Vec3::NEG_Y),
    (Vec3::NEG_Z, Vec3::NEG_Y),
];

pub(crate) struct LocalShadowPass {
    pub _shadow_texture: wgpu::Texture,
    pub shadow_array_view: wgpu::TextureView,
    layer_views: Vec<wgpu::TextureView>,
    layer_cam_buffers: Vec<wgpu::Buffer>,
    layer_cam_bgs: Vec<wgpu::BindGroup>,
    pipeline: wgpu::RenderPipeline,
    pipeline_double_sided: wgpu::RenderPipeline,
    pipeline_masked: wgpu::RenderPipeline,
    pipeline_masked_double_sided: wgpu::RenderPipeline,
}

impl LocalShadowPass {
    pub fn new(
        device: &wgpu::Device,
        object_bgl: &wgpu::BindGroupLayout,
        material_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_local_shadow_map"),
            size: wgpu::Extent3d {
                width: LOCAL_SHADOW_SIZE,
                height: LOCAL_SHADOW_SIZE,
                depth_or_array_layers: MAX_LOCAL_SHADOW_LAYERS as u32,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        let shadow_array_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let layer_views: Vec<wgpu::TextureView> = (0..MAX_LOCAL_SHADOW_LAYERS)
            .map(|i| {
                shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();

        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_local_shadow_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(
                        std::mem::size_of::<ShadowCamUniformGpu>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let init_u = ShadowCamUniformGpu {
            light_vp: Mat4::IDENTITY.to_cols_array_2d(),
        };
        let layer_cam_buffers: Vec<wgpu::Buffer> = (0..MAX_LOCAL_SHADOW_LAYERS)
            .map(|i| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&format!("flopr_local_shadow_buf_{i}")),
                    contents: bytemuck::bytes_of(&init_u),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                })
            })
            .collect();
        let layer_cam_bgs: Vec<wgpu::BindGroup> = (0..MAX_LOCAL_SHADOW_LAYERS)
            .map(|i| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("flopr_local_shadow_bg_{i}")),
                    layout: &cam_bgl,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: layer_cam_buffers[i].as_entire_binding(),
                    }],
                })
            })
            .collect();

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_local_shadow_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/shadow.wgsl").into()),
        });
        let masked_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_local_shadow_masked_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/shadow_masked.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_local_shadow_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(object_bgl)],
            immediate_size: 0,
        });
        let masked_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_local_shadow_masked_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(object_bgl), Some(material_bgl)],
            immediate_size: 0,
        });

        let pipeline = create_depth_shadow_pipeline(
            device,
            &layout,
            &shader,
            false,
            Some(wgpu::Face::Back),
            1.6,
            "flopr_local_shadow_pipe",
        );
        let pipeline_double_sided = create_depth_shadow_pipeline(
            device,
            &layout,
            &shader,
            false,
            None,
            1.6,
            "flopr_local_shadow_ds_pipe",
        );
        let pipeline_masked = create_depth_shadow_pipeline(
            device,
            &masked_layout,
            &masked_shader,
            true,
            Some(wgpu::Face::Back),
            1.6,
            "flopr_local_shadow_masked_pipe",
        );
        let pipeline_masked_double_sided = create_depth_shadow_pipeline(
            device,
            &masked_layout,
            &masked_shader,
            true,
            None,
            1.6,
            "flopr_local_shadow_masked_ds_pipe",
        );

        Self {
            _shadow_texture: shadow_texture,
            shadow_array_view,
            layer_views,
            layer_cam_buffers,
            layer_cam_bgs,
            pipeline,
            pipeline_double_sided,
            pipeline_masked,
            pipeline_masked_double_sided,
        }
    }

    pub fn build_jobs_for_light(
        kind: LightKind3D,
        pos: Vec3,
        dir: Vec3,
        bias: f32,
        out_jobs: &mut Vec<LocalShadowJob>,
    ) -> f32 {
        match kind {
            LightKind3D::Spot {
                range,
                outer_cone_deg,
                ..
            } => {
                if out_jobs.len() >= MAX_LOCAL_SHADOW_LAYERS {
                    return -1.0;
                }
                let slot = out_jobs.len() as f32;
                let fwd = dir.normalize_or_zero();
                let fwd = if fwd.length_squared() < 1e-6 {
                    Vec3::NEG_Z
                } else {
                    fwd
                };
                let up = if fwd.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
                let view = look_at_mat4(pos, pos + fwd, up);
                let fov = (outer_cone_deg * 2.0).clamp(1.0, 178.0).to_radians();
                let proj = perspective(fov, 1.0, 0.08, range.max(0.5));
                out_jobs.push(LocalShadowJob {
                    vp: proj * view,
                    bias,
                    range: range.max(0.5),
                    kind: 2.0,
                });
                slot
            }
            LightKind3D::Point { range } => {
                if out_jobs.len() + 6 > MAX_LOCAL_SHADOW_LAYERS {
                    return -1.0;
                }
                let base_slot = out_jobs.len() as f32;
                let proj = perspective(FRAC_PI_2, 1.0, 0.08, range.max(0.5));
                for &(face_dir, face_up) in &POINT_FACES {
                    let view = look_at_mat4(pos, pos + face_dir, face_up);
                    out_jobs.push(LocalShadowJob {
                        vp: proj * view,
                        bias,
                        range: range.max(0.5),
                        kind: 1.0,
                    });
                }
                base_slot
            }
            LightKind3D::Area {
                width,
                height,
                range,
                ..
            } => {
                if out_jobs.len() >= MAX_LOCAL_SHADOW_LAYERS {
                    return -1.0;
                }
                let slot = out_jobs.len() as f32;
                let fwd = dir.normalize_or_zero();
                let fwd = if fwd.length_squared() < 1e-6 {
                    Vec3::NEG_Y
                } else {
                    fwd
                };
                let up = if fwd.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
                let max_ext = width.max(height).max(0.5);
                let pullback = (max_ext * 0.65).max(0.6);
                let view = look_at_mat4(pos - fwd * pullback, pos + fwd, up);
                let fov = 110.0_f32.to_radians();
                let proj = perspective(fov, 1.0, 0.1, (range + pullback).max(1.0));
                out_jobs.push(LocalShadowJob {
                    vp: proj * view,
                    bias,
                    range: range.max(0.5),
                    kind: 3.0,
                });
                slot
            }
            LightKind3D::Directional => -1.0,
        }
    }

    pub fn make_uniform(jobs: &[LocalShadowJob]) -> LocalShadowUniformGpu {
        let mut u = LocalShadowUniformGpu::default();
        for (i, job) in jobs.iter().take(MAX_LOCAL_SHADOW_LAYERS).enumerate() {
            u.light_vp[i] = job.vp.to_cols_array_2d();
            u.params[i] = [job.bias, job.range, job.kind, 1.0];
        }
        u
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_layer(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        object_bg: &wgpu::BindGroup,
        layer_idx: usize,
        job: &LocalShadowJob,
        draws: &[(ShadowDrawRef<'_>, bool)],
        masked_draws: &[MaskedShadowDrawRef<'_>],
    ) {
        if layer_idx >= MAX_LOCAL_SHADOW_LAYERS {
            return;
        }
        let cam_u = ShadowCamUniformGpu {
            light_vp: job.vp.to_cols_array_2d(),
        };
        queue.write_buffer(&self.layer_cam_buffers[layer_idx], 0, bytemuck::bytes_of(&cam_u));

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flopr_local_shadow_pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.layer_views[layer_idx],
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });

        draw_shadow_pass_items(
            &mut rpass,
            &self.layer_cam_bgs[layer_idx],
            object_bg,
            &self.pipeline,
            &self.pipeline_double_sided,
            &self.pipeline_masked,
            &self.pipeline_masked_double_sided,
            draws,
            masked_draws,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    #[test]
    fn spot_and_point_local_shadow_jobs_allocate_and_project_faces() {
        let mut jobs = Vec::new();
        let spot_slot = LocalShadowPass::build_jobs_for_light(
            LightKind3D::Spot {
                range: 20.0,
                inner_cone_deg: 15.0,
                outer_cone_deg: 35.0,
            },
            Vec3::new(0.0, 4.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            0.0015,
            &mut jobs,
        );
        assert_eq!(spot_slot, 0.0);
        assert_eq!(jobs.len(), 1);

        let pt_pos = Vec3::new(1.0, 2.0, -1.0);
        let pt_slot = LocalShadowPass::build_jobs_for_light(
            LightKind3D::Point { range: 16.0 },
            pt_pos,
            Vec3::ZERO,
            0.002,
            &mut jobs,
        );
        assert_eq!(pt_slot, 1.0);
        assert_eq!(jobs.len(), 7);

        let face_offsets = [
            Vec3::X * 2.0,
            Vec3::NEG_X * 2.0,
            Vec3::Y * 2.0,
            Vec3::NEG_Y * 2.0,
            Vec3::Z * 2.0,
            Vec3::NEG_Z * 2.0,
        ];
        for (idx, off) in face_offsets.iter().enumerate() {
            let world_p = pt_pos + *off;
            let clip = jobs[1 + idx].vp * Vec4::from((world_p, 1.0));
            let ndc = clip.truncate() / clip.w;
            assert!(ndc.x.abs() < 1e-4, "face {idx} x={}", ndc.x);
            assert!(ndc.y.abs() < 1e-4, "face {idx} y={}", ndc.y);
            assert!(ndc.z > 0.0 && ndc.z < 1.0, "face {idx} z={}", ndc.z);
        }

        let area_slot = LocalShadowPass::build_jobs_for_light(
            LightKind3D::Area {
                width: 3.0,
                height: 1.5,
                range: 14.0,
                double_sided: false,
            },
            Vec3::new(0.0, 3.0, 0.0),
            Vec3::NEG_Y,
            0.0015,
            &mut jobs,
        );
        assert_eq!(area_slot, 7.0);
        assert_eq!(jobs.len(), 8);

        let mut filled = Vec::new();
        for i in 0..MAX_LOCAL_SHADOW_LAYERS {
            let s = LocalShadowPass::build_jobs_for_light(
                LightKind3D::Spot {
                    range: 10.0,
                    inner_cone_deg: 15.0,
                    outer_cone_deg: 35.0,
                },
                Vec3::new(i as f32, 2.0, 0.0),
                Vec3::NEG_Y,
                0.0015,
                &mut filled,
            );
            assert_eq!(s, i as f32);
        }
        let overflow_pt = LocalShadowPass::build_jobs_for_light(
            LightKind3D::Point { range: 10.0 },
            Vec3::ZERO,
            Vec3::ZERO,
            0.002,
            &mut filled,
        );
        assert_eq!(overflow_pt, -1.0);
    }
}
