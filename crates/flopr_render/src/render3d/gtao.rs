use crate::render3d::ibl::HdriIblCache;
use crate::render3d::local_shadows::LocalShadowPass;
use crate::render3d::shadow_pass::{
    MaskedShadowDrawRef, ShadowDrawRef, ShadowPass, draw_shadow_pass_items,
};
use crate::render3d::types::{Camera3DUniform, Vertex3DGpu};
use std::num::NonZeroU64;

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_scene_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    cam_buffer: &wgpu::Buffer,
    lights_buffer: &wgpu::Buffer,
    shadow_u_buffer: &wgpu::Buffer,
    shadow_pass: &ShadowPass,
    gtao_pass: &GtaoPass,
    sample_ao: bool,
    local_shadow_u_buffer: &wgpu::Buffer,
    local_shadows: &LocalShadowPass,
    ibl_cache: &HdriIblCache,
    probe_u_buffer: &wgpu::Buffer,
    probe_env_view: &wgpu::TextureView,
    depth_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("flopr_3d_scene_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: lights_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: shadow_u_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&shadow_pass.shadow_array_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&shadow_pass.shadow_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(gtao_pass.ao_view(sample_ao)),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&gtao_pass.sampler_linear),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: local_shadow_u_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(&local_shadows.shadow_array_view),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::TextureView(ibl_cache.view()),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::Sampler(&ibl_cache.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: probe_u_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: wgpu::BindingResource::TextureView(probe_env_view),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                resource: wgpu::BindingResource::TextureView(depth_view),
            },
        ],
    })
}

pub(crate) struct GtaoPass {
    cam_bg: wgpu::BindGroup,
    sample_bgl: wgpu::BindGroupLayout,
    prepass_pipe: wgpu::RenderPipeline,
    prepass_ds_pipe: wgpu::RenderPipeline,
    prepass_masked_pipe: wgpu::RenderPipeline,
    prepass_masked_ds_pipe: wgpu::RenderPipeline,
    gtao_pipe: wgpu::RenderPipeline,
    blur_h_pipe: wgpu::RenderPipeline,
    blur_v_pipe: wgpu::RenderPipeline,
    pub sampler_linear: wgpu::Sampler,
    white_view: wgpu::TextureView,
    fallback_depth_view: wgpu::TextureView,
    size: (u32, u32),
    prepass_depth_tex: Option<wgpu::Texture>,
    prepass_depth_view: Option<wgpu::TextureView>,
    raw_ao_tex: Option<wgpu::Texture>,
    raw_ao_view: Option<wgpu::TextureView>,
    blur_x_tex: Option<wgpu::Texture>,
    blur_x_view: Option<wgpu::TextureView>,
    final_ao_tex: Option<wgpu::Texture>,
    final_ao_view: Option<wgpu::TextureView>,
    bg_gtao: Option<wgpu::BindGroup>,
    bg_blur_h: Option<wgpu::BindGroup>,
    bg_blur_v: Option<wgpu::BindGroup>,
}

fn make_fs_ao_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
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
    })
}

impl GtaoPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cam_buffer: &wgpu::Buffer,
        object_bgl: &wgpu::BindGroupLayout,
        material_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let cam_only_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_gtao_cam_bgl"),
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
            label: Some("flopr_gtao_cam_bg"),
            layout: &cam_only_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buffer.as_entire_binding(),
            }],
        });

        let sample_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_gtao_sample_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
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
            ],
        });

        let prepass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_depth_prepass_layout"),
            bind_group_layouts: &[Some(&cam_only_bgl), Some(object_bgl)],
            immediate_size: 0,
        });
        let prepass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_depth_prepass_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/depth_prepass.wgsl").into()),
        });
        // The masked depth shader expects just a view-projection matrix at camera binding 0.
        const { assert!(std::mem::offset_of!(Camera3DUniform, view_proj) == 0) };
        let masked_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_depth_masked_layout"),
            bind_group_layouts: &[Some(&cam_only_bgl), Some(object_bgl), Some(material_bgl)],
            immediate_size: 0,
        });
        let masked_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_depth_masked_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/shadow_masked.wgsl").into()),
        });
        let mk_prepass = |cull: Option<wgpu::Face>, masked: bool, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(if masked { &masked_layout } else { &prepass_layout }),
                vertex: wgpu::VertexState {
                    module: if masked { &masked_shader } else { &prepass_shader },
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(Vertex3DGpu::layout())],
                },
                fragment: masked.then_some(wgpu::FragmentState {
                    module: &masked_shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let prepass_pipe = mk_prepass(Some(wgpu::Face::Back), false, "flopr_depth_prepass");
        let prepass_ds_pipe = mk_prepass(None, false, "flopr_depth_prepass_ds");
        let prepass_masked_pipe = mk_prepass(Some(wgpu::Face::Back), true, "flopr_depth_masked");
        let prepass_masked_ds_pipe = mk_prepass(None, true, "flopr_depth_masked_ds");

        let gtao_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_gtao_layout"),
            bind_group_layouts: &[Some(&cam_only_bgl), Some(&sample_bgl)],
            immediate_size: 0,
        });
        let gtao_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_gtao_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/gtao.wgsl").into()),
        });
        let gtao_pipe = make_fs_ao_pipe(device, &gtao_layout, &gtao_shader, "fs_gtao", "flopr_gtao_pipe");
        let blur_h_pipe = make_fs_ao_pipe(device, &gtao_layout, &gtao_shader, "fs_blur_h", "flopr_gtao_blur_h");
        let blur_v_pipe = make_fs_ao_pipe(device, &gtao_layout, &gtao_shader, "fs_blur_v", "flopr_gtao_blur_v");

        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_gtao_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let white_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_gtao_white"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &white_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[255, 255, 255, 255],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let white_view = white_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let fallback_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_gtao_fallback_depth"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let fallback_depth_view =
            fallback_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            cam_bg,
            sample_bgl,
            prepass_pipe,
            prepass_ds_pipe,
            prepass_masked_pipe,
            prepass_masked_ds_pipe,
            gtao_pipe,
            blur_h_pipe,
            blur_v_pipe,
            sampler_linear,
            white_view,
            fallback_depth_view,
            size: (0, 0),
            prepass_depth_tex: None,
            prepass_depth_view: None,
            raw_ao_tex: None,
            raw_ao_view: None,
            blur_x_tex: None,
            blur_x_view: None,
            final_ao_tex: None,
            final_ao_view: None,
            bg_gtao: None,
            bg_blur_h: None,
            bg_blur_v: None,
        }
    }

    fn ao_view(&self, sample_ao: bool) -> &wgpu::TextureView {
        if sample_ao {
            self.final_ao_view.as_ref().unwrap_or(&self.white_view)
        } else {
            &self.white_view
        }
    }

    pub fn depth_view(&self) -> &wgpu::TextureView {
        self.prepass_depth_view
            .as_ref()
            .unwrap_or(&self.fallback_depth_view)
    }

    pub fn fallback_depth_view(&self) -> &wgpu::TextureView {
        &self.fallback_depth_view
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device, w: u32, h: u32) -> bool {
        let w = w.max(1);
        let h = h.max(1);
        if self.size == (w, h) && self.final_ao_view.is_some() {
            return false;
        }
        self.size = (w, h);
        let hw = (w / 2).max(1);
        let hh = (h / 2).max(1);

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_prepass_depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mk_ao = |label: &str| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: hw,
                    height: hh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            (t, v)
        };
        let (raw_t, raw_v) = mk_ao("flopr_gtao_raw");
        let (bx_t, bx_v) = mk_ao("flopr_gtao_blur_x");
        let (fin_t, fin_v) = mk_ao("flopr_gtao_final");

        let mk_bg = |ao_src: &wgpu::TextureView, label: &str| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.sample_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(ao_src),
                    },
                ],
            })
        };
        self.bg_gtao = Some(mk_bg(&self.white_view, "flopr_gtao_bg_init"));
        self.bg_blur_h = Some(mk_bg(&raw_v, "flopr_gtao_bg_blur_h"));
        self.bg_blur_v = Some(mk_bg(&bx_v, "flopr_gtao_bg_blur_v"));

        self.prepass_depth_tex = Some(depth_tex);
        self.prepass_depth_view = Some(depth_view);
        self.raw_ao_tex = Some(raw_t);
        self.raw_ao_view = Some(raw_v);
        self.blur_x_tex = Some(bx_t);
        self.blur_x_view = Some(bx_v);
        self.final_ao_tex = Some(fin_t);
        self.final_ao_view = Some(fin_v);
        true
    }

    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        object_bg: &wgpu::BindGroup,
        opaque_draws: &[(ShadowDrawRef<'_>, bool)],
        masked_draws: &[MaskedShadowDrawRef<'_>],
    ) {
        let (
            Some(depth_view),
            Some(raw_view),
            Some(bx_view),
            Some(fin_view),
            Some(bg_gtao),
            Some(bg_bh),
            Some(bg_bv),
        ) = (
            &self.prepass_depth_view,
            &self.raw_ao_view,
            &self.blur_x_view,
            &self.final_ao_view,
            &self.bg_gtao,
            &self.bg_blur_h,
            &self.bg_blur_v,
        )
        else {
            return;
        };

        if opaque_draws.is_empty() && masked_draws.is_empty() {
            {
                let _depth_clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("flopr_depth_prepass_clear"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
            }
            let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_gtao_clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: fin_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            return;
        }

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_depth_prepass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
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
                &self.cam_bg,
                object_bg,
                &self.prepass_pipe,
                &self.prepass_ds_pipe,
                &self.prepass_masked_pipe,
                &self.prepass_masked_ds_pipe,
                opaque_draws,
                masked_draws,
            );
        }

        let mut run_fs = |view: &wgpu::TextureView,
                          pipe: &wgpu::RenderPipeline,
                          bg: &wgpu::BindGroup,
                          label: &str| {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(pipe);
            rpass.set_bind_group(0, &self.cam_bg, &[]);
            rpass.set_bind_group(1, bg, &[]);
            rpass.draw(0..3, 0..1);
        };

        run_fs(raw_view, &self.gtao_pipe, bg_gtao, "flopr_gtao_pass");
        run_fs(bx_view, &self.blur_h_pipe, bg_bh, "flopr_gtao_blur_h_pass");
        run_fs(fin_view, &self.blur_v_pipe, bg_bv, "flopr_gtao_blur_v_pass");
    }
}
