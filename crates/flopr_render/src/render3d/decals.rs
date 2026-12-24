use crate::render3d::types::Camera3DUniform;
use crate::types::srgb_rgba_to_linear;
use bytemuck::{Pod, Zeroable};
use flopr_core::{Decal3D, EngineWorld, EntityMeta};
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct DecalUniform {
    model: [[f32; 4]; 4],
    inv_model: [[f32; 4]; 4],
    color_linear: [f32; 4],
    params: [f32; 4],
}

const CUBE_VERTS: [[f32; 3]; 8] = [
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [0.5, 0.5, -0.5],
    [-0.5, 0.5, -0.5],
    [-0.5, -0.5, 0.5],
    [0.5, -0.5, 0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5],
];

const CUBE_INDICES: [u16; 36] = [
    0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 4, 7, 0, 7, 3, 1,
    2, 6, 1, 6, 5,
];

pub(crate) struct DecalPass {
    scene_bgl: wgpu::BindGroupLayout,
    decal_bgl: wgpu::BindGroupLayout,
    pipe: wgpu::RenderPipeline,
    cube_vb: wgpu::Buffer,
    cube_ib: wgpu::Buffer,
    sampler: wgpu::Sampler,
    white_view: wgpu::TextureView,
    tex_cache: HashMap<String, Option<wgpu::TextureView>>,
}

impl DecalPass {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_decal_scene_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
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
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let decal_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_decal_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<DecalUniform>() as u64,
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_decal_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/decal.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_decal_layout"),
            bind_group_layouts: &[Some(&scene_bgl), Some(&decal_bgl)],
            immediate_size: 0,
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_decal_pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x3,
                    }],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let cube_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_decal_cube_vb"),
            contents: bytemuck::cast_slice(&CUBE_VERTS),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let cube_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_decal_cube_ib"),
            contents: bytemuck::cast_slice(&CUBE_INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_decal_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_decal_white"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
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

        Self {
            scene_bgl,
            decal_bgl,
            pipe,
            cube_vb,
            cube_ib,
            sampler,
            white_view,
            tex_cache: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.tex_cache.clear();
    }

    fn resolve_tex(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        rel_path: &str,
    ) -> Option<&wgpu::TextureView> {
        let key = rel_path.trim();
        if key.is_empty() {
            return None;
        }
        if !self.tex_cache.contains_key(key) {
            let loaded = world.read_project_bytes(key).ok().and_then(|bytes| {
                let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
                let (w, h) = img.dimensions();
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("flopr_decal_tex"),
                    size: wgpu::Extent3d {
                        width: w.max(1),
                        height: h.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    img.as_raw(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d {
                        width: w.max(1),
                        height: h.max(1),
                        depth_or_array_layers: 1,
                    },
                );
                Some(tex.create_view(&wgpu::TextureViewDescriptor::default()))
            });
            self.tex_cache.insert(key.to_string(), loaded);
        }
        self.tex_cache.get(key).and_then(Option::as_ref)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        world: &EngineWorld,
        cam_buffer: &wgpu::Buffer,
        hdr_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
    ) {
        let mut decals: Vec<(i32, u64, Mat4, Decal3D)> = Vec::new();
        for (meta, decal) in world.ecs.query::<(&EntityMeta, &Decal3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) || decal.opacity <= 0.001 {
                continue;
            }
            let sz = Vec3::new(
                decal.size[0].max(0.05),
                decal.size[1].max(0.05),
                decal.size[2].max(0.05),
            );
            let model = world.world_matrix(meta.id) * Mat4::from_scale(sz);
            decals.push((decal.layer_order, meta.id, model, decal.clone()));
        }
        if decals.is_empty() {
            return;
        }
        decals.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let scene_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_decal_scene_bg"),
            layout: &self.scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
            ],
        });

        for (_, _, _, d) in &decals {
            let _ = self.resolve_tex(device, queue, world, &d.texture_path);
        }

        let mut bgs = Vec::with_capacity(decals.len());
        for (_, _, model, d) in &decals {
            let key = d.texture_path.trim();
            let loaded_tex = if key.is_empty() {
                None
            } else {
                self.tex_cache.get(key).and_then(Option::as_ref)
            };
            let has_tex = loaded_tex.is_some();
            let view = loaded_tex.unwrap_or(&self.white_view);
            let u = DecalUniform {
                model: model.to_cols_array_2d(),
                inv_model: model.inverse().to_cols_array_2d(),
                color_linear: srgb_rgba_to_linear(d.color),
                params: [
                    d.opacity.clamp(0.0, 1.0),
                    if has_tex { 1.0 } else { 0.0 },
                    d.roughness.clamp(0.04, 1.0),
                    d.normal_strength,
                ],
            };
            let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("flopr_decal_u"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flopr_decal_bg"),
                layout: &self.decal_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            }));
        }

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flopr_decal_pass"),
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
        rpass.set_pipeline(&self.pipe);
        rpass.set_bind_group(0, &scene_bg, &[]);
        rpass.set_vertex_buffer(0, self.cube_vb.slice(..));
        rpass.set_index_buffer(self.cube_ib.slice(..), wgpu::IndexFormat::Uint16);
        for bg in &bgs {
            rpass.set_bind_group(1, bg, &[]);
            rpass.draw_indexed(0..CUBE_INDICES.len() as u32, 0, 0..1);
        }
    }
}
