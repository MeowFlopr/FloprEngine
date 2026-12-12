pub(crate) mod culling;
pub(crate) mod debug_lines;
pub(crate) mod dof;
mod gtao;
pub(crate) mod hdr_post;
pub(crate) mod ibl;
pub(crate) mod local_shadows;
pub(crate) mod material_gpu;
pub(crate) mod mesh_cache;
pub(crate) mod outline;
pub(crate) mod procedural_materials;
pub(crate) mod shadow_pass;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gtao;
pub(crate) mod types;
pub(crate) mod volumetric;

use crate::texture::TextureCache;
use crate::types::{EditorCameraOverride, RenderOptions, srgb_rgba_to_linear};
use culling::Frustum3D;
use debug_lines::{
    push_area_light_gizmo, push_camera_frustum_gizmo, push_colliders_3d, push_light_gizmo,
    push_wire_aabb,
};
use gtao::{GtaoPass, create_scene_bg};
use ibl::HdriIblCache;
use local_shadows::{LocalShadowJob, LocalShadowPass};
use flopr_core::{
    AlphaMode3D, Animator3D, Billboard3D, CameraMode, EngineWorld, EntityMeta, Light3D,
    LightKind3D, Material3D, MaterialPattern3D, Mesh3D, MeshKind, ParticleEmitter3D, Terrain3D,
    evaluate_node_matrices_named, evaluate_skinning_matrices_with_nodes, transform_forward,
    transform_right, transform_up,
};
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx::perspective, view::look_at_mat4},
};
use hdr_post::HdrPostPass;
use material_gpu::{MaterialGpuCache, resolve_asset_submesh_material};
use mesh_cache::{GpuSubmesh, Mesh3DCache, kind_key};
use outline::{MSAA_SAMPLE_COUNT, make_outline_pipeline};
use shadow_pass::{ShadowDrawRef, ShadowPass};
use std::num::NonZeroU64;
use types::{
    BillboardVertex3D, Camera3DUniform, Light3DGpu, LightBufferGpu, LineVertex3D,
    LocalShadowUniformGpu, MAX_LIGHTS_3D, Object3DGpu, ShadowUniformGpu, Vertex3DGpu,
};
use volumetric::VolumetricPass;
use wgpu::util::DeviceExt;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum MeshSourceKey {
    Primitive(u8),
    Asset(String, usize, usize),
    Terrain(u64),
}

struct PendingDraw3D {
    mesh_key: MeshSourceKey,
    mat_key: u64,
    double_sided: bool,
    alpha_masked: bool,
    has_outline: bool,
    cast_shadows: bool,
    visible_cam: bool,
    is_skinned: bool,
    dist_sq: f32,
    gpu_obj: Object3DGpu,
}

struct DrawItem3D {
    mesh_key: MeshSourceKey,
    obj_idx: u32,
    mat_key: u64,
    double_sided: bool,
    alpha_masked: bool,
    has_outline: bool,
    cast_shadows: bool,
    visible_cam: bool,
    is_skinned: bool,
}

struct BillboardDraw {
    vertex_start: u32,
    vertex_count: u32,
    texture: Option<String>,
    pixel_art: bool,
    additive: bool,
    soft_fallback: bool,
}

pub(crate) struct Renderer3D {
    cam_buffer: wgpu::Buffer,
    lights_buffer: wgpu::Buffer,
    shadow_u_buffer: wgpu::Buffer,
    local_shadow_u_buffer: wgpu::Buffer,
    scene_bgl: wgpu::BindGroupLayout,
    scene_bg: wgpu::BindGroup,
    object_bgl: wgpu::BindGroupLayout,
    object_buffer: wgpu::Buffer,
    object_cap: usize,
    bone_buffer: wgpu::Buffer,
    bone_cap: usize,
    object_bg: wgpu::BindGroup,
    pbr_opaque: wgpu::RenderPipeline,
    pbr_opaque_ds: wgpu::RenderPipeline,
    pbr_blend: wgpu::RenderPipeline,
    pbr_blend_ds: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    debug_pipeline: wgpu::RenderPipeline,
    bb_pipeline_alpha: wgpu::RenderPipeline,
    bb_pipeline_add: wgpu::RenderPipeline,
    line_vb: Option<wgpu::Buffer>,
    line_vb_cap: usize,
    bb_vb: Option<wgpu::Buffer>,
    bb_vb_cap: usize,
    soft_particle_bg: wgpu::BindGroup,
    pub meshes: Mesh3DCache,
    pub materials: MaterialGpuCache,
    pub ibl_cache: HdriIblCache,
    shadow_pass: ShadowPass,
    local_shadows: LocalShadowPass,
    gtao_pass: GtaoPass,
    volumetric_pass: VolumetricPass,
    hdr_post: HdrPostPass,
    last_scene_generation: u64,
    last_opaque_draw_calls: u32,
    last_opaque_instances: u32,
}

fn create_object_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    obj_buf: &wgpu::Buffer,
    bone_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("flopr_obj3d_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: obj_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: bone_buf.as_entire_binding(),
            },
        ],
    })
}

fn create_soft_particle_bg(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex_bgl: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    let size = 64u32;
    let mut pixels = vec![255u8; (size * size * 4) as usize];
    let half = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - half) / half;
            let dy = (y as f32 - half) / half;
            let dist = (dx * dx + dy * dy).sqrt().min(1.0);
            let t = ((1.0 - dist) / 0.88).clamp(0.0, 1.0);
            let s = t * t * (3.0 - 2.0 * t);
            let alpha = (s.powf(1.6) * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = ((y * size + x) * 4) as usize;
            pixels[idx + 3] = alpha;
        }
    }
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("flopr_soft_particle_tex"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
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
        &pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size * 4),
            rows_per_image: Some(size),
        },
        wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("flopr_soft_particle_sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("flopr_soft_particle_bg"),
        layout: tex_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

fn make_pbr_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    cull: Option<wgpu::Face>,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(Vertex3DGpu::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend,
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
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: MSAA_SAMPLE_COUNT,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}

impl Renderer3D {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        tex_bgl: &wgpu::BindGroupLayout,
    ) -> Self {
        let materials = MaterialGpuCache::new(device, queue);
        let meshes = Mesh3DCache::default();

        let init_cam = Camera3DUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            view: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [0.0; 4],
            ambient_ibl: [0.25, 0.25, 0.30, 0.65],
            sun_dir_int: [0.4, 0.85, 0.35, 2.0],
            sun_color_flags: [1.0; 4],
            sky_top: [0.16, 0.38, 0.78, 0.0],
            sky_horizon: [0.64, 0.78, 0.92, 0.0],
            sky_ground: [0.18, 0.16, 0.14, 0.01],
            fog_color_range: [0.6, 0.7, 0.8, 25.0],
            fog_end_exposure: [180.0, 1.0, 0.0, 0.0],
            viewport_params: [1.0, 1.0, 1.0, 1.0],
            sky_atmosphere: [0.42, 0.015, 0.35, 0.0],
            hdri_params: [0.0; 4],
            vol_params: [0.0, 0.62, 24.0, 0.1],
        };
        let cam_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_3d_cam_u"),
            contents: bytemuck::bytes_of(&init_cam),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let lights_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_3d_lights_u"),
            contents: bytemuck::bytes_of(&LightBufferGpu::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let init_shadow = ShadowUniformGpu {
            light_vp: [Mat4::IDENTITY.to_cols_array_2d(); 3],
            splits: [15.0, 40.0, 90.0, 0.0012],
        };
        let shadow_u_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_3d_shadow_u"),
            contents: bytemuck::bytes_of(&init_shadow),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let local_shadow_u_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_3d_local_shadow_u"),
            contents: bytemuck::bytes_of(&LocalShadowUniformGpu::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let object_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_obj3d_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<Object3DGpu>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(64),
                    },
                    count: None,
                },
            ],
        });

        let shadow_pass = ShadowPass::new(device, &object_bgl);
        let local_shadows = LocalShadowPass::new(device, &object_bgl);
        let ibl_cache = HdriIblCache::new(device, queue);
        let gtao_pass = GtaoPass::new(device, queue, &cam_buffer, &object_bgl);

        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_3d_scene_bgl"),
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<LightBufferGpu>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<ShadowUniformGpu>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<LocalShadowUniformGpu>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let scene_bg = create_scene_bg(
            device,
            &scene_bgl,
            &cam_buffer,
            &lights_buffer,
            &shadow_u_buffer,
            &shadow_pass,
            &gtao_pass,
            &local_shadow_u_buffer,
            &local_shadows,
            &ibl_cache,
        );
        let volumetric_pass = VolumetricPass::new(device, queue, &scene_bgl);

        let object_cap = 256usize;
        let bone_cap = 256usize;
        let object_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flopr_obj3d_buf"),
            size: (object_cap * std::mem::size_of::<Object3DGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bone_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flopr_bone3d_buf"),
            size: (bone_cap * 64) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let object_bg = create_object_bg(device, &object_bgl, &object_buffer, &bone_buffer);

        let pbr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_pbr_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/pbr.wgsl").into()),
        });
        let pbr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_pbr_layout"),
            bind_group_layouts: &[
                Some(&scene_bgl),
                Some(&object_bgl),
                Some(&materials.bind_group_layout),
            ],
            immediate_size: 0,
        });
        let pbr_opaque = make_pbr_pipeline(
            device,
            &pbr_shader,
            &pbr_layout,
            Some(wgpu::Face::Back),
            None,
            true,
            "flopr_pbr_opaque",
        );
        let pbr_opaque_ds = make_pbr_pipeline(
            device,
            &pbr_shader,
            &pbr_layout,
            None,
            None,
            true,
            "flopr_pbr_opaque_ds",
        );
        let pbr_blend = make_pbr_pipeline(
            device,
            &pbr_shader,
            &pbr_layout,
            Some(wgpu::Face::Back),
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            "flopr_pbr_blend",
        );
        let pbr_blend_ds = make_pbr_pipeline(
            device,
            &pbr_shader,
            &pbr_layout,
            None,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            "flopr_pbr_blend_ds",
        );
        let outline_pipeline = make_outline_pipeline(device, &pbr_layout, MSAA_SAMPLE_COUNT);

        let cam_only_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_3d_cam_only_bgl"),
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
        let _ = cam_only_bgl;

        let cam_only_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_3d_scene_only_layout"),
            bind_group_layouts: &[Some(&scene_bgl)],
            immediate_size: 0,
        });

        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_sky_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/sky.wgsl").into()),
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_sky_pipeline"),
            layout: Some(&cam_only_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_grid3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/grid3d.wgsl").into()),
        });
        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_grid3d_pipeline"),
            layout: Some(&cam_only_layout),
            vertex: wgpu::VertexState {
                module: &grid_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &grid_shader,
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
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let debug_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_debug3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/debug3d.wgsl").into()),
        });
        let debug_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_debug3d_pipeline"),
            layout: Some(&cam_only_layout),
            vertex: wgpu::VertexState {
                module: &debug_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(LineVertex3D::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &debug_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLE_COUNT,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let bb_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_billboard3d_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/billboard3d.wgsl").into()),
        });
        let bb_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_billboard3d_layout"),
            bind_group_layouts: &[Some(&scene_bgl), Some(tex_bgl)],
            immediate_size: 0,
        });
        let mk_bb = |blend: wgpu::BlendState, lbl: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(lbl),
                layout: Some(&bb_layout),
                vertex: wgpu::VertexState {
                    module: &bb_shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(BillboardVertex3D::layout())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &bb_shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: MSAA_SAMPLE_COUNT,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let add_blend = crate::pipeline::additive_blend_state();
        let bb_pipeline_alpha = mk_bb(wgpu::BlendState::ALPHA_BLENDING, "flopr_bb3d_alpha");
        let bb_pipeline_add = mk_bb(add_blend, "flopr_bb3d_add");

        let soft_particle_bg = create_soft_particle_bg(device, queue, tex_bgl);
        let hdr_post = HdrPostPass::new(device, target_format);

        Self {
            cam_buffer,
            lights_buffer,
            shadow_u_buffer,
            local_shadow_u_buffer,
            scene_bgl,
            scene_bg,
            object_bgl,
            object_buffer,
            object_cap,
            bone_buffer,
            bone_cap,
            object_bg,
            pbr_opaque,
            pbr_opaque_ds,
            pbr_blend,
            pbr_blend_ds,
            outline_pipeline,
            sky_pipeline,
            grid_pipeline,
            debug_pipeline,
            bb_pipeline_alpha,
            bb_pipeline_add,
            line_vb: None,
            line_vb_cap: 0,
            bb_vb: None,
            bb_vb_cap: 0,
            soft_particle_bg,
            meshes,
            materials,
            ibl_cache,
            shadow_pass,
            local_shadows,
            gtao_pass,
            volumetric_pass,
            hdr_post,
            last_scene_generation: 0,
            last_opaque_draw_calls: 0,
            last_opaque_instances: 0,
        }
    }

    pub fn last_3d_batch_stats(&self) -> (u32, u32) {
        (self.last_opaque_draw_calls, self.last_opaque_instances)
    }

    pub fn clear_caches(&mut self) {
        self.meshes.clear();
        self.materials.clear();
    }

    fn ensure_object_and_bone_capacity(&mut self, device: &wgpu::Device, obj_need: usize, bone_need: usize) {
        let mut rebuild_bg = false;
        if obj_need > self.object_cap {
            self.object_cap = obj_need.next_power_of_two().max(256);
            self.object_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("flopr_obj3d_buf"),
                size: (self.object_cap * std::mem::size_of::<Object3DGpu>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if bone_need > self.bone_cap {
            self.bone_cap = bone_need.next_power_of_two().max(256);
            self.bone_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("flopr_bone3d_buf"),
                size: (self.bone_cap * 64) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            rebuild_bg = true;
        }
        if rebuild_bg {
            self.object_bg = create_object_bg(device, &self.object_bgl, &self.object_buffer, &self.bone_buffer);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        _depth_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        world: &EngineWorld,
        options: &RenderOptions,
        textures_2d: &mut TextureCache,
    ) {
        if self.last_scene_generation != world.scene_generation {
            self.last_scene_generation = world.scene_generation;
        }
        self.last_opaque_draw_calls = 0;
        self.last_opaque_instances = 0;
        let w = width.max(1);
        let h = height.max(1);
        let aspect = w as f32 / h as f32;

        let (cam_pos, cam_view, cam_proj, fov_rad, near) = compute_camera_3d(world, aspect, options.camera_override);
        let view_proj = cam_proj * cam_view;
        let inv_view_proj = view_proj.inverse();
        let frustum = Frustum3D::from_view_proj(view_proj);

        let mut env = world.env3d.clone();
        let ibl_changed = self
            .ibl_cache
            .sync(device, queue, world, env.hdri_path.as_deref());
        let mut sun_dir = Vec3::from_array(env.sun_direction).normalize_or_zero();
        let mut sun_color = env.sun_color;
        let mut sun_intensity = env.sun_intensity;
        let mut shadows_enabled = env.shadows_enabled;

        let mut light_buf = LightBufferGpu::default();
        let mut light_count = 0usize;
        let mut primary_dir_found = false;
        let mut debug_verts: Vec<LineVertex3D> = Vec::new();
        let mut local_shadow_jobs: Vec<LocalShadowJob> = Vec::new();

        for (meta, lgt) in world.ecs.query::<(&EntityMeta, &Light3D)>().iter() {
            if !lgt.enabled || !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = world.world_transform(meta.id);
            let pos = Vec3::from_array(wt.position);
            let fwd = Vec3::from_array(transform_forward(&wt)).normalize_or_zero();
            let right_v = Vec3::from_array(transform_right(&wt)).normalize_or_zero();
            let up_v = Vec3::from_array(transform_up(&wt)).normalize_or_zero();
            let lin_col = srgb_rgba_to_linear([lgt.color[0], lgt.color[1], lgt.color[2], 1.0]);

            if options.show_camera_bounds {
                match lgt.kind {
                    LightKind3D::Area { width, height, .. } => {
                        push_area_light_gizmo(
                            &mut debug_verts,
                            pos,
                            fwd,
                            right_v,
                            up_v,
                            width * 0.5,
                            height * 0.5,
                            lgt.color,
                        );
                    }
                    _ => {
                        let range = match lgt.kind {
                            LightKind3D::Point { range } | LightKind3D::Spot { range, .. } => range,
                            LightKind3D::Directional | LightKind3D::Area { .. } => 0.0,
                        };
                        push_light_gizmo(
                            &mut debug_verts,
                            pos,
                            fwd,
                            lgt.color,
                            matches!(lgt.kind, LightKind3D::Directional),
                            range,
                        );
                    }
                }
            }

            if matches!(lgt.kind, LightKind3D::Directional) && !primary_dir_found {
                primary_dir_found = true;
                sun_dir = if fwd.length_squared() > 1e-5 { fwd } else { sun_dir };
                sun_color = lgt.color;
                sun_intensity = lgt.intensity;
                shadows_enabled = env.shadows_enabled && lgt.cast_shadows;
                continue;
            }

            if light_count >= MAX_LIGHTS_3D {
                continue;
            }
            let shadow_slot = if lgt.cast_shadows && env.shadows_enabled {
                LocalShadowPass::build_jobs_for_light(
                    lgt.kind,
                    pos,
                    fwd,
                    lgt.shadow_bias.max(0.0001),
                    &mut local_shadow_jobs,
                )
            } else {
                -1.0
            };
            let (kind_f, range, inner_c, outer_c, area_r, area_u) = match lgt.kind {
                LightKind3D::Directional => (0.0, 0.0, 0.0, 0.0, [0.0; 4], [0.0; 4]),
                LightKind3D::Point { range } => (1.0, range, 0.0, 0.0, [0.0; 4], [0.0; 4]),
                LightKind3D::Spot {
                    range,
                    inner_cone_deg,
                    outer_cone_deg,
                } => (
                    2.0,
                    range,
                    inner_cone_deg.to_radians().cos(),
                    outer_cone_deg.clamp(inner_cone_deg + 0.5, 89.0).to_radians().cos(),
                    [0.0; 4],
                    [0.0; 4],
                ),
                LightKind3D::Area {
                    width,
                    height,
                    range,
                    double_sided,
                } => (
                    3.0,
                    range,
                    if double_sided { 1.0 } else { 0.0 },
                    0.0,
                    [right_v.x, right_v.y, right_v.z, (width * 0.5).max(0.02)],
                    [up_v.x, up_v.y, up_v.z, (height * 0.5).max(0.02)],
                ),
            };
            light_buf.items[light_count] = Light3DGpu {
                pos_range: [pos.x, pos.y, pos.z, range],
                dir_kind: [fwd.x, fwd.y, fwd.z, kind_f],
                color_int: [
                    lin_col[0] * lgt.intensity,
                    lin_col[1] * lgt.intensity,
                    lin_col[2] * lgt.intensity,
                    inner_c,
                ],
                spot_params: [
                    outer_c,
                    shadow_slot,
                    lgt.shadow_bias.max(0.0001),
                    lgt.volumetric.max(0.0),
                ],
                area_right_hw: area_r,
                area_up_hh: area_u,
            };
            light_count += 1;
        }
        light_buf.count[0] = light_count as u32;
        let local_shadow_u = LocalShadowPass::make_uniform(&local_shadow_jobs);

        if options.show_camera_bounds {
            for (meta, cam) in world.ecs.query::<(&EntityMeta, &flopr_core::Camera)>().iter() {
                if !world.is_entity_active_in_hierarchy(meta.id) {
                    continue;
                }
                if let CameraMode::Perspective3D { target, .. } = cam.mode {
                    let wt = world.world_transform(meta.id);
                    let p = Vec3::from_array(wt.position);
                    let (fwd, right, up) = if cam.use_transform_rotation {
                        (
                            Vec3::from_array(transform_forward(&wt)),
                            Vec3::from_array(transform_right(&wt)),
                            Vec3::from_array(transform_up(&wt)),
                        )
                    } else {
                        let f = (Vec3::from_array(target) - p).normalize_or_zero();
                        let r = f.cross(Vec3::Y).normalize_or_zero();
                        let u = r.cross(f).normalize_or_zero();
                        (f, r, u)
                    };
                    push_camera_frustum_gizmo(&mut debug_verts, p, fwd, right, up, [0.45, 0.85, 1.0, 0.9]);
                }
            }
        }
        if options.show_colliders {
            push_colliders_3d(&mut debug_verts, world);
        }

        let to_sun = if sun_dir.length_squared() > 1e-6 {
            -sun_dir.normalize()
        } else {
            Vec3::new(0.45, 0.82, 0.35).normalize()
        };
        let sun_lin = srgb_rgba_to_linear([sun_color[0], sun_color[1], sun_color[2], 1.0]);
        let amb_lin = srgb_rgba_to_linear([
            world.ambient_color[0],
            world.ambient_color[1],
            world.ambient_color[2],
            1.0,
        ]);
        let sky_top_lin = srgb_rgba_to_linear([env.sky_top_color[0], env.sky_top_color[1], env.sky_top_color[2], 1.0]);
        let sky_hor_lin = srgb_rgba_to_linear([
            env.sky_horizon_color[0],
            env.sky_horizon_color[1],
            env.sky_horizon_color[2],
            1.0,
        ]);
        let sky_gnd_lin = srgb_rgba_to_linear([
            env.sky_ground_color[0],
            env.sky_ground_color[1],
            env.sky_ground_color[2],
            1.0,
        ]);
        let fog_lin = srgb_rgba_to_linear([env.fog_color[0], env.fog_color[1], env.fog_color[2], 1.0]);

        env.shadows_enabled = shadows_enabled;
        let sky_mode_f = match env.sky_mode {
            flopr_core::SkyMode3D::Procedural => 0.0,
            flopr_core::SkyMode3D::Gradient => 1.0,
            flopr_core::SkyMode3D::SolidColor => 2.0,
            flopr_core::SkyMode3D::Hdri => 3.0,
        };
        let cam_u = Camera3DUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            view: cam_view.to_cols_array_2d(),
            camera_pos: [cam_pos.x, cam_pos.y, cam_pos.z, 1.0],
            ambient_ibl: [
                amb_lin[0] * env.ambient_intensity,
                amb_lin[1] * env.ambient_intensity,
                amb_lin[2] * env.ambient_intensity,
                env.ibl_intensity,
            ],
            sun_dir_int: [to_sun.x, to_sun.y, to_sun.z, sun_intensity],
            sun_color_flags: [
                sun_lin[0],
                sun_lin[1],
                sun_lin[2],
                if shadows_enabled { 1.0 } else { 0.0 },
            ],
            sky_top: [sky_top_lin[0], sky_top_lin[1], sky_top_lin[2], sky_mode_f],
            sky_horizon: [
                sky_hor_lin[0],
                sky_hor_lin[1],
                sky_hor_lin[2],
                if env.fog_enabled { 1.0 } else { 0.0 },
            ],
            sky_ground: [sky_gnd_lin[0], sky_gnd_lin[1], sky_gnd_lin[2], env.fog_density],
            fog_color_range: [fog_lin[0], fog_lin[1], fog_lin[2], env.fog_start],
            fog_end_exposure: [env.fog_end, env.exposure, 0.0, world.elapsed as f32],
            viewport_params: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
            sky_atmosphere: [
                env.cloud_coverage.clamp(0.0, 1.0),
                env.cloud_speed,
                env.horizon_haze.clamp(0.0, 1.0),
                0.0,
            ],
            hdri_params: [
                if self.ibl_cache.has_hdri() { 1.0 } else { 0.0 },
                env.hdri_rotation_deg.to_radians(),
                env.fog_height_falloff.max(0.0),
                env.fog_base_height,
            ],
            vol_params: [
                env.volumetric_intensity.max(0.0),
                env.volumetric_anisotropy.clamp(-0.85, 0.92),
                env.volumetric_steps.clamp(8, 48) as f32,
                near,
            ],
        };

        let shadow_u = self.shadow_pass.compute_cascades(
            cam_view,
            fov_rad,
            aspect,
            near,
            env.shadow_distance,
            env.shadow_bias,
            sun_dir,
        );

        queue.write_buffer(&self.cam_buffer, 0, bytemuck::bytes_of(&cam_u));
        queue.write_buffer(&self.lights_buffer, 0, bytemuck::bytes_of(&light_buf));
        queue.write_buffer(&self.shadow_u_buffer, 0, bytemuck::bytes_of(&shadow_u));
        queue.write_buffer(
            &self.local_shadow_u_buffer,
            0,
            bytemuck::bytes_of(&local_shadow_u),
        );

        let mut asset_paths: Vec<String> = Vec::new();
        for (meta, mesh) in world.ecs.query::<(&EntityMeta, &Mesh3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if mesh.kind == MeshKind::Asset
                && let Some(p) = &mesh.asset_path
            {
                asset_paths.push(p.clone());
            } else {
                let _ = self.meshes.get_or_build_primitive(device, mesh.kind);
            }
        }
        for p in asset_paths {
            self.meshes.ensure_asset_loaded(device, world, &p);
        }

        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();

        let mut gpu_bones: Vec<[[f32; 4]; 4]> = vec![Mat4::IDENTITY.to_cols_array_2d()];
        let mut opaque_pending: Vec<PendingDraw3D> = Vec::new();
        let mut trans_pending: Vec<PendingDraw3D> = Vec::new();

        for (meta, mesh, mat_opt, anim_opt) in world
            .ecs
            .query::<(
                &EntityMeta,
                &Mesh3D,
                Option<&Material3D>,
                Option<&Animator3D>,
            )>()
            .iter()
        {
            if options.exclude_mesh_id == Some(meta.id) || !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let model = world.world_matrix(meta.id);
            let normal_mat = model.inverse().transpose();
            let wt = world.world_transform(meta.id);
            let dist_sq = (Vec3::from_array(wt.position) - cam_pos).length_squared();

            if mesh.kind == MeshKind::Asset
                && let Some(ap) = mesh.asset_path.as_deref()
                && let Some(asset) = self.meshes.get_asset(ap)
            {
                let asset_tint = if mat_opt.is_some() || !asset.materials.is_empty() {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    srgb_rgba_to_linear(mesh.color)
                };
                let single_idx = if mesh.submesh > 0 {
                    Some((mesh.submesh as usize).min(asset.submeshes.len().saturating_sub(1)))
                } else {
                    None
                };
                let needs_anim_eval = anim_opt.is_some_and(|a| {
                    asset.has_node_animations
                        || !a.bone_overrides.is_empty()
                        || a.overlay_clip.is_some()
                });
                let anim_node_mats = needs_anim_eval.then(|| {
                    evaluate_node_matrices_named(
                        &asset.node_rest_poses,
                        &asset.node_names,
                        &asset.animations,
                        anim_opt,
                    )
                });
                let node_globals = anim_node_mats
                    .as_deref()
                    .unwrap_or(&asset.rest_node_globals);
                for nd in &asset.node_draws {
                    if let Some(target_m) = single_idx
                        && nd.mesh_index != target_m
                    {
                        continue;
                    }
                    let local_mat = nd
                        .node_index
                        .and_then(|ni| node_globals.get(ni).copied())
                        .unwrap_or(nd.local_matrix);
                    let part_model = model * local_mat;
                    let part_normal = part_model.inverse().transpose();
                    let mut bone_offset = 0u32;
                    let mut bone_count = 0u32;
                    if let Some(skin_idx) = nd.skin_index
                        && let Some(skel) = asset.skeletons.get(skin_idx)
                        && !skel.joints.is_empty()
                    {
                        let mats = evaluate_skinning_matrices_with_nodes(
                            skel,
                            node_globals,
                            nd.node_index,
                        );
                        bone_offset = gpu_bones.len() as u32;
                        bone_count = mats.len() as u32;
                        for m in mats {
                            gpu_bones.push(m.to_cols_array_2d());
                        }
                    }
                    let gpu_obj = Object3DGpu {
                        model: part_model.to_cols_array_2d(),
                        normal_mat: part_normal.to_cols_array_2d(),
                        tint_linear: asset_tint,
                        flags: [
                            bone_offset,
                            bone_count,
                            if mesh.receive_shadows { 1 } else { 0 },
                            0,
                        ],
                    };
                    if let Some(prims) = asset.submeshes.get(nd.mesh_index) {
                        for (pi, prim) in prims.iter().enumerate() {
                            if options.is_selected(meta.id) {
                                push_wire_aabb(
                                    &mut debug_verts,
                                    part_model,
                                    prim.aabb_min,
                                    prim.aabb_max,
                                    [1.0, 0.85, 0.25, 1.0],
                                );
                            }
                            let visible_cam = frustum.intersects_aabb(part_model, prim.aabb_min, prim.aabb_max);
                            if !visible_cam && !mesh.cast_shadows {
                                continue;
                            }
                            let embedded = prim.material_index.and_then(|mi| asset.materials.get(mi));
                            let (resolved_mat, emb_idx) =
                                resolve_asset_submesh_material(mat_opt, embedded, mesh.unlit);
                            let mat_key = self.materials.get_or_build_key(
                                device,
                                queue,
                                &resolved_mat,
                                project_root,
                                pack,
                                Some(ap),
                                &asset.textures,
                                emb_idx,
                            );
                            let transparent = matches!(resolved_mat.alpha_mode, AlphaMode3D::Blend)
                                || (!matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. })
                                    && resolved_mat.base_color[3] < 0.999);
                            let pending = PendingDraw3D {
                                mesh_key: MeshSourceKey::Asset(ap.to_string(), nd.mesh_index, pi),
                                mat_key,
                                double_sided: resolved_mat.double_sided,
                                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                                has_outline: resolved_mat.outline_width > 0.0001,
                                cast_shadows: mesh.cast_shadows,
                                visible_cam,
                                is_skinned: bone_count > 0,
                                dist_sq,
                                gpu_obj,
                            };
                            if transparent {
                                trans_pending.push(pending);
                            } else {
                                opaque_pending.push(pending);
                            }
                        }
                    }
                }
                continue;
            }

            let tint_linear = if mat_opt.is_some() {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                srgb_rgba_to_linear(mesh.color)
            };
            let gpu_obj = Object3DGpu {
                model: model.to_cols_array_2d(),
                normal_mat: normal_mat.to_cols_array_2d(),
                tint_linear,
                flags: [0, 0, if mesh.receive_shadows { 1 } else { 0 }, 0],
            };

            let sub = self.meshes.get_or_build_primitive(device, mesh.kind);
            if options.is_selected(meta.id) {
                push_wire_aabb(&mut debug_verts, model, sub.aabb_min, sub.aabb_max, [1.0, 0.85, 0.25, 1.0]);
            }
            let visible_cam = frustum.intersects_aabb(model, sub.aabb_min, sub.aabb_max);
            if !visible_cam && !mesh.cast_shadows {
                continue;
            }
            let mut resolved_mat = mat_opt.cloned().unwrap_or_else(|| Material3D {
                unlit: mesh.unlit,
                ..Default::default()
            });
            if mat_opt.is_none() && mesh.unlit {
                resolved_mat.unlit = true;
            }
            let mat_key = self.materials.get_or_build_key(
                device,
                queue,
                &resolved_mat,
                project_root,
                pack,
                None,
                &[],
                [None; 5],
            );
            let transparent = matches!(resolved_mat.alpha_mode, AlphaMode3D::Blend)
                || (!matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. })
                    && (resolved_mat.base_color[3] < 0.999
                        || (mat_opt.is_none() && mesh.color[3] < 0.999)));
            let pending = PendingDraw3D {
                mesh_key: MeshSourceKey::Primitive(kind_key(mesh.kind)),
                mat_key,
                double_sided: resolved_mat.double_sided,
                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                has_outline: resolved_mat.outline_width > 0.0001,
                cast_shadows: mesh.cast_shadows,
                visible_cam,
                is_skinned: false,
                dist_sq,
                gpu_obj,
            };
            if transparent {
                trans_pending.push(pending);
            } else {
                opaque_pending.push(pending);
            }
        }

        for (meta, ter, mat_opt) in world
            .ecs
            .query::<(&EntityMeta, &Terrain3D, Option<&Material3D>)>()
            .iter()
        {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let t_key = self.meshes.get_or_build_terrain(device, ter);
            let Some(sub) = self.meshes.get_terrain(t_key) else {
                continue;
            };
            let model = world.world_matrix(meta.id);
            let normal_mat = model.inverse().transpose();
            let wt = world.world_transform(meta.id);
            let dist_sq = (Vec3::from_array(wt.position) - cam_pos).length_squared();
            if options.is_selected(meta.id) {
                push_wire_aabb(&mut debug_verts, model, sub.aabb_min, sub.aabb_max, [0.4, 0.95, 0.55, 1.0]);
            }
            let visible_cam = frustum.intersects_aabb(model, sub.aabb_min, sub.aabb_max);
            if !visible_cam && !ter.cast_shadows {
                continue;
            }
            let resolved_mat = mat_opt.cloned().unwrap_or_else(|| Material3D {
                roughness: 0.92,
                metallic: 0.0,
                pattern: MaterialPattern3D::Grass,
                pattern_scale: 1.0,
                pattern_strength: 0.45,
                ..Default::default()
            });
            let mat_key = self.materials.get_or_build_key(
                device,
                queue,
                &resolved_mat,
                project_root,
                pack,
                None,
                &[],
                [None; 5],
            );
            let transparent = matches!(resolved_mat.alpha_mode, AlphaMode3D::Blend)
                || (!matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. })
                    && resolved_mat.base_color[3] < 0.999);
            let pending = PendingDraw3D {
                mesh_key: MeshSourceKey::Terrain(t_key),
                mat_key,
                double_sided: resolved_mat.double_sided,
                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                has_outline: resolved_mat.outline_width > 0.0001,
                cast_shadows: ter.cast_shadows,
                visible_cam,
                is_skinned: false,
                dist_sq,
                gpu_obj: Object3DGpu {
                    model: model.to_cols_array_2d(),
                    normal_mat: normal_mat.to_cols_array_2d(),
                    tint_linear: [1.0, 1.0, 1.0, 1.0],
                    flags: [0, 0, if ter.receive_shadows { 1 } else { 0 }, 0],
                },
            };
            if transparent {
                trans_pending.push(pending);
            } else {
                opaque_pending.push(pending);
            }
        }

        opaque_pending.sort_by(|a, b| {
            a.double_sided
                .cmp(&b.double_sided)
                .then_with(|| a.is_skinned.cmp(&b.is_skinned))
                .then_with(|| a.mesh_key.cmp(&b.mesh_key))
                .then_with(|| a.mat_key.cmp(&b.mat_key))
                .then_with(|| (!a.visible_cam).cmp(&!b.visible_cam))
        });
        trans_pending.sort_by(|a, b| {
            b.dist_sq
                .partial_cmp(&a.dist_sq)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut gpu_objects: Vec<Object3DGpu> =
            Vec::with_capacity(opaque_pending.len() + trans_pending.len());
        let mut opaque_items: Vec<DrawItem3D> = Vec::with_capacity(opaque_pending.len());
        let mut trans_items: Vec<DrawItem3D> = Vec::with_capacity(trans_pending.len());

        let pack_item = |p: PendingDraw3D, objs: &mut Vec<Object3DGpu>| -> DrawItem3D {
            let obj_idx = objs.len() as u32;
            objs.push(p.gpu_obj);
            DrawItem3D {
                mesh_key: p.mesh_key,
                obj_idx,
                mat_key: p.mat_key,
                double_sided: p.double_sided,
                alpha_masked: p.alpha_masked,
                has_outline: p.has_outline,
                cast_shadows: p.cast_shadows,
                visible_cam: p.visible_cam,
                is_skinned: p.is_skinned,
            }
        };
        for p in opaque_pending {
            opaque_items.push(pack_item(p, &mut gpu_objects));
        }
        for p in trans_pending {
            trans_items.push(pack_item(p, &mut gpu_objects));
        }

        if !gpu_objects.is_empty() {
            self.ensure_object_and_bone_capacity(device, gpu_objects.len(), gpu_bones.len());
            queue.write_buffer(&self.object_buffer, 0, bytemuck::cast_slice(&gpu_objects));
            queue.write_buffer(&self.bone_buffer, 0, bytemuck::cast_slice(&gpu_bones));
        }

        if (shadows_enabled || !local_shadow_jobs.is_empty()) && !opaque_items.is_empty() {
            let shadow_draws =
                build_coalesced_depth_draws(&opaque_items, &self.meshes, |it| it.cast_shadows);
            if shadows_enabled {
                self.shadow_pass
                    .render(queue, encoder, &self.object_bg, &shadow_u, &shadow_draws);
            }
            if !local_shadow_jobs.is_empty() {
                self.local_shadows.render(
                    queue,
                    encoder,
                    &self.object_bg,
                    &local_shadow_jobs,
                    &shadow_draws,
                );
            }
        }

        let mut bb_verts: Vec<BillboardVertex3D> = Vec::new();
        let mut bb_draws: Vec<BillboardDraw> = Vec::new();
        let cam_right = Vec3::new(cam_view.x_axis.x, cam_view.y_axis.x, cam_view.z_axis.x).normalize_or_zero();
        let cam_up = Vec3::new(cam_view.x_axis.y, cam_view.y_axis.y, cam_view.z_axis.y).normalize_or_zero();

        for (meta, bb) in world.ecs.query::<(&EntityMeta, &Billboard3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = world.world_transform(meta.id);
            let center = Vec3::from_array(wt.position);
            let right = cam_right * (bb.size[0] * wt.scale[0] * 0.5);
            let up = if bb.cylindrical {
                Vec3::Y * (bb.size[1] * wt.scale[1] * 0.5)
            } else {
                cam_up * (bb.size[1] * wt.scale[1] * 0.5)
            };
            let col = srgb_rgba_to_linear(bb.color);
            let vs = bb_verts.len() as u32;
            push_bb_quad(&mut bb_verts, center, right, up, col);
            if let Some(t) = &bb.texture {
                textures_2d.ensure_loaded_ex(device, queue, project_root, pack, Some(t.as_str()), bb.pixel_art, false);
            }
            bb_draws.push(BillboardDraw {
                vertex_start: vs,
                vertex_count: 6,
                texture: bb.texture.clone(),
                pixel_art: bb.pixel_art,
                additive: false,
                soft_fallback: false,
            });
        }

        for (meta, em) in world.ecs.query::<(&EntityMeta, &ParticleEmitter3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) || em.particles.is_empty() {
                continue;
            }
            let origin = Vec3::from_array(world.world_transform(meta.id).position);
            if let Some(t) = &em.texture {
                textures_2d.ensure_loaded_ex(device, queue, project_root, pack, Some(t.as_str()), false, false);
            }
            let vs = bb_verts.len() as u32;
            for p in &em.particles {
                let t = (p.age / p.lifetime.max(0.001)).clamp(0.0, 1.0);
                let sz = (p.size_start + (p.size_end - p.size_start) * t) * 0.5;
                let col_srgb = [
                    p.color_start[0] + (p.color_end[0] - p.color_start[0]) * t,
                    p.color_start[1] + (p.color_end[1] - p.color_start[1]) * t,
                    p.color_start[2] + (p.color_end[2] - p.color_start[2]) * t,
                    p.color_start[3] + (p.color_end[3] - p.color_start[3]) * t,
                ];
                let pos = if em.local_space {
                    origin + Vec3::from_array(p.pos)
                } else {
                    Vec3::from_array(p.pos)
                };
                push_bb_quad(&mut bb_verts, pos, cam_right * sz, cam_up * sz, srgb_rgba_to_linear(col_srgb));
            }
            bb_draws.push(BillboardDraw {
                vertex_start: vs,
                vertex_count: (em.particles.len() * 6) as u32,
                texture: em.texture.clone(),
                pixel_art: false,
                additive: em.additive,
                soft_fallback: em.texture.is_none(),
            });
        }

        if !bb_verts.is_empty() {
            let bytes = bytemuck::cast_slice(&bb_verts);
            if self.bb_vb.is_none() || self.bb_vb_cap < bytes.len() {
                self.bb_vb_cap = bytes.len().next_power_of_two().max(4096);
                self.bb_vb = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("flopr_bb3d_vb"),
                    size: self.bb_vb_cap as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(vb) = &self.bb_vb {
                queue.write_buffer(vb, 0, bytes);
            }
        }

        if !debug_verts.is_empty() {
            let bytes = bytemuck::cast_slice(&debug_verts);
            if self.line_vb.is_none() || self.line_vb_cap < bytes.len() {
                self.line_vb_cap = bytes.len().next_power_of_two().max(4096);
                self.line_vb = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("flopr_debug3d_vb"),
                    size: self.line_vb_cap as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            if let Some(vb) = &self.line_vb {
                queue.write_buffer(vb, 0, bytes);
            }
        }

        let gtao_rebuilt = self.gtao_pass.ensure_targets(device, w, h);
        if gtao_rebuilt || ibl_changed {
            self.scene_bg = create_scene_bg(
                device,
                &self.scene_bgl,
                &self.cam_buffer,
                &self.lights_buffer,
                &self.shadow_u_buffer,
                &self.shadow_pass,
                &self.gtao_pass,
                &self.local_shadow_u_buffer,
                &self.local_shadows,
                &self.ibl_cache,
            );
        }
        let depth_draws = build_coalesced_depth_draws(&opaque_items, &self.meshes, |it| {
            it.visible_cam && !it.alpha_masked
        });
        self.gtao_pass.render(encoder, &self.object_bg, &depth_draws);
        self.volumetric_pass.render(
            device,
            queue,
            encoder,
            w,
            h,
            &env,
            &self.scene_bg,
            self.gtao_pass.depth_view(),
            gtao_rebuilt,
        );

        let (hdr_view, msaa_hdr_view, msaa_depth_view) = self.hdr_post.ensure_msaa_targets(device, w, h);
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_3d_hdr_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: msaa_hdr_view,
                    depth_slice: None,
                    resolve_target: Some(hdr_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: msaa_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            rpass.set_pipeline(&self.sky_pipeline);
            rpass.set_bind_group(0, &self.scene_bg, &[]);
            rpass.draw(0..3, 0..1);

            if !opaque_items.is_empty() {
                rpass.set_bind_group(0, &self.scene_bg, &[]);
                rpass.set_bind_group(1, &self.object_bg, &[]);
                let mut last_ds: Option<bool> = None;
                let mut idx = 0usize;
                while idx < opaque_items.len() {
                    let first = &opaque_items[idx];
                    if !first.visible_cam {
                        idx += 1;
                        continue;
                    }
                    let start_obj = first.obj_idx;
                    let mut end_obj = first.obj_idx + 1;
                    let mut next = idx + 1;
                    if !first.is_skinned {
                        while next < opaque_items.len() {
                            let cand = &opaque_items[next];
                            if cand.visible_cam
                                && !cand.is_skinned
                                && cand.double_sided == first.double_sided
                                && cand.mesh_key == first.mesh_key
                                && cand.mat_key == first.mat_key
                                && cand.obj_idx == end_obj
                            {
                                end_obj += 1;
                                next += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if let Some(sub) = get_submesh_by_key(&self.meshes, &first.mesh_key) {
                        if last_ds != Some(first.double_sided) {
                            rpass.set_pipeline(if first.double_sided {
                                &self.pbr_opaque_ds
                            } else {
                                &self.pbr_opaque
                            });
                            last_ds = Some(first.double_sided);
                        }
                        rpass.set_bind_group(2, self.materials.get_cached(first.mat_key), &[]);
                        rpass.set_vertex_buffer(0, sub.vertex_buffer.slice(..));
                        rpass.set_index_buffer(sub.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, start_obj..end_obj);
                        self.last_opaque_draw_calls += 1;
                        self.last_opaque_instances += end_obj - start_obj;
                    }
                    idx = next;
                }

                let mut outline_active = false;
                let mut oidx = 0usize;
                while oidx < opaque_items.len() {
                    let first = &opaque_items[oidx];
                    if !first.visible_cam || !first.has_outline {
                        oidx += 1;
                        continue;
                    }
                    let start_obj = first.obj_idx;
                    let mut end_obj = first.obj_idx + 1;
                    let mut next = oidx + 1;
                    if !first.is_skinned {
                        while next < opaque_items.len() {
                            let cand = &opaque_items[next];
                            if cand.visible_cam
                                && cand.has_outline
                                && !cand.is_skinned
                                && cand.mesh_key == first.mesh_key
                                && cand.mat_key == first.mat_key
                                && cand.obj_idx == end_obj
                            {
                                end_obj += 1;
                                next += 1;
                            } else {
                                break;
                            }
                        }
                    }
                    if let Some(sub) = get_submesh_by_key(&self.meshes, &first.mesh_key) {
                        if !outline_active {
                            rpass.set_pipeline(&self.outline_pipeline);
                            outline_active = true;
                        }
                        rpass.set_bind_group(2, self.materials.get_cached(first.mat_key), &[]);
                        rpass.set_vertex_buffer(0, sub.vertex_buffer.slice(..));
                        rpass.set_index_buffer(sub.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, start_obj..end_obj);
                    }
                    oidx = next;
                }
            }

            if options.show_grid {
                rpass.set_pipeline(&self.grid_pipeline);
                rpass.set_bind_group(0, &self.scene_bg, &[]);
                rpass.draw(0..3, 0..1);
            }

            if !trans_items.is_empty() {
                rpass.set_bind_group(0, &self.scene_bg, &[]);
                rpass.set_bind_group(1, &self.object_bg, &[]);
                let mut last_ds: Option<bool> = None;
                for item in &trans_items {
                    let Some(sub) = get_submesh_by_key(&self.meshes, &item.mesh_key) else {
                        continue;
                    };
                    if last_ds != Some(item.double_sided) {
                        rpass.set_pipeline(if item.double_sided {
                            &self.pbr_blend_ds
                        } else {
                            &self.pbr_blend
                        });
                        last_ds = Some(item.double_sided);
                    }
                    rpass.set_bind_group(2, self.materials.get_cached(item.mat_key), &[]);
                    rpass.set_vertex_buffer(0, sub.vertex_buffer.slice(..));
                    rpass.set_index_buffer(sub.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..sub.index_count, 0, item.obj_idx..(item.obj_idx + 1));
                }
            }

            if !bb_draws.is_empty()
                && let Some(vb) = &self.bb_vb
            {
                rpass.set_bind_group(0, &self.scene_bg, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                for d in &bb_draws {
                    rpass.set_pipeline(if d.additive {
                        &self.bb_pipeline_add
                    } else {
                        &self.bb_pipeline_alpha
                    });
                    let bg = if d.texture.is_none() && d.soft_fallback {
                        &self.soft_particle_bg
                    } else {
                        textures_2d.get_bind_group_ex(
                            project_root,
                            pack,
                            d.texture.as_deref(),
                            d.pixel_art,
                            false,
                        )
                    };
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.draw(d.vertex_start..(d.vertex_start + d.vertex_count), 0..1);
                }
            }

            if !debug_verts.is_empty()
                && let Some(vb) = &self.line_vb
            {
                rpass.set_pipeline(&self.debug_pipeline);
                rpass.set_bind_group(0, &self.scene_bg, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                rpass.draw(0..debug_verts.len() as u32, 0..1);
            }
        }

        self.hdr_post.render_composite(
            device,
            queue,
            encoder,
            target_view,
            w,
            h,
            &env,
            &world.post_process,
            self.gtao_pass.depth_view(),
            self.volumetric_pass.view(),
            inv_view_proj.to_cols_array_2d(),
            cam_pos.to_array(),
            world.elapsed as f32,
        );
    }
}

fn get_submesh_by_key<'a>(meshes: &'a Mesh3DCache, key: &MeshSourceKey) -> Option<&'a GpuSubmesh> {
    match key {
        MeshSourceKey::Primitive(k) => meshes.get_primitive_by_key(*k),
        MeshSourceKey::Asset(ap, mi, pi) => meshes
            .get_asset(ap)
            .and_then(|a| a.submeshes.get(*mi))
            .and_then(|p| p.get(*pi)),
        MeshSourceKey::Terrain(tk) => meshes.get_terrain(*tk),
    }
}

fn build_coalesced_depth_draws<'a>(
    items: &[DrawItem3D],
    meshes: &'a Mesh3DCache,
    filter: impl Fn(&DrawItem3D) -> bool,
) -> Vec<(ShadowDrawRef<'a>, bool)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < items.len() {
        let first = &items[i];
        if !filter(first) {
            i += 1;
            continue;
        }
        let start_obj = first.obj_idx;
        let mut end_obj = first.obj_idx + 1;
        let mut next = i + 1;
        if !first.is_skinned {
            while next < items.len() {
                let cand = &items[next];
                if filter(cand)
                    && !cand.is_skinned
                    && cand.double_sided == first.double_sided
                    && cand.mesh_key == first.mesh_key
                    && cand.obj_idx == end_obj
                {
                    end_obj += 1;
                    next += 1;
                } else {
                    break;
                }
            }
        }
        if let Some(sub) = get_submesh_by_key(meshes, &first.mesh_key) {
            out.push((
                ShadowDrawRef {
                    vertex_buffer: &sub.vertex_buffer,
                    index_buffer: &sub.index_buffer,
                    index_count: sub.index_count,
                    instance_range: start_obj..end_obj,
                },
                first.double_sided,
            ));
        }
        i = next;
    }
    out
}

fn push_bb_quad(
    verts: &mut Vec<BillboardVertex3D>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    color: [f32; 4],
) {
    let p0 = (center - right - up).to_array();
    let p1 = (center + right - up).to_array();
    let p2 = (center + right + up).to_array();
    let p3 = (center - right + up).to_array();
    verts.push(BillboardVertex3D { position: p0, color, uv: [0.0, 1.0] });
    verts.push(BillboardVertex3D { position: p1, color, uv: [1.0, 1.0] });
    verts.push(BillboardVertex3D { position: p2, color, uv: [1.0, 0.0] });
    verts.push(BillboardVertex3D { position: p0, color, uv: [0.0, 1.0] });
    verts.push(BillboardVertex3D { position: p2, color, uv: [1.0, 0.0] });
    verts.push(BillboardVertex3D { position: p3, color, uv: [0.0, 0.0] });
}

pub(crate) fn compute_camera_3d(
    world: &EngineWorld,
    aspect: f32,
    override_cam: Option<EditorCameraOverride>,
) -> (Vec3, Mat4, Mat4, f32, f32) {
    if let Some(ov) = override_cam {
        match ov {
            EditorCameraOverride::Orbit3D {
                target,
                yaw,
                pitch,
                distance,
            } => {
                let tgt = Vec3::from_array(target);
                let d = distance.max(0.5);
                let eye = tgt
                    + Vec3::new(
                        d * pitch.cos() * yaw.sin(),
                        d * pitch.sin(),
                        d * pitch.cos() * yaw.cos(),
                    );
                let fov = 55.0_f32.to_radians();
                let view = look_at_mat4(eye, tgt, Vec3::Y);
                let proj = perspective(fov, aspect, 0.1, 500.0);
                return (eye, view, proj, fov, 0.1);
            }
            EditorCameraOverride::Fly3D {
                position,
                yaw,
                pitch,
            } => {
                let eye = Vec3::from_array(position);
                let fwd = Vec3::new(
                    -pitch.cos() * yaw.sin(),
                    -pitch.sin(),
                    -pitch.cos() * yaw.cos(),
                )
                .normalize_or_zero();
                let fov = 60.0_f32.to_radians();
                let view = look_at_mat4(eye, eye + fwd, Vec3::Y);
                let proj = perspective(fov, aspect, 0.1, 500.0);
                return (eye, view, proj, fov, 0.1);
            }
            EditorCameraOverride::Ortho2D { .. } => {}
        }
    }

    if let Some((tr, cam)) = world.active_camera()
        && let CameraMode::Perspective3D { fov_deg, target } = cam.mode
    {
        let eye = Vec3::from_array(tr.position);
        let tgt = if cam.use_transform_rotation {
            eye + Vec3::from_array(transform_forward(&tr))
        } else {
            Vec3::from_array(target)
        };
        let up = if cam.use_transform_rotation {
            Vec3::from_array(transform_up(&tr))
        } else {
            Vec3::Y
        };
        let near = cam.near.max(0.02);
        let far = cam.far.max(near + 1.0);
        let fov = fov_deg.clamp(15.0, 140.0).to_radians();
        let view = look_at_mat4(eye, tgt, up);
        let proj = perspective(fov, aspect, near, far);
        return (eye, view, proj, fov, near);
    }

    let eye = Vec3::new(6.0, 5.0, 8.0);
    let fov = 55.0_f32.to_radians();
    let view = look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
    let proj = perspective(fov, aspect, 0.1, 500.0);
    (eye, view, proj, fov, 0.1)
}
