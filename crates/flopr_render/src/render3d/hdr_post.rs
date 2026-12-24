use crate::render3d::dof::DofPass;
use crate::render3d::outline::MSAA_SAMPLE_COUNT;
use crate::render3d::post_aa::FxaaPass;
use crate::types::srgb_rgba_to_linear;
use bytemuck::{Pod, Zeroable};
use flopr_core::{Environment3D, PostProcessSettings, TonemapMode3D};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct BloomUniform {
    texel_size: [f32; 2],
    threshold: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct TonemapUniform {
    texel_size: [f32; 2],
    bloom_intensity: f32,
    vignette: f32,
    chromatic_aberration: f32,
    exposure: f32,
    tonemap_mode: f32,
    _pad: f32,
    tint: [f32; 4],
    grade_params: [f32; 4],
    grade_lift: [f32; 4],
    grade_gamma: [f32; 4],
    grade_gain: [f32; 4],
}

fn create_fs_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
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
                format,
                blend,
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

pub(crate) struct HdrPostPass {
    hdr_texture: Option<wgpu::Texture>,
    hdr_view: Option<wgpu::TextureView>,
    msaa_hdr_texture: Option<wgpu::Texture>,
    msaa_hdr_view: Option<wgpu::TextureView>,
    msaa_depth_texture: Option<wgpu::Texture>,
    msaa_depth_view: Option<wgpu::TextureView>,
    bloom_mips: [(Option<wgpu::Texture>, Option<wgpu::TextureView>, (u32, u32)); 3],
    size: (u32, u32),
    sampler: wgpu::Sampler,
    bloom_bgl: wgpu::BindGroupLayout,
    bloom_bright_pipe: wgpu::RenderPipeline,
    bloom_down_pipe: wgpu::RenderPipeline,
    bloom_up_pipe: wgpu::RenderPipeline,
    bloom_uniforms: [wgpu::Buffer; 4],
    bloom_bgs: [Option<wgpu::BindGroup>; 5],
    tonemap_bgl: wgpu::BindGroupLayout,
    tonemap_pipe: wgpu::RenderPipeline,
    tonemap_uniform: wgpu::Buffer,
    dof_pass: DofPass,
    fxaa_pass: FxaaPass,
}

impl HdrPostPass {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_hdr_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bloom_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_hdr_bloom_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../bloom.wgsl").into()),
        });
        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_hdr_bloom_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<BloomUniform>() as u64),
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
        let bloom_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_hdr_bloom_layout"),
            bind_group_layouts: &[Some(&bloom_bgl)],
            immediate_size: 0,
        });
        let add_blend = wgpu::BlendState {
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
        let bloom_bright_pipe = create_fs_pipeline(
            device,
            &bloom_layout,
            &bloom_shader,
            "fs_bright_downsample",
            wgpu::TextureFormat::Rgba16Float,
            None,
            "flopr_hdr_bloom_bright",
        );
        let bloom_down_pipe = create_fs_pipeline(
            device,
            &bloom_layout,
            &bloom_shader,
            "fs_downsample",
            wgpu::TextureFormat::Rgba16Float,
            None,
            "flopr_hdr_bloom_down",
        );
        let bloom_up_pipe = create_fs_pipeline(
            device,
            &bloom_layout,
            &bloom_shader,
            "fs_upsample",
            wgpu::TextureFormat::Rgba16Float,
            Some(add_blend),
            "flopr_hdr_bloom_up",
        );
        let init_bu = BloomUniform {
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            threshold: 0.9,
            _pad: 0.0,
        };
        let bloom_uniforms = std::array::from_fn(|i| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("flopr_hdr_bu_{i}")),
                contents: bytemuck::bytes_of(&init_bu),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        });

        let tm_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_tonemap_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/tonemap.wgsl").into()),
        });
        let tonemap_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_tonemap_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<TonemapUniform>() as u64,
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
            ],
        });
        let tm_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_tonemap_layout"),
            bind_group_layouts: &[Some(&tonemap_bgl)],
            immediate_size: 0,
        });
        let tonemap_pipe = create_fs_pipeline(
            device,
            &tm_layout,
            &tm_shader,
            "fs_main",
            target_format,
            None,
            "flopr_tonemap_pipe",
        );
        let init_tm = TonemapUniform {
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            bloom_intensity: 0.0,
            vignette: 0.0,
            chromatic_aberration: 0.0,
            exposure: 1.0,
            tonemap_mode: 0.0,
            _pad: 0.0,
            tint: [1.0, 1.0, 1.0, 0.0],
            grade_params: [0.0, 0.0, 1.0, 1.0],
            grade_lift: [0.0; 4],
            grade_gamma: [1.0, 1.0, 1.0, 0.0],
            grade_gain: [1.0, 1.0, 1.0, 0.0],
        };
        let tonemap_uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_tonemap_uniform"),
            contents: bytemuck::bytes_of(&init_tm),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            hdr_texture: None,
            hdr_view: None,
            msaa_hdr_texture: None,
            msaa_hdr_view: None,
            msaa_depth_texture: None,
            msaa_depth_view: None,
            bloom_mips: [
                (None, None, (0, 0)),
                (None, None, (0, 0)),
                (None, None, (0, 0)),
            ],
            size: (0, 0),
            sampler,
            bloom_bgl,
            bloom_bright_pipe,
            bloom_down_pipe,
            bloom_up_pipe,
            bloom_uniforms,
            bloom_bgs: [None, None, None, None, None],
            tonemap_bgl,
            tonemap_pipe,
            tonemap_uniform,
            dof_pass: DofPass::new(device),
            fxaa_pass: FxaaPass::new(device, target_format),
        }
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) -> &wgpu::TextureView {
        let w = width.max(1);
        let h = height.max(1);
        if self.size != (w, h) || self.hdr_view.is_none() {
            let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_3d_hdr_tex"),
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
            let hdr_view = hdr_tex.create_view(&wgpu::TextureViewDescriptor::default());

            let mip_sizes = [
                ((w / 2).max(1), (h / 2).max(1)),
                ((w / 4).max(1), (h / 4).max(1)),
                ((w / 8).max(1), (h / 8).max(1)),
            ];
            let mut mip_views = Vec::with_capacity(3);
            for (idx, &(mw, mh)) in mip_sizes.iter().enumerate() {
                let mtex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(&format!("flopr_3d_bloom_{idx}")),
                    size: wgpu::Extent3d {
                        width: mw,
                        height: mh,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let mv = mtex.create_view(&wgpu::TextureViewDescriptor::default());
                mip_views.push(mv);
                self.bloom_mips[idx] = (Some(mtex), None, (mw, mh));
            }

            let mk_bbg = |u_idx: usize, src: &wgpu::TextureView, lbl: &str| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(lbl),
                    layout: &self.bloom_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.bloom_uniforms[u_idx].as_entire_binding(),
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
            self.bloom_bgs = [
                Some(mk_bbg(0, &hdr_view, "hdr_bbg0")),
                Some(mk_bbg(1, &mip_views[0], "hdr_bbg1")),
                Some(mk_bbg(2, &mip_views[1], "hdr_bbg2")),
                Some(mk_bbg(3, &mip_views[2], "hdr_bbg3")),
                Some(mk_bbg(2, &mip_views[1], "hdr_bbg4")),
            ];

            for (idx, mv) in mip_views.into_iter().enumerate() {
                self.bloom_mips[idx].1 = Some(mv);
            }
            self.hdr_texture = Some(hdr_tex);
            self.hdr_view = Some(hdr_view);
            let msaa_hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_3d_msaa_hdr_tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: MSAA_SAMPLE_COUNT,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let msaa_hdr_view = msaa_hdr_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let msaa_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("flopr_3d_msaa_depth_tex"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: MSAA_SAMPLE_COUNT,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let msaa_depth_view = msaa_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.msaa_hdr_texture = Some(msaa_hdr_tex);
            self.msaa_hdr_view = Some(msaa_hdr_view);
            self.msaa_depth_texture = Some(msaa_depth_tex);
            self.msaa_depth_view = Some(msaa_depth_view);
            self.size = (w, h);
        }
        self.hdr_view.as_ref().unwrap()
    }

    pub fn ensure_msaa_targets(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (&wgpu::TextureView, &wgpu::TextureView, &wgpu::TextureView) {
        let _ = self.ensure_targets(device, width, height);
        (
            self.hdr_view.as_ref().unwrap(),
            self.msaa_hdr_view.as_ref().unwrap(),
            self.msaa_depth_view.as_ref().unwrap(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_composite(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        env: &Environment3D,
        pp: &PostProcessSettings,
        depth_view: &wgpu::TextureView,
        volumetric_view: &wgpu::TextureView,
        inv_view_proj: [[f32; 4]; 4],
        cam_pos: [f32; 3],
        time_sec: f32,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        let use_dof = env.dof_enabled && env.dof_bokeh_radius > 0.25;
        let use_bloom = pp.bloom_intensity > 0.001;
        let active_hdr_view = if use_dof {
            let hdr_raw = self.hdr_view.as_ref().unwrap();
            self.dof_pass.render(
                device,
                queue,
                encoder,
                w,
                h,
                hdr_raw,
                depth_view,
                inv_view_proj,
                cam_pos,
                env,
            )
        } else {
            self.hdr_view.as_ref().unwrap()
        };

        let mut dof_bbg0: Option<wgpu::BindGroup> = None;
        if use_bloom {
            if use_dof {
                dof_bbg0 = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("hdr_dof_bbg0"),
                    layout: &self.bloom_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.bloom_uniforms[0].as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(active_hdr_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                }));
            }
            let sizes = [(w, h), self.bloom_mips[0].2, self.bloom_mips[1].2, self.bloom_mips[2].2];
            for (idx, &(sw, sh)) in sizes.iter().enumerate() {
                let bu = BloomUniform {
                    texel_size: [1.0 / sw.max(1) as f32, 1.0 / sh.max(1) as f32],
                    threshold: pp.bloom_threshold.max(0.2),
                    _pad: 0.0,
                };
                queue.write_buffer(&self.bloom_uniforms[idx], 0, bytemuck::bytes_of(&bu));
            }
            let run_fs = |enc: &mut wgpu::CommandEncoder,
                          view: &wgpu::TextureView,
                          pipe: &wgpu::RenderPipeline,
                          bg: &wgpu::BindGroup,
                          load_op: wgpu::LoadOp<wgpu::Color>| {
                let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("flopr_3d_bloom_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: load_op,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                p.set_pipeline(pipe);
                p.set_bind_group(0, bg, &[]);
                p.draw(0..3, 0..1);
            };

            if let (Some(v0), Some(v1), Some(v2), Some(bg0), Some(bg1), Some(bg2), Some(bg3), Some(bg4)) = (
                &self.bloom_mips[0].1,
                &self.bloom_mips[1].1,
                &self.bloom_mips[2].1,
                dof_bbg0.as_ref().or(self.bloom_bgs[0].as_ref()),
                &self.bloom_bgs[1],
                &self.bloom_bgs[2],
                &self.bloom_bgs[3],
                &self.bloom_bgs[4],
            ) {
                run_fs(encoder, v0, &self.bloom_bright_pipe, bg0, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
                run_fs(encoder, v1, &self.bloom_down_pipe, bg1, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
                run_fs(encoder, v2, &self.bloom_down_pipe, bg2, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
                run_fs(encoder, v1, &self.bloom_up_pipe, bg3, wgpu::LoadOp::Load);
                run_fs(encoder, v0, &self.bloom_up_pipe, bg4, wgpu::LoadOp::Load);
            }
        }

        let tm_mode = match env.tonemap {
            TonemapMode3D::Aces => 0.0,
            TonemapMode3D::Reinhard => 1.0,
            TonemapMode3D::None => 2.0,
            TonemapMode3D::AgX => 3.0,
            TonemapMode3D::Neutral => 4.0,
        };
        let lin_tint = srgb_rgba_to_linear(pp.tint);
        let tm_u = TonemapUniform {
            texel_size: [1.0 / w as f32, 1.0 / h as f32],
            bloom_intensity: pp.bloom_intensity,
            vignette: pp.vignette,
            chromatic_aberration: pp.chromatic_aberration,
            exposure: env.exposure.max(0.05),
            tonemap_mode: tm_mode,
            _pad: 0.0,
            tint: lin_tint,
            grade_params: [
                env.grade_temperature.clamp(-1.0, 1.0),
                env.grade_tint.clamp(-1.0, 1.0),
                env.grade_saturation.clamp(0.0, 3.0),
                env.grade_contrast.clamp(0.2, 3.0),
            ],
            grade_lift: [
                env.grade_lift[0].clamp(-0.5, 0.5),
                env.grade_lift[1].clamp(-0.5, 0.5),
                env.grade_lift[2].clamp(-0.5, 0.5),
                env.film_grain.clamp(0.0, 0.4),
            ],
            grade_gamma: [
                env.grade_gamma[0].clamp(0.2, 3.0),
                env.grade_gamma[1].clamp(0.2, 3.0),
                env.grade_gamma[2].clamp(0.2, 3.0),
                time_sec,
            ],
            grade_gain: [
                env.grade_gain[0].clamp(0.0, 3.0),
                env.grade_gain[1].clamp(0.0, 3.0),
                env.grade_gain[2].clamp(0.0, 3.0),
                env.volumetric_intensity.max(0.0),
            ],
        };
        queue.write_buffer(&self.tonemap_uniform, 0, bytemuck::bytes_of(&tm_u));

        let Some(bloom_v) = &self.bloom_mips[0].1 else {
            return;
        };
        let tm_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_tonemap_bg"),
            layout: &self.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.tonemap_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(active_hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(bloom_v),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(volumetric_view),
                },
            ],
        });

        let tonemap_dest = if env.fxaa_enabled {
            self.fxaa_pass.ensure_intermediate(device, w, h)
        } else {
            target_view
        };

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_3d_tonemap_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: tonemap_dest,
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
            rpass.set_pipeline(&self.tonemap_pipe);
            rpass.set_bind_group(0, &tm_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        if env.fxaa_enabled {
            self.fxaa_pass.render(queue, encoder, target_view, w, h);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_simple_tonemap(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        hdr_view: &wgpu::TextureView,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        env: &Environment3D,
        time_sec: f32,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        let tm_mode = match env.tonemap {
            TonemapMode3D::Aces => 0.0,
            TonemapMode3D::Reinhard => 1.0,
            TonemapMode3D::None => 2.0,
            TonemapMode3D::AgX => 3.0,
            TonemapMode3D::Neutral => 4.0,
        };
        let tm_u = TonemapUniform {
            texel_size: [1.0 / w as f32, 1.0 / h as f32],
            bloom_intensity: 0.0,
            vignette: 0.0,
            chromatic_aberration: 0.0,
            exposure: env.exposure.max(0.05),
            tonemap_mode: tm_mode,
            _pad: 0.0,
            tint: [1.0, 1.0, 1.0, 1.0],
            grade_params: [
                env.grade_temperature.clamp(-1.0, 1.0),
                env.grade_tint.clamp(-1.0, 1.0),
                env.grade_saturation.clamp(0.0, 3.0),
                env.grade_contrast.clamp(0.2, 3.0),
            ],
            grade_lift: [
                env.grade_lift[0].clamp(-0.5, 0.5),
                env.grade_lift[1].clamp(-0.5, 0.5),
                env.grade_lift[2].clamp(-0.5, 0.5),
                0.0,
            ],
            grade_gamma: [
                env.grade_gamma[0].clamp(0.2, 3.0),
                env.grade_gamma[1].clamp(0.2, 3.0),
                env.grade_gamma[2].clamp(0.2, 3.0),
                time_sec,
            ],
            grade_gain: [
                env.grade_gain[0].clamp(0.0, 3.0),
                env.grade_gain[1].clamp(0.0, 3.0),
                env.grade_gain[2].clamp(0.0, 3.0),
                0.0,
            ],
        };
        queue.write_buffer(&self.tonemap_uniform, 0, bytemuck::bytes_of(&tm_u));

        let tm_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_rtt_tonemap_bg"),
            layout: &self.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.tonemap_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
            ],
        });

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flopr_3d_rtt_tonemap_pass"),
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
        rpass.set_pipeline(&self.tonemap_pipe);
        rpass.set_bind_group(0, &tm_bg, &[]);
        rpass.draw(0..3, 0..1);
    }
}
