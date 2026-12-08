//! GPU-accelerated Liquid Glass renderer: animated aurora backdrop, Dual Kawase blur
//! pyramid, and SDF refraction/dispersion/Fresnel surface passes via `egui_wgpu::CallbackTrait`.

use bytemuck::{Pod, Zeroable};
use egui::{Color32, Pos2, Rect};
use egui_wgpu::{Callback, CallbackResources, CallbackTrait, ScreenDescriptor};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU32, Ordering};
use wgpu::util::DeviceExt;

const BACKDROP_W: u32 = 512;
const BACKDROP_H: u32 = 320;
const BLUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BackdropUniform {
    shell_rgb: [f32; 4],
    accent_rgb: [f32; 4],
    cool_rgb: [f32; 4],
    pointer_uv: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlurUniform {
    texel_offset: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlassUniform {
    rect_px: [f32; 4],
    source_rect_px: [f32; 4],
    pointer_px: [f32; 4],
    tint_rgba: [f32; 4],
    accent_rgb: [f32; 4],
    shell_rgb: [f32; 4],
    params: [f32; 4],
}

#[derive(Clone, Copy)]
pub(crate) struct SurfaceParams {
    pub rect: Rect,
    pub source_rect: Rect,
    pub radius: f32,
    pub pointer_pos: Option<Pos2>,
    pub pointer_weight: f32,
    pub time: f32,
    pub tint: Color32,
    pub tint_alpha: f32,
    pub accent: Color32,
    pub shell: Color32,
    pub source_mode: u8,
    pub refraction_px: f32,
    pub dispersion: f32,
    pub blur_mix: f32,
}

pub(crate) struct FrameUpdateInput<'a> {
    pub is_glass: bool,
    pub shell: Color32,
    pub accent: Color32,
    pub time: f32,
    pub pointer_uv: Option<[f32; 2]>,
    pub viewport_view: Option<&'a wgpu::TextureView>,
    pub viewport_size: [u32; 2],
    pub viewport_generation: u64,
}

struct BlurLevel {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl BlurLevel {
    fn new(device: &wgpu::Device, label: &str, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: BLUR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            _texture: texture,
            view,
        }
    }
}

struct BlurPyramid {
    half: BlurLevel,
    quarter: BlurLevel,
    out: BlurLevel,
    src_size: [u32; 2],
    down_0_bg: Option<wgpu::BindGroup>,
    down_1_bg: wgpu::BindGroup,
    up_0_bg: wgpu::BindGroup,
    up_1_bg: wgpu::BindGroup,
    down_0_buf: wgpu::Buffer,
    _down_1_buf: wgpu::Buffer,
    _up_0_buf: wgpu::Buffer,
    _up_1_buf: wgpu::Buffer,
}

impl BlurPyramid {
    fn new(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        src_view: Option<&wgpu::TextureView>,
        src_w: u32,
        src_h: u32,
        label_prefix: &str,
    ) -> Self {
        let src_w = src_w.max(2);
        let src_h = src_h.max(2);
        let half_w = (src_w / 2).max(1);
        let half_h = (src_h / 2).max(1);
        let q_w = (half_w / 2).max(1);
        let q_h = (half_h / 2).max(1);

        let half = BlurLevel::new(device, &format!("{label_prefix}_half"), half_w, half_h);
        let quarter = BlurLevel::new(device, &format!("{label_prefix}_quarter"), q_w, q_h);
        let out = BlurLevel::new(device, &format!("{label_prefix}_out"), half_w, half_h);

        let mk_buf = |w: u32, h: u32, offset: f32, tag: &str| {
            let u = BlurUniform {
                texel_offset: [1.0 / w as f32, 1.0 / h as f32, offset, 0.0],
            };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(tag),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        };

        let down_0_buf = mk_buf(src_w, src_h, 1.25, &format!("{label_prefix}_d0_u"));
        let down_1_buf = mk_buf(half_w, half_h, 1.65, &format!("{label_prefix}_d1_u"));
        let up_0_buf = mk_buf(q_w, q_h, 1.45, &format!("{label_prefix}_u0_u"));
        let up_1_buf = mk_buf(half_w, half_h, 1.25, &format!("{label_prefix}_u1_u"));

        let down_0_bg = src_view.map(|view| {
            make_blur_bg(device, bgl, view, sampler, &down_0_buf, "d0_bg")
        });
        let down_1_bg = make_blur_bg(device, bgl, &half.view, sampler, &down_1_buf, "d1_bg");
        let up_0_bg = make_blur_bg(device, bgl, &quarter.view, sampler, &up_0_buf, "u0_bg");
        let up_1_bg = make_blur_bg(device, bgl, &half.view, sampler, &up_1_buf, "u1_bg");

        Self {
            half,
            quarter,
            out,
            src_size: [src_w, src_h],
            down_0_bg,
            down_1_bg,
            up_0_bg,
            up_1_bg,
            down_0_buf,
            _down_1_buf: down_1_buf,
            _up_0_buf: up_0_buf,
            _up_1_buf: up_1_buf,
        }
    }

    fn bind_source(
        &mut self,
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        src_view: &wgpu::TextureView,
    ) {
        self.down_0_bg = Some(make_blur_bg(
            device,
            bgl,
            src_view,
            sampler,
            &self.down_0_buf,
            "d0_bg",
        ));
    }

    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        down_pipeline: &wgpu::RenderPipeline,
        up_pipeline: &wgpu::RenderPipeline,
    ) {
        let Some(down_0_bg) = &self.down_0_bg else {
            return;
        };
        run_fullscreen_pass(encoder, &self.half.view, down_pipeline, down_0_bg, "kawase_d0");
        run_fullscreen_pass(
            encoder,
            &self.quarter.view,
            down_pipeline,
            &self.down_1_bg,
            "kawase_d1",
        );
        run_fullscreen_pass(
            encoder,
            &self.half.view,
            up_pipeline,
            &self.up_0_bg,
            "kawase_u0",
        );
        run_fullscreen_pass(
            encoder,
            &self.out.view,
            up_pipeline,
            &self.up_1_bg,
            "kawase_u1",
        );
    }
}

pub(crate) struct GlassRenderer {
    output_is_srgb: bool,
    sampler: wgpu::Sampler,

    backdrop_offscreen_pipeline: wgpu::RenderPipeline,
    backdrop_screen_pipeline: wgpu::RenderPipeline,
    backdrop_offscreen_buf: wgpu::Buffer,
    backdrop_offscreen_bg: wgpu::BindGroup,
    backdrop_screen_buf: wgpu::Buffer,
    backdrop_screen_bg: wgpu::BindGroup,
    backdrop_sharp: BlurLevel,
    backdrop_blur: BlurPyramid,

    blur_bgl: wgpu::BindGroupLayout,
    kawase_down_pipeline: wgpu::RenderPipeline,
    kawase_up_pipeline: wgpu::RenderPipeline,

    viewport_blur: Option<BlurPyramid>,
    viewport_generation: u64,

    surface_uniform_bgl: wgpu::BindGroupLayout,
    surface_source_bgl: wgpu::BindGroupLayout,
    surface_pipeline: wgpu::RenderPipeline,

    uniform_stride: u32,
    uniform_capacity: u32,
    uniform_buf: wgpu::Buffer,
    uniform_bg: wgpu::BindGroup,
    staged_uniforms: Vec<u8>,
    next_slot: AtomicU32,

    backdrop_source_bg: wgpu::BindGroup,
    viewport_source_bg: Option<wgpu::BindGroup>,
}

impl GlassRenderer {
    pub(crate) fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_glass_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_glass_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_glass_backdrop_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<BackdropUniform>() as u64),
                },
                count: None,
            }],
        });
        let backdrop_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_glass_backdrop_layout"),
            bind_group_layouts: &[Some(&backdrop_bgl)],
            immediate_size: 0,
        });
        let backdrop_offscreen_pipeline = create_fullscreen_pipeline(
            device,
            &backdrop_layout,
            &shader,
            "fs_backdrop",
            BLUR_FORMAT,
            None,
            "flopr_glass_backdrop_offscreen",
        );
        let backdrop_screen_pipeline = create_fullscreen_pipeline(
            device,
            &backdrop_layout,
            &shader,
            "fs_backdrop",
            surface_format,
            None,
            "flopr_glass_backdrop_screen",
        );

        let init_bd = BackdropUniform {
            shell_rgb: [0.005, 0.007, 0.012, 1.0],
            accent_rgb: [0.08, 0.56, 0.52, 1.0],
            cool_rgb: [0.14, 0.16, 0.58, 1.0],
            pointer_uv: [-1.0, -1.0, 0.0, 0.0],
        };
        let backdrop_offscreen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_glass_bd_off_u"),
            contents: bytemuck::bytes_of(&init_bd),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let backdrop_screen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_glass_bd_scr_u"),
            contents: bytemuck::bytes_of(&init_bd),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let backdrop_offscreen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_glass_bd_off_bg"),
            layout: &backdrop_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: backdrop_offscreen_buf.as_entire_binding(),
            }],
        });
        let backdrop_screen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_glass_bd_scr_bg"),
            layout: &backdrop_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: backdrop_screen_buf.as_entire_binding(),
            }],
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_glass_blur_bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<BlurUniform>() as u64),
                    },
                    count: None,
                },
            ],
        });
        let blur_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_glass_blur_layout"),
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });
        let kawase_down_pipeline = create_fullscreen_pipeline(
            device,
            &blur_layout,
            &shader,
            "fs_kawase_down",
            BLUR_FORMAT,
            None,
            "flopr_glass_kawase_down",
        );
        let kawase_up_pipeline = create_fullscreen_pipeline(
            device,
            &blur_layout,
            &shader,
            "fs_kawase_up",
            BLUR_FORMAT,
            None,
            "flopr_glass_kawase_up",
        );

        let backdrop_sharp = BlurLevel::new(device, "flopr_glass_bd_sharp", BACKDROP_W, BACKDROP_H);
        let backdrop_blur = BlurPyramid::new(
            device,
            &blur_bgl,
            &sampler,
            Some(&backdrop_sharp.view),
            BACKDROP_W,
            BACKDROP_H,
            "flopr_glass_bd",
        );

        let surface_uniform_bgl =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("flopr_glass_surface_u_bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<GlassUniform>() as u64,
                        ),
                    },
                    count: None,
                }],
            });
        let surface_source_bgl =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("flopr_glass_surface_src_bgl"),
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
        let surface_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_glass_surface_layout"),
            bind_group_layouts: &[Some(&surface_uniform_bgl), Some(&surface_source_bgl)],
            immediate_size: 0,
        });
        let surface_pipeline = create_fullscreen_pipeline(
            device,
            &surface_layout,
            &shader,
            "fs_glass_surface",
            surface_format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            "flopr_glass_surface_pipeline",
        );

        let align = device.limits().min_uniform_buffer_offset_alignment.max(64);
        let raw_size = std::mem::size_of::<GlassUniform>() as u32;
        let uniform_stride = raw_size.div_ceil(align) * align;
        let uniform_capacity = 256u32;
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flopr_glass_dynamic_uniforms"),
            size: u64::from(uniform_stride) * u64::from(uniform_capacity),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bg = make_dynamic_uniform_bg(device, &surface_uniform_bgl, &uniform_buf);

        let backdrop_source_bg = make_source_bg(
            device,
            &surface_source_bgl,
            &backdrop_sharp.view,
            &backdrop_blur.out.view,
            &sampler,
            "flopr_glass_bd_source",
        );

        Self {
            output_is_srgb: surface_format.is_srgb(),
            sampler,
            backdrop_offscreen_pipeline,
            backdrop_screen_pipeline,
            backdrop_offscreen_buf,
            backdrop_offscreen_bg,
            backdrop_screen_buf,
            backdrop_screen_bg,
            backdrop_sharp,
            backdrop_blur,
            blur_bgl,
            kawase_down_pipeline,
            kawase_up_pipeline,
            viewport_blur: None,
            viewport_generation: 0,
            surface_uniform_bgl,
            surface_source_bgl,
            surface_pipeline,
            uniform_stride,
            uniform_capacity,
            uniform_buf,
            uniform_bg,
            staged_uniforms: Vec::with_capacity(uniform_stride as usize * 32),
            next_slot: AtomicU32::new(0),
            backdrop_source_bg,
            viewport_source_bg: None,
        }
    }

    fn begin_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: FrameUpdateInput<'_>,
    ) {
        self.staged_uniforms.clear();
        self.next_slot.store(0, Ordering::Relaxed);

        let shell_lin = color32_to_linear_rgb(input.shell);
        let accent_lin = color32_to_linear_rgb(input.accent);
        let cool_lin = lerp_rgb(accent_lin, [0.14, 0.18, 0.64], 0.72);
        let pointer = input.pointer_uv.unwrap_or([-1.0, -1.0]);

        if input.is_glass {
            let off_u = BackdropUniform {
                shell_rgb: [shell_lin[0], shell_lin[1], shell_lin[2], 1.0],
                accent_rgb: [accent_lin[0], accent_lin[1], accent_lin[2], 1.0],
                cool_rgb: [cool_lin[0], cool_lin[1], cool_lin[2], 1.0],
                pointer_uv: [pointer[0], pointer[1], input.time, 0.0],
            };
            let scr_u = BackdropUniform {
                pointer_uv: [
                    pointer[0],
                    pointer[1],
                    input.time,
                    if self.output_is_srgb { 0.0 } else { 1.0 },
                ],
                ..off_u
            };
            queue.write_buffer(&self.backdrop_offscreen_buf, 0, bytemuck::bytes_of(&off_u));
            queue.write_buffer(&self.backdrop_screen_buf, 0, bytemuck::bytes_of(&scr_u));

            run_fullscreen_pass(
                encoder,
                &self.backdrop_sharp.view,
                &self.backdrop_offscreen_pipeline,
                &self.backdrop_offscreen_bg,
                "flopr_glass_backdrop_render",
            );
            self.backdrop_blur.encode(
                encoder,
                &self.kawase_down_pipeline,
                &self.kawase_up_pipeline,
            );
        }

        if let Some(vp_view) = input.viewport_view {
            let vp_w = input.viewport_size[0].max(2);
            let vp_h = input.viewport_size[1].max(2);
            let needs_rebuild = self.viewport_blur.as_ref().is_none_or(|pyr| {
                pyr.src_size != [vp_w, vp_h] || self.viewport_generation != input.viewport_generation
            });
            if needs_rebuild {
                let mut pyr = BlurPyramid::new(
                    device,
                    &self.blur_bgl,
                    &self.sampler,
                    Some(vp_view),
                    vp_w,
                    vp_h,
                    "flopr_glass_vp",
                );
                pyr.bind_source(device, &self.blur_bgl, &self.sampler, vp_view);
                self.viewport_source_bg = Some(make_source_bg(
                    device,
                    &self.surface_source_bgl,
                    vp_view,
                    &pyr.out.view,
                    &self.sampler,
                    "flopr_glass_vp_source",
                ));
                self.viewport_blur = Some(pyr);
                self.viewport_generation = input.viewport_generation;
            }
            if let Some(pyr) = &self.viewport_blur {
                pyr.encode(
                    encoder,
                    &self.kawase_down_pipeline,
                    &self.kawase_up_pipeline,
                );
            }
        }
    }

    fn stage_surface(&mut self, uniform: GlassUniform) -> u32 {
        let slot = self.next_slot.fetch_add(1, Ordering::Relaxed);
        let stride = self.uniform_stride as usize;
        let offset = slot as usize * stride;
        let needed = offset + stride;
        if self.staged_uniforms.len() < needed {
            self.staged_uniforms.resize(needed, 0);
        }
        let bytes = bytemuck::bytes_of(&uniform);
        self.staged_uniforms[offset..offset + bytes.len()].copy_from_slice(bytes);
        slot
    }

    fn flush_staged(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.staged_uniforms.is_empty() {
            return;
        }
        let slots = self.next_slot.load(Ordering::Relaxed);
        if slots > self.uniform_capacity {
            let new_cap = slots.next_power_of_two().max(256);
            self.uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("flopr_glass_dynamic_uniforms"),
                size: u64::from(self.uniform_stride) * u64::from(new_cap),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.uniform_bg =
                make_dynamic_uniform_bg(device, &self.surface_uniform_bgl, &self.uniform_buf);
            self.uniform_capacity = new_cap;
        }
        queue.write_buffer(&self.uniform_buf, 0, &self.staged_uniforms);
        self.staged_uniforms.clear();
    }
}

pub(crate) fn register_resources(
    egui_renderer: &mut egui_wgpu::Renderer,
    device: &wgpu::Device,
    surface_format: wgpu::TextureFormat,
) {
    let renderer = GlassRenderer::new(device, surface_format);
    egui_renderer.callback_resources.insert(renderer);
}

pub(crate) fn update_frame_textures(
    egui_renderer: &mut egui_wgpu::Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    input: FrameUpdateInput<'_>,
) {
    if let Some(glass) = egui_renderer.callback_resources.get_mut::<GlassRenderer>() {
        glass.begin_frame(device, queue, encoder, input);
    }
}

pub(crate) fn backdrop_callback(rect: Rect) -> egui::epaint::PaintCallback {
    Callback::new_paint_callback(rect, GlassBackdropCallback)
}

pub(crate) fn surface_callback(params: SurfaceParams) -> egui::epaint::PaintCallback {
    Callback::new_paint_callback(
        params.rect,
        GlassSurfaceCallback {
            params,
            slot: AtomicU32::new(u32::MAX),
        },
    )
}

struct GlassBackdropCallback;

impl CallbackTrait for GlassBackdropCallback {
    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(glass) = callback_resources.get::<GlassRenderer>() else {
            return;
        };
        render_pass.set_pipeline(&glass.backdrop_screen_pipeline);
        render_pass.set_bind_group(0, &glass.backdrop_screen_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

struct GlassSurfaceCallback {
    params: SurfaceParams,
    slot: AtomicU32,
}

impl CallbackTrait for GlassSurfaceCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        screen_descriptor: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(glass) = callback_resources.get_mut::<GlassRenderer>() else {
            return Vec::new();
        };
        let ppp = screen_descriptor.pixels_per_point.max(0.5);
        let p = &self.params;
        let rect_px = [
            p.rect.left() * ppp,
            p.rect.top() * ppp,
            (p.rect.width() * ppp).max(1.0),
            (p.rect.height() * ppp).max(1.0),
        ];
        let src_px = [
            p.source_rect.left() * ppp,
            p.source_rect.top() * ppp,
            (p.source_rect.width() * ppp).max(1.0),
            (p.source_rect.height() * ppp).max(1.0),
        ];
        let pointer = p.pointer_pos.unwrap_or(Pos2::ZERO);
        let tint_lin = color32_to_linear_rgb(p.tint);
        let accent_lin = color32_to_linear_rgb(p.accent);
        let shell_lin = color32_to_linear_rgb(p.shell);

        let uniform = GlassUniform {
            rect_px,
            source_rect_px: src_px,
            pointer_px: [pointer.x * ppp, pointer.y * ppp, p.pointer_weight, p.time],
            tint_rgba: [tint_lin[0], tint_lin[1], tint_lin[2], p.tint_alpha],
            accent_rgb: [accent_lin[0], accent_lin[1], accent_lin[2], p.radius * ppp],
            shell_rgb: [shell_lin[0], shell_lin[1], shell_lin[2], f32::from(p.source_mode)],
            params: [
                p.refraction_px * ppp,
                p.dispersion,
                p.blur_mix,
                if glass.output_is_srgb { 0.0 } else { 1.0 },
            ],
        };
        let slot = glass.stage_surface(uniform);
        self.slot.store(slot, Ordering::Relaxed);
        Vec::new()
    }

    fn finish_prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(glass) = callback_resources.get_mut::<GlassRenderer>() {
            glass.flush_staged(device, queue);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let slot = self.slot.load(Ordering::Relaxed);
        if slot == u32::MAX {
            return;
        }
        let Some(glass) = callback_resources.get::<GlassRenderer>() else {
            return;
        };
        let source_bg = match self.params.source_mode {
            1 => glass
                .viewport_source_bg
                .as_ref()
                .unwrap_or(&glass.backdrop_source_bg),
            _ => &glass.backdrop_source_bg,
        };
        let offset = slot * glass.uniform_stride;
        render_pass.set_pipeline(&glass.surface_pipeline);
        render_pass.set_bind_group(0, &glass.uniform_bg, &[offset]);
        render_pass.set_bind_group(1, source_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    fragment_entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment_entry),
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

fn run_fullscreen_pass(
    encoder: &mut wgpu::CommandEncoder,
    target_view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    label: &str,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

fn make_blur_bg(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform: &wgpu::Buffer,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform.as_entire_binding(),
            },
        ],
    })
}

fn make_dynamic_uniform_bg(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("flopr_glass_dyn_u_bg"),
        layout: bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: NonZeroU64::new(std::mem::size_of::<GlassUniform>() as u64),
            }),
        }],
    })
}

fn make_source_bg(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    sharp: &wgpu::TextureView,
    blur: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(sharp),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(blur),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn color32_to_linear_rgb(c: Color32) -> [f32; 3] {
    let chan = |u: u8| -> f32 {
        let s = u as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    [chan(c.r()), chan(c.g()), chan(c.b())]
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_shader_and_pipelines_compile_headless() {
        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        })) else {
            return;
        };
        let Ok((device, queue)) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        else {
            return;
        };

        let mut renderer = GlassRenderer::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.begin_frame(
            &device,
            &queue,
            &mut encoder,
            FrameUpdateInput {
                is_glass: true,
                shell: Color32::from_rgb(12, 16, 23),
                accent: Color32::from_rgb(78, 205, 196),
                time: 1.5,
                pointer_uv: Some([0.4, 0.5]),
                viewport_view: None,
                viewport_size: [64, 64],
                viewport_generation: 0,
            },
        );
        let slot = renderer.stage_surface(GlassUniform {
            rect_px: [0.0, 0.0, 200.0, 120.0],
            source_rect_px: [0.0, 0.0, 800.0, 600.0],
            pointer_px: [100.0, 60.0, 1.0, 1.5],
            tint_rgba: [0.04, 0.05, 0.08, 0.25],
            accent_rgb: [0.1, 0.6, 0.55, 16.0],
            shell_rgb: [0.01, 0.02, 0.03, 0.0],
            params: [14.0, 0.28, 0.85, 0.0],
        });
        assert_eq!(slot, 0);
        renderer.flush_staged(&device, &queue);
        queue.submit(Some(encoder.finish()));
    }
}
