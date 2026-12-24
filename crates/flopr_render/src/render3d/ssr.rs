use crate::render3d::types::{Camera3DUniform, Vertex3DGpu};
use bytemuck::{Pod, Zeroable};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct SsrUniform {
    params: [f32; 4],
}

pub(crate) struct SsrDrawRef<'a> {
    pub vertex_buffer: &'a wgpu::Buffer,
    pub index_buffer: &'a wgpu::Buffer,
    pub index_count: u32,
    pub instance_range: std::ops::Range<u32>,
    pub mat_bg: &'a wgpu::BindGroup,
    pub double_sided: bool,
}

pub(crate) struct SsrPass {
    cam_bg: wgpu::BindGroup,
    props_pipe: wgpu::RenderPipeline,
    props_ds_pipe: wgpu::RenderPipeline,
    ssr_bgl: wgpu::BindGroupLayout,
    ssr_pipe: wgpu::RenderPipeline,
    comp_bgl: wgpu::BindGroupLayout,
    comp_pipe: wgpu::RenderPipeline,
    ssr_u_buf: wgpu::Buffer,
    sampler: wgpu::Sampler,
    size: (u32, u32),
    props_tex: Option<wgpu::Texture>,
    props_view: Option<wgpu::TextureView>,
    props_depth_tex: Option<wgpu::Texture>,
    props_depth_view: Option<wgpu::TextureView>,
    ssr_tex: Option<wgpu::Texture>,
    ssr_view: Option<wgpu::TextureView>,
    comp_bg: Option<wgpu::BindGroup>,
}

impl SsrPass {
    pub fn new(
        device: &wgpu::Device,
        cam_buffer: &wgpu::Buffer,
        object_bgl: &wgpu::BindGroupLayout,
        material_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_ssr_cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(
                        std::mem::size_of::<Camera3DUniform>() as u64,
                    ),
                },
                count: None,
            }],
        });
        let cam_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_ssr_cam_bg"),
            layout: &cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            }],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_ssr_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/ssr.wgsl").into()),
        });

        let props_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_ssr_props_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(object_bgl), Some(material_bgl)],
            immediate_size: 0,
        });
        let mk_props = |cull: Option<wgpu::Face>, lbl: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(lbl),
                layout: Some(&props_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_props"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(Vertex3DGpu::layout())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_props"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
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
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let props_pipe = mk_props(Some(wgpu::Face::Back), "flopr_ssr_props");
        let props_ds_pipe = mk_props(None, "flopr_ssr_props_ds");

        let ssr_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_ssr_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<Camera3DUniform>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<SsrUniform>() as u64),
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let ssr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_ssr_layout"),
            bind_group_layouts: &[Some(&ssr_bgl)],
            immediate_size: 0,
        });
        let ssr_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_ssr_pipe"),
            layout: Some(&ssr_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_ssr"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let comp_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_ssr_comp_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let comp_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_ssr_comp_layout"),
            bind_group_layouts: &[Some(&comp_bgl)],
            immediate_size: 0,
        });
        let comp_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_ssr_comp_pipe"),
            layout: Some(&comp_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_composite"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let ssr_u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_ssr_u"),
            contents: bytemuck::bytes_of(&SsrUniform {
                params: [0.75, 24.0, 0.35, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_ssr_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            cam_bg,
            props_pipe,
            props_ds_pipe,
            ssr_bgl,
            ssr_pipe,
            comp_bgl,
            comp_pipe,
            ssr_u_buf,
            sampler,
            size: (0, 0),
            props_tex: None,
            props_view: None,
            props_depth_tex: None,
            props_depth_view: None,
            ssr_tex: None,
            ssr_view: None,
            comp_bg: None,
        }
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        let w = w.max(1);
        let h = h.max(1);
        if self.size == (w, h) && self.ssr_view.is_some() {
            return;
        }
        let hw = (w / 2).max(1);
        let hh = (h / 2).max(1);
        let mk_rgba16 = |tw: u32, th: u32, lbl: &str| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(lbl),
                size: wgpu::Extent3d {
                    width: tw,
                    height: th,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            (t, v)
        };
        let (pt, pv) = mk_rgba16(hw, hh, "flopr_ssr_props_tex");
        let (st, sv) = mk_rgba16(hw, hh, "flopr_ssr_tex");
        let dt = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_ssr_props_depth"),
            size: wgpu::Extent3d {
                width: hw,
                height: hh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let dv = dt.create_view(&wgpu::TextureViewDescriptor::default());
        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_ssr_comp_bg"),
            layout: &self.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&sv),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.props_tex = Some(pt);
        self.props_view = Some(pv);
        self.props_depth_tex = Some(dt);
        self.props_depth_view = Some(dv);
        self.ssr_tex = Some(st);
        self.ssr_view = Some(sv);
        self.comp_bg = Some(comp_bg);
        self.size = (w, h);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_and_composite(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        w: u32,
        h: u32,
        intensity: f32,
        cam_buffer: &wgpu::Buffer,
        hdr_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        object_bg: &wgpu::BindGroup,
        draws: &[SsrDrawRef<'_>],
    ) {
        if intensity <= 0.001 || draws.is_empty() {
            return;
        }
        self.ensure_targets(device, w, h);
        let (Some(pv), Some(pdv), Some(sv), Some(comp_bg)) = (
            &self.props_view,
            &self.props_depth_view,
            &self.ssr_view,
            &self.comp_bg,
        ) else {
            return;
        };

        queue.write_buffer(
            &self.ssr_u_buf,
            0,
            bytemuck::bytes_of(&SsrUniform {
                params: [intensity.clamp(0.0, 2.0), 24.0, 0.35, 0.0],
            }),
        );

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_ssr_props_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: pv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: -1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: pdv,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rpass.set_bind_group(0, &self.cam_bg, &[]);
            rpass.set_bind_group(1, object_bg, &[]);
            let mut last_ds: Option<bool> = None;
            for d in draws {
                if last_ds != Some(d.double_sided) {
                    rpass.set_pipeline(if d.double_sided {
                        &self.props_ds_pipe
                    } else {
                        &self.props_pipe
                    });
                    last_ds = Some(d.double_sided);
                }
                rpass.set_bind_group(2, d.mat_bg, &[]);
                rpass.set_vertex_buffer(0, d.vertex_buffer.slice(..));
                rpass.set_index_buffer(d.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..d.index_count, 0, d.instance_range.clone());
            }
        }

        let ssr_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_ssr_bg"),
            layout: &self.ssr_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.ssr_u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(pv),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_ssr_raymarch"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: sv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(&self.ssr_pipe);
            rpass.set_bind_group(0, &ssr_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_ssr_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: hdr_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(&self.comp_pipe);
            rpass.set_bind_group(0, comp_bg, &[]);
            rpass.draw(0..3, 0..1);
        }
    }
}
