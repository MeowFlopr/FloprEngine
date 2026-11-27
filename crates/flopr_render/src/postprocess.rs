use bytemuck::{Pod, Zeroable};
use flopr_core::{EngineWorld, EntityMeta, PointLight2D, PostProcessSettings};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct LightVertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

impl LightVertex {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LightVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct PostProcessUniform {
    texel_size: [f32; 2],
    bloom_intensity: f32,
    bloom_threshold: f32,
    vignette: f32,
    chromatic_aberration: f32,
    use_lightmap: f32,
    _pad: f32,
    tint: [f32; 4],
}

pub(crate) struct PostProcessPass {
    scene_texture: Option<wgpu::Texture>,
    scene_view: Option<wgpu::TextureView>,
    lightmap_texture: Option<wgpu::Texture>,
    lightmap_view: Option<wgpu::TextureView>,
    size: (u32, u32),
    target_format: wgpu::TextureFormat,
    light_pipeline: wgpu::RenderPipeline,
    light_vb: Option<wgpu::Buffer>,
    light_vb_cap: usize,
    light_ib: Option<wgpu::Buffer>,
    light_ib_cap: usize,
    post_pipeline: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_uniform_buf: wgpu::Buffer,
    post_sampler: wgpu::Sampler,
    post_bind_group: Option<wgpu::BindGroup>,
}

impl PostProcessPass {
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        camera_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let light_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_light2d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("light2d.wgsl").into()),
        });
        let light_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_light2d_layout"),
            bind_group_layouts: &[Some(camera_bgl)],
            immediate_size: 0,
        });
        let light_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let light_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_light2d_pipeline"),
            layout: Some(&light_layout),
            vertex: wgpu::VertexState {
                module: &light_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(LightVertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &light_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(light_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_postprocess_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("postprocess.wgsl").into()),
        });
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_postprocess_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<PostProcessUniform>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_postprocess_layout"),
            bind_group_layouts: &[Some(&post_bgl)],
            immediate_size: 0,
        });
        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_postprocess_pipeline"),
            layout: Some(&post_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let init_uniform = PostProcessUniform {
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            bloom_intensity: 0.0,
            bloom_threshold: 0.7,
            vignette: 0.0,
            chromatic_aberration: 0.0,
            use_lightmap: 0.0,
            _pad: 0.0,
            tint: [1.0, 1.0, 1.0, 0.0],
        };
        let post_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_postprocess_uniform"),
            contents: bytemuck::bytes_of(&init_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_postprocess_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            scene_texture: None,
            scene_view: None,
            lightmap_texture: None,
            lightmap_view: None,
            size: (0, 0),
            target_format,
            light_pipeline,
            light_vb: None,
            light_vb_cap: 0,
            light_ib: None,
            light_ib_cap: 0,
            post_pipeline,
            post_bgl,
            post_uniform_buf,
            post_sampler,
            post_bind_group: None,
        }
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) -> &wgpu::TextureView {
        let w = width.max(1);
        let h = height.max(1);
        if self.size != (w, h) || self.scene_view.is_none() || self.lightmap_view.is_none() {
            let scene_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_pp_scene_tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.target_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());

            let lm_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_pp_lightmap_tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let lm_view = lm_tex.create_view(&wgpu::TextureViewDescriptor::default());

            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flopr_postprocess_bg"),
                layout: &self.post_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.post_uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&scene_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&lm_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.post_sampler),
                    },
                ],
            });

            self.scene_texture = Some(scene_tex);
            self.scene_view = Some(scene_view);
            self.lightmap_texture = Some(lm_tex);
            self.lightmap_view = Some(lm_view);
            self.post_bind_group = Some(bg);
            self.size = (w, h);
        }
        self.scene_view.as_ref().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_lightmap_and_composite(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        camera_bg: &wgpu::BindGroup,
        world: &EngineWorld,
        width: u32,
        height: u32,
        viewport: [f32; 4],
        use_lightmap: bool,
        ambient: [f32; 4],
        pp: PostProcessSettings,
    ) {
        let vx = viewport[0].floor().clamp(0.0, width as f32) as u32;
        let vy = viewport[1].floor().clamp(0.0, height as f32) as u32;
        let vw = viewport[2]
            .ceil()
            .clamp(1.0, width.saturating_sub(vx).max(1) as f32) as u32;
        let vh = viewport[3]
            .ceil()
            .clamp(1.0, height.saturating_sub(vy).max(1) as f32) as u32;
        if use_lightmap {
            let mut verts = Vec::new();
            let mut inds = Vec::new();
            for (meta, light) in world.ecs.query::<(&EntityMeta, &PointLight2D)>().iter() {
                if !light.enabled || !world.is_entity_active_in_hierarchy(meta.id) {
                    continue;
                }
                let r = light.radius.max(1.0);
                let wt = world.world_transform(meta.id);
                let cx = wt.position[0];
                let cy = wt.position[1];
                let col = [
                    light.color[0].max(0.0),
                    light.color[1].max(0.0),
                    light.color[2].max(0.0),
                    light.intensity.max(0.0),
                ];
                let base = verts.len() as u32;
                verts.extend_from_slice(&[
                    LightVertex {
                        position: [cx - r, cy - r],
                        uv: [-1.0, -1.0],
                        color: col,
                    },
                    LightVertex {
                        position: [cx + r, cy - r],
                        uv: [1.0, -1.0],
                        color: col,
                    },
                    LightVertex {
                        position: [cx + r, cy + r],
                        uv: [1.0, 1.0],
                        color: col,
                    },
                    LightVertex {
                        position: [cx - r, cy + r],
                        uv: [-1.0, 1.0],
                        color: col,
                    },
                ]);
                inds.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }

            if !verts.is_empty() {
                let vb_bytes = bytemuck::cast_slice(&verts);
                if self.light_vb.is_none() || self.light_vb_cap < vb_bytes.len() {
                    let cap = vb_bytes.len().next_power_of_two().max(1024);
                    self.light_vb = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("flopr_light2d_vb"),
                        size: cap as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    self.light_vb_cap = cap;
                }
                if let Some(vb) = &self.light_vb {
                    queue.write_buffer(vb, 0, vb_bytes);
                }

                let ib_bytes = bytemuck::cast_slice(&inds);
                if self.light_ib.is_none() || self.light_ib_cap < ib_bytes.len() {
                    let cap = ib_bytes.len().next_power_of_two().max(512);
                    self.light_ib = Some(device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("flopr_light2d_ib"),
                        size: cap as u64,
                        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                    self.light_ib_cap = cap;
                }
                if let Some(ib) = &self.light_ib {
                    queue.write_buffer(ib, 0, ib_bytes);
                }
            }

            if let Some(lm_view) = &self.lightmap_view {
                let mut lpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("flopr_lightmap_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: lm_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: ambient[0] as f64,
                                g: ambient[1] as f64,
                                b: ambient[2] as f64,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                if !inds.is_empty()
                    && let (Some(vb), Some(ib)) = (&self.light_vb, &self.light_ib)
                {
                    lpass.set_viewport(
                        viewport[0],
                        viewport[1],
                        viewport[2].max(1.0),
                        viewport[3].max(1.0),
                        0.0,
                        1.0,
                    );
                    lpass.set_scissor_rect(vx, vy, vw, vh);
                    lpass.set_pipeline(&self.light_pipeline);
                    lpass.set_bind_group(0, camera_bg, &[]);
                    lpass.set_vertex_buffer(0, vb.slice(..));
                    lpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    lpass.draw_indexed(0..inds.len() as u32, 0, 0..1);
                }
            }
        }

        let uniform = PostProcessUniform {
            texel_size: [1.0 / width.max(1) as f32, 1.0 / height.max(1) as f32],
            bloom_intensity: pp.bloom_intensity,
            bloom_threshold: pp.bloom_threshold,
            vignette: pp.vignette,
            chromatic_aberration: pp.chromatic_aberration,
            use_lightmap: if use_lightmap { 1.0 } else { 0.0 },
            _pad: 0.0,
            tint: pp.tint,
        };
        queue.write_buffer(&self.post_uniform_buf, 0, bytemuck::bytes_of(&uniform));

        if let Some(bg) = &self.post_bind_group {
            let mut ppass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_postprocess_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            ppass.set_scissor_rect(vx, vy, vw, vh);
            ppass.set_pipeline(&self.post_pipeline);
            ppass.set_bind_group(0, bg, &[]);
            ppass.draw(0..3, 0..1);
        }
    }
}
