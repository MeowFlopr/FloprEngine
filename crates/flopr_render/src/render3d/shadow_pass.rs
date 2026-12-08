use crate::render3d::types::{
    SHADOW_CASCADE_COUNT, SHADOW_MAP_SIZE, ShadowCamUniformGpu, ShadowUniformGpu, Vertex3DGpu,
};
use glam::{
    Mat4, Vec3, Vec4,
    camera::rh::{
        proj::directx::{orthographic, perspective},
        view::look_at_mat4,
    },
};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

pub(crate) struct ShadowDrawRef<'a> {
    pub vertex_buffer: &'a wgpu::Buffer,
    pub index_buffer: &'a wgpu::Buffer,
    pub index_count: u32,
    pub instance_range: std::ops::Range<u32>,
}

pub(crate) struct ShadowPass {
    pub _shadow_texture: wgpu::Texture,
    pub shadow_array_view: wgpu::TextureView,
    pub shadow_sampler: wgpu::Sampler,
    cascade_views: [wgpu::TextureView; SHADOW_CASCADE_COUNT],
    cascade_cam_buffers: [wgpu::Buffer; SHADOW_CASCADE_COUNT],
    cascade_cam_bgs: [wgpu::BindGroup; SHADOW_CASCADE_COUNT],
    pipeline: wgpu::RenderPipeline,
    pipeline_double_sided: wgpu::RenderPipeline,
}

impl ShadowPass {
    pub fn new(device: &wgpu::Device, object_bgl: &wgpu::BindGroupLayout) -> Self {
        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_csm_shadow_map"),
            size: wgpu::Extent3d {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth_or_array_layers: SHADOW_CASCADE_COUNT as u32,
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

        let cascade_views = std::array::from_fn(|i| {
            shadow_texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });

        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_csm_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_shadow_cam_bgl"),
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
        let cascade_cam_buffers = std::array::from_fn(|i| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("flopr_shadow_cam_buf_{i}")),
                contents: bytemuck::bytes_of(&init_u),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        });
        let cascade_cam_bgs = std::array::from_fn(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("flopr_shadow_cam_bg_{i}")),
                layout: &cam_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cascade_cam_buffers[i].as_entire_binding(),
                }],
            })
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_shadow_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/shadow.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_shadow_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(object_bgl)],
            immediate_size: 0,
        });

        let mk_pipe = |cull: Option<wgpu::Face>, lbl: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(lbl),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(Vertex3DGpu::layout())],
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 1.8,
                        clamp: 0.0,
                    },
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let pipeline = mk_pipe(Some(wgpu::Face::Front), "flopr_shadow_pipeline");
        let pipeline_double_sided = mk_pipe(None, "flopr_shadow_ds_pipeline");

        Self {
            _shadow_texture: shadow_texture,
            shadow_array_view,
            shadow_sampler,
            cascade_views,
            cascade_cam_buffers,
            cascade_cam_bgs,
            pipeline,
            pipeline_double_sided,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compute_cascades(
        &self,
        cam_view: Mat4,
        fov_rad: f32,
        aspect: f32,
        near: f32,
        shadow_distance: f32,
        shadow_bias: f32,
        sun_dir: Vec3,
    ) -> ShadowUniformGpu {
        let max_d = shadow_distance.max(2.5);
        let splits = [
            (near + max_d * 0.18).max(near + 0.8),
            (near + max_d * 0.46).max(near + 2.2),
            max_d,
        ];
        let ranges = [(near, splits[0]), (splits[0] * 0.9, splits[1]), (splits[1] * 0.9, splits[2])];
        let to_sun = -sun_dir.normalize_or_zero();
        let to_sun = if to_sun.length_squared() < 1e-6 {
            Vec3::new(0.4, 0.85, 0.35).normalize()
        } else {
            to_sun
        };
        let up = if to_sun.y.abs() > 0.98 {
            Vec3::Z
        } else {
            Vec3::Y
        };

        let mut light_vp = [[[0.0; 4]; 4]; SHADOW_CASCADE_COUNT];
        for (i, &(c_near, c_far)) in ranges.iter().enumerate() {
            let proj = perspective(fov_rad, aspect, c_near.max(0.05), c_far.max(c_near + 1.0));
            let inv_vp = (proj * cam_view).inverse();
            let mut center = Vec3::ZERO;
            let mut corners = [Vec3::ZERO; 8];
            let mut k = 0;
            for x in [-1.0_f32, 1.0] {
                for y in [-1.0_f32, 1.0] {
                    for z in [0.0_f32, 1.0] {
                        let pt = inv_vp * Vec4::new(x, y, z, 1.0);
                        let w = pt.truncate() / pt.w.max(1e-5);
                        corners[k] = w;
                        center += w;
                        k += 1;
                    }
                }
            }
            center /= 8.0;
            let mut radius = 0.0_f32;
            for c in corners {
                radius = radius.max((c - center).length());
            }
            radius = (radius * 16.0).ceil() / 16.0;
            let radius = radius.max(0.5);

            let texel_size = (radius * 2.0) / SHADOW_MAP_SIZE as f32;
            let temp_view = look_at_mat4(center + to_sun, center, up);
            let mut light_center = temp_view.transform_point3(center);
            light_center.x = (light_center.x / texel_size).floor() * texel_size;
            light_center.y = (light_center.y / texel_size).floor() * texel_size;
            let snapped_center = temp_view.inverse().transform_point3(light_center);

            let pullback = 80.0;
            let eye = snapped_center + to_sun * (radius + pullback);
            let light_view = look_at_mat4(eye, snapped_center, up);
            let light_proj = orthographic(
                -radius,
                radius,
                -radius,
                radius,
                0.5,
                pullback + radius * 2.0 + 40.0,
            );
            light_vp[i] = (light_proj * light_view).to_cols_array_2d();
        }

        ShadowUniformGpu {
            light_vp,
            splits: [splits[0], splits[1], splits[2], shadow_bias],
        }
    }

    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        object_bg: &wgpu::BindGroup,
        shadow_uniform: &ShadowUniformGpu,
        draws: &[(ShadowDrawRef<'_>, bool)],
    ) {
        for i in 0..SHADOW_CASCADE_COUNT {
            let cam_u = ShadowCamUniformGpu {
                light_vp: shadow_uniform.light_vp[i],
            };
            queue.write_buffer(&self.cascade_cam_buffers[i], 0, bytemuck::bytes_of(&cam_u));

            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_csm_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.cascade_views[i],
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            if draws.is_empty() {
                continue;
            }
            rpass.set_bind_group(0, &self.cascade_cam_bgs[i], &[]);
            rpass.set_bind_group(1, object_bg, &[]);
            let mut last_ds: Option<bool> = None;
            for (d, double_sided) in draws {
                if last_ds != Some(*double_sided) {
                    rpass.set_pipeline(if *double_sided {
                        &self.pipeline_double_sided
                    } else {
                        &self.pipeline
                    });
                    last_ds = Some(*double_sided);
                }
                rpass.set_vertex_buffer(0, d.vertex_buffer.slice(..));
                rpass.set_index_buffer(d.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..d.index_count, 0, d.instance_range.clone());
            }
        }
    }
}
