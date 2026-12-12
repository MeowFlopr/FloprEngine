use bytemuck::{Pod, Zeroable};
use flopr_core::Environment3D;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct BlurUniform {
    texel_dir: [f32; 4],
}

pub(crate) struct VolumetricPass {
    depth_bgl: wgpu::BindGroupLayout,
    blur_bgl: wgpu::BindGroupLayout,
    vol_pipe: wgpu::RenderPipeline,
    blur_pipe: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    fallback_view: wgpu::TextureView,
    blur_u_h: wgpu::Buffer,
    blur_u_v: wgpu::Buffer,
    size: (u32, u32),
    raw_tex: Option<wgpu::Texture>,
    raw_view: Option<wgpu::TextureView>,
    blur_x_tex: Option<wgpu::Texture>,
    blur_x_view: Option<wgpu::TextureView>,
    final_tex: Option<wgpu::Texture>,
    final_view: Option<wgpu::TextureView>,
    depth_bg: Option<wgpu::BindGroup>,
    blur_h_bg: Option<wgpu::BindGroup>,
    blur_v_bg: Option<wgpu::BindGroup>,
    active_last_frame: bool,
}

impl VolumetricPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let depth_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_vol_depth_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_vol_blur_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<BlurUniform>() as u64),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_volumetric_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/volumetric.wgsl").into()),
        });

        let vol_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_vol_layout"),
            bind_group_layouts: &[Some(scene_bgl), Some(&depth_bgl)],
            immediate_size: 0,
        });
        let blur_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_vol_blur_layout"),
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });

        let mk_pipe = |layout: &wgpu::PipelineLayout, entry: &str, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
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
            })
        };

        let vol_pipe = mk_pipe(&vol_layout, "fs_volumetric", "flopr_vol_pipe");
        let blur_pipe = mk_pipe(&blur_layout, "fs_blur", "flopr_vol_blur_pipe");

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_vol_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let fallback_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_vol_fallback"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &fallback_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[0u8; 8],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let fallback_view = fallback_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let init_bu = BlurUniform {
            texel_dir: [0.0; 4],
        };
        let blur_u_h = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_vol_blur_uh"),
            contents: bytemuck::bytes_of(&init_bu),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let blur_u_v = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_vol_blur_uv"),
            contents: bytemuck::bytes_of(&init_bu),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            depth_bgl,
            blur_bgl,
            vol_pipe,
            blur_pipe,
            sampler,
            fallback_view,
            blur_u_h,
            blur_u_v,
            size: (0, 0),
            raw_tex: None,
            raw_view: None,
            blur_x_tex: None,
            blur_x_view: None,
            final_tex: None,
            final_view: None,
            depth_bg: None,
            blur_h_bg: None,
            blur_v_bg: None,
            active_last_frame: false,
        }
    }

    pub fn view(&self) -> &wgpu::TextureView {
        if self.active_last_frame {
            self.final_view.as_ref().unwrap_or(&self.fallback_view)
        } else {
            &self.fallback_view
        }
    }

    pub fn ensure_targets(
        &mut self,
        device: &wgpu::Device,
        w: u32,
        h: u32,
        depth_view: &wgpu::TextureView,
        depth_rebuilt: bool,
    ) {
        let hw = (w.max(1) / 2).max(1);
        let hh = (h.max(1) / 2).max(1);
        if self.size != (hw, hh) || self.final_view.is_none() {
            self.size = (hw, hh);
            let mk_tex = |lbl: &str| {
                let t = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(lbl),
                    size: wgpu::Extent3d {
                        width: hw,
                        height: hh,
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
            let (raw_t, raw_v) = mk_tex("flopr_vol_raw");
            let (bx_t, bx_v) = mk_tex("flopr_vol_bx");
            let (fin_t, fin_v) = mk_tex("flopr_vol_fin");

            let mk_blur_bg = |u_buf: &wgpu::Buffer, src: &wgpu::TextureView, lbl: &str| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(lbl),
                    layout: &self.blur_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: u_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(src),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                })
            };

            self.blur_h_bg = Some(mk_blur_bg(&self.blur_u_h, &raw_v, "flopr_vol_bh_bg"));
            self.blur_v_bg = Some(mk_blur_bg(&self.blur_u_v, &bx_v, "flopr_vol_bv_bg"));
            self.raw_tex = Some(raw_t);
            self.raw_view = Some(raw_v);
            self.blur_x_tex = Some(bx_t);
            self.blur_x_view = Some(bx_v);
            self.final_tex = Some(fin_t);
            self.final_view = Some(fin_v);
        }
        if depth_rebuilt || self.depth_bg.is_none() {
            self.depth_bg = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flopr_vol_depth_bg"),
                layout: &self.depth_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                }],
            }));
        }
    }

    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        w: u32,
        h: u32,
        env: &Environment3D,
        scene_bg: &wgpu::BindGroup,
        depth_view: &wgpu::TextureView,
        depth_rebuilt: bool,
    ) {
        if env.volumetric_intensity <= 0.001 {
            self.active_last_frame = false;
            return;
        }
        self.ensure_targets(device, w, h, depth_view, depth_rebuilt);
        self.active_last_frame = true;

        let (
            Some(raw_v),
            Some(bx_v),
            Some(fin_v),
            Some(d_bg),
            Some(bh_bg),
            Some(bv_bg),
        ) = (
            &self.raw_view,
            &self.blur_x_view,
            &self.final_view,
            &self.depth_bg,
            &self.blur_h_bg,
            &self.blur_v_bg,
        )
        else {
            return;
        };

        let (hw, hh) = self.size;
        let uh = BlurUniform {
            texel_dir: [1.0 / hw.max(1) as f32, 0.0, 0.0, 0.0],
        };
        let uv = BlurUniform {
            texel_dir: [0.0, 1.0 / hh.max(1) as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.blur_u_h, 0, bytemuck::bytes_of(&uh));
        queue.write_buffer(&self.blur_u_v, 0, bytemuck::bytes_of(&uv));

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_volumetric_raymarch"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: raw_v,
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
            rpass.set_pipeline(&self.vol_pipe);
            rpass.set_bind_group(0, scene_bg, &[]);
            rpass.set_bind_group(1, d_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        let mut run_blur = |view: &wgpu::TextureView, bg: &wgpu::BindGroup, lbl: &str| {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(lbl),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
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
            rpass.set_pipeline(&self.blur_pipe);
            rpass.set_bind_group(0, bg, &[]);
            rpass.draw(0..3, 0..1);
        };
        run_blur(bx_v, bh_bg, "flopr_vol_blur_h");
        run_blur(fin_v, bv_bg, "flopr_vol_blur_v");
    }
}
