//! Self-contained GPU Liquid Glass renderer for the Flopr Installer.

use crate::widgets;
use bytemuck::{Pod, Zeroable};
use egui::{Color32, Pos2, Rect, Shape};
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
    params: [f32; 4],
}

struct BlurLevel {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl BlurLevel {
    fn new(device: &wgpu::Device, label: &str, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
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

pub(crate) struct GlassRenderer {
    output_is_srgb: bool,
    backdrop_offscreen_pipeline: wgpu::RenderPipeline,
    backdrop_screen_pipeline: wgpu::RenderPipeline,
    backdrop_offscreen_buf: wgpu::Buffer,
    backdrop_offscreen_bg: wgpu::BindGroup,
    backdrop_screen_buf: wgpu::Buffer,
    backdrop_screen_bg: wgpu::BindGroup,
    backdrop_sharp: BlurLevel,
    blur_half: BlurLevel,
    blur_quarter: BlurLevel,
    blur_out: BlurLevel,
    kawase_down_pipeline: wgpu::RenderPipeline,
    kawase_up_pipeline: wgpu::RenderPipeline,
    down_0_bg: wgpu::BindGroup,
    down_1_bg: wgpu::BindGroup,
    up_0_bg: wgpu::BindGroup,
    up_1_bg: wgpu::BindGroup,
    _blur_bufs: [wgpu::Buffer; 4],
    surface_uniform_bgl: wgpu::BindGroupLayout,
    surface_pipeline: wgpu::RenderPipeline,
    surface_source_bg: wgpu::BindGroup,
    uniform_stride: u32,
    uniform_capacity: u32,
    uniform_buf: wgpu::Buffer,
    uniform_bg: wgpu::BindGroup,
    staged_uniforms: Vec<u8>,
    next_slot: AtomicU32,
}

impl GlassRenderer {
    pub(crate) fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("installer_glass_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("installer_glass_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
            label: None,
            bind_group_layouts: &[Some(&backdrop_bgl)],
            immediate_size: 0,
        });
        let backdrop_offscreen_pipeline = create_pipeline(
            device,
            &backdrop_layout,
            &shader,
            "fs_backdrop",
            BLUR_FORMAT,
            None,
        );
        let backdrop_screen_pipeline = create_pipeline(
            device,
            &backdrop_layout,
            &shader,
            "fs_backdrop",
            surface_format,
            None,
        );
        let init_bd = BackdropUniform {
            shell_rgb: [0.005, 0.008, 0.015, 1.0],
            accent_rgb: [0.08, 0.56, 0.52, 1.0],
            cool_rgb: [0.14, 0.16, 0.58, 1.0],
            pointer_uv: [-1.0, -1.0, 0.0, 0.0],
        };
        let backdrop_offscreen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&init_bd),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let backdrop_screen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&init_bd),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let backdrop_offscreen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &backdrop_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: backdrop_offscreen_buf.as_entire_binding(),
            }],
        });
        let backdrop_screen_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &backdrop_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: backdrop_screen_buf.as_entire_binding(),
            }],
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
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
            label: None,
            bind_group_layouts: &[Some(&blur_bgl)],
            immediate_size: 0,
        });
        let kawase_down_pipeline = create_pipeline(
            device,
            &blur_layout,
            &shader,
            "fs_kawase_down",
            BLUR_FORMAT,
            None,
        );
        let kawase_up_pipeline = create_pipeline(
            device,
            &blur_layout,
            &shader,
            "fs_kawase_up",
            BLUR_FORMAT,
            None,
        );

        let backdrop_sharp = BlurLevel::new(device, "inst_bd_sharp", BACKDROP_W, BACKDROP_H);
        let blur_half = BlurLevel::new(device, "inst_bd_half", BACKDROP_W / 2, BACKDROP_H / 2);
        let blur_quarter = BlurLevel::new(device, "inst_bd_quarter", BACKDROP_W / 4, BACKDROP_H / 4);
        let blur_out = BlurLevel::new(device, "inst_bd_out", BACKDROP_W / 2, BACKDROP_H / 2);

        let mk_blur_u = |w: u32, h: u32, off: f32| {
            let u = BlurUniform {
                texel_offset: [1.0 / w as f32, 1.0 / h as f32, off, 0.0],
            };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            })
        };
        let b_d0 = mk_blur_u(BACKDROP_W, BACKDROP_H, 1.25);
        let b_d1 = mk_blur_u(BACKDROP_W / 2, BACKDROP_H / 2, 1.65);
        let b_u0 = mk_blur_u(BACKDROP_W / 4, BACKDROP_H / 4, 1.45);
        let b_u1 = mk_blur_u(BACKDROP_W / 2, BACKDROP_H / 2, 1.25);

        let down_0_bg = make_blur_bg(device, &blur_bgl, &backdrop_sharp.view, &sampler, &b_d0);
        let down_1_bg = make_blur_bg(device, &blur_bgl, &blur_half.view, &sampler, &b_d1);
        let up_0_bg = make_blur_bg(device, &blur_bgl, &blur_quarter.view, &sampler, &b_u0);
        let up_1_bg = make_blur_bg(device, &blur_bgl, &blur_half.view, &sampler, &b_u1);

        let surface_uniform_bgl =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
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
                label: None,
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
            label: None,
            bind_group_layouts: &[Some(&surface_uniform_bgl), Some(&surface_source_bgl)],
            immediate_size: 0,
        });
        let surface_pipeline = create_pipeline(
            device,
            &surface_layout,
            &shader,
            "fs_glass_surface",
            surface_format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let surface_source_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &surface_source_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&backdrop_sharp.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&blur_out.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let align = device.limits().min_uniform_buffer_offset_alignment.max(64);
        let raw_size = std::mem::size_of::<GlassUniform>() as u32;
        let uniform_stride = raw_size.div_ceil(align) * align;
        let uniform_capacity = 128u32;
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(uniform_stride) * u64::from(uniform_capacity),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_bg = make_dyn_bg(device, &surface_uniform_bgl, &uniform_buf);

        Self {
            output_is_srgb: surface_format.is_srgb(),
            backdrop_offscreen_pipeline,
            backdrop_screen_pipeline,
            backdrop_offscreen_buf,
            backdrop_offscreen_bg,
            backdrop_screen_buf,
            backdrop_screen_bg,
            backdrop_sharp,
            blur_half,
            blur_quarter,
            blur_out,
            kawase_down_pipeline,
            kawase_up_pipeline,
            down_0_bg,
            down_1_bg,
            up_0_bg,
            up_1_bg,
            _blur_bufs: [b_d0, b_d1, b_u0, b_u1],
            surface_uniform_bgl,
            surface_pipeline,
            surface_source_bg,
            uniform_stride,
            uniform_capacity,
            uniform_buf,
            uniform_bg,
            staged_uniforms: Vec::with_capacity(uniform_stride as usize * 16),
            next_slot: AtomicU32::new(0),
        }
    }

    pub(crate) fn update_frame(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        time: f32,
        pointer_uv: Option<[f32; 2]>,
        accent_color: Color32,
    ) {
        self.staged_uniforms.clear();
        self.next_slot.store(0, Ordering::Relaxed);
        let shell = color32_to_linear_rgb(widgets::SHELL);
        let accent = color32_to_linear_rgb(accent_color);
        let cool = [
            accent[0] * 0.28 + 0.14 * 0.72,
            accent[1] * 0.28 + 0.18 * 0.72,
            accent[2] * 0.28 + 0.64 * 0.72,
        ];
        let ptr = pointer_uv.unwrap_or([-1.0, -1.0]);
        let off_u = BackdropUniform {
            shell_rgb: [shell[0], shell[1], shell[2], 1.0],
            accent_rgb: [accent[0], accent[1], accent[2], 1.0],
            cool_rgb: [cool[0], cool[1], cool[2], 1.0],
            pointer_uv: [ptr[0], ptr[1], time, 0.0],
        };
        let scr_u = BackdropUniform {
            pointer_uv: [
                ptr[0],
                ptr[1],
                time,
                if self.output_is_srgb { 0.0 } else { 1.0 },
            ],
            ..off_u
        };
        queue.write_buffer(&self.backdrop_offscreen_buf, 0, bytemuck::bytes_of(&off_u));
        queue.write_buffer(&self.backdrop_screen_buf, 0, bytemuck::bytes_of(&scr_u));

        run_pass(
            encoder,
            &self.backdrop_sharp.view,
            &self.backdrop_offscreen_pipeline,
            &self.backdrop_offscreen_bg,
        );
        run_pass(
            encoder,
            &self.blur_half.view,
            &self.kawase_down_pipeline,
            &self.down_0_bg,
        );
        run_pass(
            encoder,
            &self.blur_quarter.view,
            &self.kawase_down_pipeline,
            &self.down_1_bg,
        );
        run_pass(
            encoder,
            &self.blur_half.view,
            &self.kawase_up_pipeline,
            &self.up_0_bg,
        );
        run_pass(
            encoder,
            &self.blur_out.view,
            &self.kawase_up_pipeline,
            &self.up_1_bg,
        );
    }

    fn stage(&mut self, u: GlassUniform) -> u32 {
        let slot = self.next_slot.fetch_add(1, Ordering::Relaxed);
        let stride = self.uniform_stride as usize;
        let offset = slot as usize * stride;
        if self.staged_uniforms.len() < offset + stride {
            self.staged_uniforms.resize(offset + stride, 0);
        }
        let bytes = bytemuck::bytes_of(&u);
        self.staged_uniforms[offset..offset + bytes.len()].copy_from_slice(bytes);
        slot
    }

    fn flush(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.staged_uniforms.is_empty() {
            return;
        }
        let slots = self.next_slot.load(Ordering::Relaxed);
        if slots > self.uniform_capacity {
            let new_cap = slots.next_power_of_two().max(128);
            self.uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(self.uniform_stride) * u64::from(new_cap),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.uniform_bg = make_dyn_bg(device, &self.surface_uniform_bgl, &self.uniform_buf);
            self.uniform_capacity = new_cap;
        }
        queue.write_buffer(&self.uniform_buf, 0, &self.staged_uniforms);
        self.staged_uniforms.clear();
    }
}

pub(crate) fn paint_backdrop(painter: &egui::Painter, rect: Rect) {
    if !rect.is_positive() {
        return;
    }
    painter
        .ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("inst_bd_rect"), rect));
    painter.add(Shape::Callback(Callback::new_paint_callback(
        rect,
        BackdropCallback,
    )));
}

pub(crate) fn glass_card_shape(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    tint_alpha: f32,
) -> Shape {
    if rect.width().min(rect.height()) < 6.0 || !painter.clip_rect().intersects(rect) {
        return Shape::Noop;
    }
    let ctx = painter.ctx();
    let source_rect = ctx
        .data(|d| d.get_temp::<Rect>(egui::Id::unique("inst_bd_rect")))
        .unwrap_or_else(|| ctx.content_rect());
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    Shape::Callback(Callback::new_paint_callback(
        rect,
        SurfaceCallback {
            rect,
            source_rect,
            radius,
            pointer,
            accent: widgets::active_accent(),
            tint_alpha,
            slot: AtomicU32::new(u32::MAX),
        },
    ))
}

struct BackdropCallback;

impl CallbackTrait for BackdropCallback {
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

struct SurfaceCallback {
    rect: Rect,
    source_rect: Rect,
    radius: f32,
    pointer: Option<Pos2>,
    accent: Color32,
    tint_alpha: f32,
    slot: AtomicU32,
}

impl CallbackTrait for SurfaceCallback {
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
        let ptr = self.pointer.unwrap_or(Pos2::ZERO);
        let tint = color32_to_linear_rgb(widgets::SHELL);
        let accent = color32_to_linear_rgb(self.accent);
        let slot = glass.stage(GlassUniform {
            rect_px: [
                self.rect.left() * ppp,
                self.rect.top() * ppp,
                (self.rect.width() * ppp).max(1.0),
                (self.rect.height() * ppp).max(1.0),
            ],
            source_rect_px: [
                self.source_rect.left() * ppp,
                self.source_rect.top() * ppp,
                (self.source_rect.width() * ppp).max(1.0),
                (self.source_rect.height() * ppp).max(1.0),
            ],
            pointer_px: [
                ptr.x * ppp,
                ptr.y * ppp,
                if self.pointer.is_some() { 1.0 } else { 0.0 },
                0.0,
            ],
            tint_rgba: [tint[0], tint[1], tint[2], self.tint_alpha],
            accent_rgb: [accent[0], accent[1], accent[2], self.radius * ppp],
            params: [
                13.5 * ppp,
                0.24,
                0.86,
                if glass.output_is_srgb { 0.0 } else { 1.0 },
            ],
        });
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
            glass.flush(device, queue);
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
        let offset = slot * glass.uniform_stride;
        render_pass.set_pipeline(&glass.surface_pipeline);
        render_pass.set_bind_group(0, &glass.uniform_bg, &[offset]);
        render_pass.set_bind_group(1, &glass.surface_source_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_fullscreen"),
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

fn run_pass(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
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
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}

fn make_blur_bg(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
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

fn make_dyn_bg(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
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
