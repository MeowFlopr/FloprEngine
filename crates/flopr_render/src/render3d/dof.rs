use bytemuck::{Pod, Zeroable};
use flopr_core::Environment3D;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct DofUniform {
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    params: [f32; 4],
}

pub(crate) struct DofPass {
    bgl: wgpu::BindGroupLayout,
    pipe: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    size: (u32, u32),
    out_tex: Option<wgpu::Texture>,
    out_view: Option<wgpu::TextureView>,
    bg: Option<wgpu::BindGroup>,
}

impl DofPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_dof_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<DofUniform>() as u64),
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
                        sample_type: wgpu::TextureSampleType::Depth,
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

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_dof_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/dof.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_dof_layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_dof_pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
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

        let init_u = DofUniform {
            inv_view_proj: [[0.0; 4]; 4],
            camera_pos: [0.0; 4],
            params: [0.0; 4],
        };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_dof_uniform"),
            contents: bytemuck::bytes_of(&init_u),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_dof_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            bgl,
            pipe,
            uniform,
            sampler,
            size: (0, 0),
            out_tex: None,
            out_view: None,
            bg: None,
        }
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device, w: u32, h: u32) -> &wgpu::TextureView {
        let w = w.max(1);
        let h = h.max(1);
        if self.size != (w, h) || self.out_view.is_none() {
            self.size = (w, h);
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_dof_out_tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            self.out_view = Some(tex.create_view(&wgpu::TextureViewDescriptor::default()));
            self.out_tex = Some(tex);
            self.bg = None;
        }
        self.out_view.as_ref().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render<'a>(
        &'a mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        w: u32,
        h: u32,
        hdr_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        inv_view_proj: [[f32; 4]; 4],
        cam_pos: [f32; 3],
        env: &Environment3D,
    ) -> &'a wgpu::TextureView {
        let _ = self.ensure_targets(device, w, h);
        self.bg = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_dof_bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));

        let u = DofUniform {
            inv_view_proj,
            camera_pos: [
                cam_pos[0],
                cam_pos[1],
                cam_pos[2],
                env.dof_bokeh_radius.clamp(0.0, 24.0),
            ],
            params: [
                1.0 / w.max(1) as f32,
                1.0 / h.max(1) as f32,
                env.dof_focus_distance.max(0.1),
                env.dof_focus_range.max(0.25),
            ],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));

        let out_view = self.out_view.as_ref().unwrap();
        let bg = self.bg.as_ref().unwrap();
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flopr_dof_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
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
        rpass.set_pipeline(&self.pipe);
        rpass.set_bind_group(0, bg, &[]);
        rpass.draw(0..3, 0..1);
        out_view
    }
}
