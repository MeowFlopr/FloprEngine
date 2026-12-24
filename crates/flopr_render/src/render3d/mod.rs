pub(crate) mod culling;
pub(crate) mod custom_shader3d;
pub(crate) mod debug_lines;
pub(crate) mod decals;
pub(crate) mod dof;
mod gtao;
pub(crate) mod hdr_post;
pub(crate) mod ibl;
mod lights;
pub(crate) mod local_shadows;
pub(crate) mod material_gpu;
pub(crate) mod mesh_cache;
pub(crate) mod outline;
pub(crate) mod post_aa;
pub(crate) mod probes;
pub(crate) mod procedural_materials;
pub(crate) mod rtt;
pub(crate) mod shadow_pass;
pub(crate) mod ssr;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gtao;
#[cfg(test)]
mod tests_material_merge;
#[cfg(test)]
mod tests_phase4a;
#[cfg(test)]
mod tests_stage2_materials;
pub(crate) mod types;
pub(crate) mod volumetric;

use crate::texture::TextureCache;
use crate::types::{EditorCameraOverride, RenderOptions, srgb_rgba_to_linear};
use culling::Frustum3D;
use custom_shader3d::Shader3DCache;
use debug_lines::{push_camera_frustum_gizmo, push_colliders_3d, push_wire_aabb};
use decals::DecalPass;
use gtao::{GtaoPass, create_scene_bg};
use ibl::HdriIblCache;
use local_shadows::LocalShadowPass;
use probes::{ProbeDrawRef, ReflectionProbeSystem};
use ssr::{SsrDrawRef, SsrPass};
use flopr_core::{
    AlphaMode3D, Animator3D, Billboard3D, BillboardFacing3D, Camera, CameraMode, EngineWorld,
    EntityMeta, Material3D, MaterialPattern3D, Mesh3D, MeshKind,
    ParticleEmitter3D, Terrain3D, Transform, evaluate_node_matrices_named,
    evaluate_skinning_matrices_with_nodes, transform_forward, transform_right, transform_up,
};
use rtt::RttCache3D;
use glam::{
    EulerRot, Mat4, Quat, Vec3,
    camera::rh::proj::directx::{orthographic, perspective},
};
use hdr_post::HdrPostPass;
use material_gpu::{MaterialGpuCache, resolve_asset_submesh_material_indexed};
use mesh_cache::{GpuSubmesh, Mesh3DCache, kind_key};
use outline::{MSAA_SAMPLE_COUNT, make_outline_pipeline};
use shadow_pass::{MaskedShadowDrawRef, ShadowDrawRef, ShadowPass};
use std::num::NonZeroU64;
use types::{
    BillboardVertex3D, Camera3DUniform, LightBufferGpu, LineVertex3D,
    LocalShadowUniformGpu, Object3DGpu, ShadowUniformGpu, Vertex3DGpu,
};
use volumetric::VolumetricPass;
use wgpu::util::DeviceExt;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum MeshSourceKey {
    Primitive(u8),
    Asset(String, usize, usize),
    Terrain(u64),
    BillboardQuad,
}

struct PendingDraw3D {
    mesh_key: MeshSourceKey,
    mat_key: u64,
    shader_key: Option<String>,
    double_sided: bool,
    alpha_masked: bool,
    has_outline: bool,
    cast_shadows: bool,
    visible_cam: bool,
    is_skinned: bool,
    world_center: Vec3,
    world_radius: f32,
    dist_sq: f32,
    gpu_obj: Object3DGpu,
}

struct DrawItem3D {
    mesh_key: MeshSourceKey,
    obj_idx: u32,
    mat_key: u64,
    shader_key: Option<String>,
    double_sided: bool,
    alpha_masked: bool,
    has_outline: bool,
    cast_shadows: bool,
    visible_cam: bool,
    is_skinned: bool,
    world_center: Vec3,
    world_radius: f32,
}

struct BillboardDraw {
    vertex_start: u32,
    vertex_count: u32,
    texture: Option<String>,
    pixel_art: bool,
    additive: bool,
    soft_fallback: bool,
}

#[derive(Default)]
struct Render3DFrameScratch {
    asset_paths: Vec<String>,
    gpu_bones: Vec<[[f32; 4]; 4]>,
    opaque_pending: Vec<PendingDraw3D>,
    trans_pending: Vec<PendingDraw3D>,
    gpu_objects: Vec<Object3DGpu>,
    opaque_items: Vec<DrawItem3D>,
    trans_items: Vec<DrawItem3D>,
    debug_verts: Vec<LineVertex3D>,
    bb_verts: Vec<BillboardVertex3D>,
    bb_draws: Vec<BillboardDraw>,
}

impl Render3DFrameScratch {
    fn clear(&mut self) {
        self.asset_paths.clear();
        self.gpu_bones.clear();
        self.gpu_bones.push(Mat4::IDENTITY.to_cols_array_2d());
        self.opaque_pending.clear();
        self.trans_pending.clear();
        self.gpu_objects.clear();
        self.opaque_items.clear();
        self.trans_items.clear();
        self.debug_verts.clear();
        self.bb_verts.clear();
        self.bb_draws.clear();
    }
}

pub(crate) struct Renderer3D {
    cam_buffer: wgpu::Buffer,
    lights_buffer: wgpu::Buffer,
    shadow_u_buffer: wgpu::Buffer,
    local_shadow_u_buffer: wgpu::Buffer,
    scene_bgl: wgpu::BindGroupLayout,
    scene_bg: wgpu::BindGroup,
    rtt_scene_bg: wgpu::BindGroup,
    object_bgl: wgpu::BindGroupLayout,
    object_buffer: wgpu::Buffer,
    object_cap: usize,
    bone_buffer: wgpu::Buffer,
    bone_cap: usize,
    object_bg: wgpu::BindGroup,
    pbr_layout: wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    pbr_opaque: wgpu::RenderPipeline,
    pbr_opaque_ds: wgpu::RenderPipeline,
    pbr_masked: wgpu::RenderPipeline,
    pbr_masked_ds: wgpu::RenderPipeline,
    pbr_blend: wgpu::RenderPipeline,
    pbr_blend_ds: wgpu::RenderPipeline,
    custom_shaders: Shader3DCache,
    rtt_cache: RttCache3D,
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
    probe_system: ReflectionProbeSystem,
    probe_face_bgs: [wgpu::BindGroup; 6],
    decal_pass: DecalPass,
    ssr_pass: SsrPass,
    hdr_post: HdrPostPass,
    last_scene_generation: u64,
    last_opaque_draw_calls: u32,
    last_opaque_instances: u32,
    frame_scratch: Render3DFrameScratch,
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

pub(super) fn make_pbr_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    cull: Option<wgpu::Face>,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    label: &str,
) -> wgpu::RenderPipeline {
    make_pbr_pipeline_a2c(device, shader, layout, cull, blend, depth_write, false, label)
}

#[allow(clippy::too_many_arguments)]
fn make_pbr_pipeline_a2c(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    cull: Option<wgpu::Face>,
    blend: Option<wgpu::BlendState>,
    depth_write: bool,
    alpha_to_coverage: bool,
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
            alpha_to_coverage_enabled: alpha_to_coverage && MSAA_SAMPLE_COUNT > 1,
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

        let shadow_pass = ShadowPass::new(device, &object_bgl, &materials.bind_group_layout);
        let local_shadows = LocalShadowPass::new(device, &object_bgl, &materials.bind_group_layout);
        let ibl_cache = HdriIblCache::new(device, queue);
        let gtao_pass = GtaoPass::new(
            device,
            queue,
            &cam_buffer,
            &object_bgl,
            &materials.bind_group_layout,
        );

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
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<types::ProbeUniformGpu>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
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
        let pbr_masked = make_pbr_pipeline_a2c(
            device,
            &pbr_shader,
            &pbr_layout,
            Some(wgpu::Face::Back),
            None,
            true,
            true,
            "flopr_pbr_masked",
        );
        let pbr_masked_ds = make_pbr_pipeline_a2c(
            device,
            &pbr_shader,
            &pbr_layout,
            None,
            None,
            true,
            true,
            "flopr_pbr_masked_ds",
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
        let probe_system = ReflectionProbeSystem::new(
            device,
            &pbr_shader,
            &pbr_layout,
            &sky_shader,
            &cam_only_layout,
        );
        let scene_bg = create_scene_bg(
            device,
            &scene_bgl,
            &cam_buffer,
            &lights_buffer,
            &shadow_u_buffer,
            &shadow_pass,
            &gtao_pass,
            false,
            &local_shadow_u_buffer,
            &local_shadows,
            &ibl_cache,
            &probe_system.probe_u_buffer,
            &probe_system.probe_env_view,
            gtao_pass.depth_view(),
        );
        let probe_face_bgs = std::array::from_fn(|face| {
            create_scene_bg(
                device,
                &scene_bgl,
                probe_system.face_cam_buffer(face),
                &lights_buffer,
                &shadow_u_buffer,
                &shadow_pass,
                &gtao_pass,
                false,
                &local_shadow_u_buffer,
                &local_shadows,
                &ibl_cache,
                probe_system.empty_probe_u_buffer(),
                &probe_system.probe_env_view,
                gtao_pass.fallback_depth_view(),
            )
        });
        let decal_pass = DecalPass::new(device, queue);
        let ssr_pass = SsrPass::new(device, &cam_buffer, &object_bgl, &materials.bind_group_layout);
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
            rtt_scene_bg: scene_bg.clone(),
            scene_bg,
            object_bgl,
            object_buffer,
            object_cap,
            bone_buffer,
            bone_cap,
            object_bg,
            pbr_layout,
            target_format,
            pbr_opaque,
            pbr_opaque_ds,
            pbr_masked,
            pbr_masked_ds,
            pbr_blend,
            pbr_blend_ds,
            custom_shaders: Shader3DCache::default(),
            rtt_cache: RttCache3D::default(),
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
            probe_system,
            probe_face_bgs,
            decal_pass,
            ssr_pass,
            hdr_post,
            last_scene_generation: 0,
            last_opaque_draw_calls: 0,
            last_opaque_instances: 0,
            frame_scratch: Render3DFrameScratch::default(),
        }
    }

    pub fn last_3d_batch_stats(&self) -> (u32, u32) {
        (self.last_opaque_draw_calls, self.last_opaque_instances)
    }

    pub fn clear_caches(&mut self) {
        self.meshes.clear();
        self.materials.clear();
        self.custom_shaders.clear();
        self.rtt_cache.clear();
        self.probe_system.clear();
        self.decal_pass.clear();
    }

    pub(crate) fn warmup_world(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        textures_2d: &mut TextureCache,
    ) {
        self.ibl_cache
            .sync(device, queue, world, world.env3d.hdri_path.as_deref());
        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();

        let mut asset_paths = Vec::new();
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
        for p in &asset_paths {
            if self.meshes.ensure_asset_loaded(device, world, p) {
                self.materials.invalidate(p);
            }
        }

        for (meta, mesh, mat_opt) in world
            .ecs
            .query::<(&EntityMeta, &Mesh3D, Option<&Material3D>)>()
            .iter()
        {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if mesh.kind == MeshKind::Asset
                && let Some(ap) = mesh.asset_path.as_deref()
                && let Some(asset) = self.meshes.get_asset(ap)
            {
                for prims in &asset.submeshes {
                    for prim in prims {
                        let (resolved_mat, emb_idx) = resolve_asset_submesh_material_indexed(
                            mat_opt,
                            &asset.materials,
                            prim.material_index,
                            mesh.unlit,
                        );
                        let _ = self.materials.get_or_build_key(
                            device,
                            queue,
                            &resolved_mat,
                            project_root,
                            pack,
                            Some(ap),
                            &asset.textures,
                            emb_idx,
                        );
                        if let Some(sk) = resolved_mat
                            .shader
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            let transparent = matches!(resolved_mat.alpha_mode, AlphaMode3D::Blend)
                                || (!matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. })
                                    && resolved_mat.base_color[3] < 0.999);
                            self.custom_shaders.ensure_loaded(
                                device,
                                &self.pbr_layout,
                                world,
                                sk,
                                resolved_mat.double_sided,
                                transparent,
                            );
                        }
                    }
                }
            } else if let Some(mat) = mat_opt {
                let _ = self.materials.get_or_build_key(
                    device,
                    queue,
                    mat,
                    project_root,
                    pack,
                    None,
                    &[],
                    [None; 5],
                );
                if let Some(sk) = mat
                    .shader
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let transparent = matches!(mat.alpha_mode, AlphaMode3D::Blend)
                        || (!matches!(mat.alpha_mode, AlphaMode3D::Mask { .. })
                            && mat.base_color[3] < 0.999);
                    self.custom_shaders.ensure_loaded(
                        device,
                        &self.pbr_layout,
                        world,
                        sk,
                        mat.double_sided,
                        transparent,
                    );
                }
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
            let _ = self.meshes.get_or_build_terrain(device, ter);
            if let Some(mat) = mat_opt {
                let _ = self.materials.get_or_build_key(
                    device,
                    queue,
                    mat,
                    project_root,
                    pack,
                    None,
                    &[],
                    [None; 5],
                );
            }
        }

        for (meta, bb, mat_opt) in world
            .ecs
            .query::<(&EntityMeta, &Billboard3D, Option<&Material3D>)>()
            .iter()
        {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let _ = self.meshes.get_or_build_billboard_quad(device);
            if let Some(t) = &bb.texture {
                textures_2d.ensure_loaded_ex(
                    device,
                    queue,
                    project_root,
                    pack,
                    Some(t.as_str()),
                    bb.pixel_art,
                    false,
                );
            }
            if let Some(mat) = mat_opt {
                let _ = self.materials.get_or_build_key(
                    device,
                    queue,
                    mat,
                    project_root,
                    pack,
                    None,
                    &[],
                    [None; 5],
                );
            }
        }

        for (meta, em) in world.ecs.query::<(&EntityMeta, &ParticleEmitter3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if let Some(t) = &em.texture {
                textures_2d.ensure_loaded_ex(
                    device,
                    queue,
                    project_root,
                    pack,
                    Some(t.as_str()),
                    false,
                    false,
                );
            }
        }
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
    pub fn render_render_targets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        textures_2d: &mut TextureCache,
    ) {
        let rt_cams = world.active_render_target_cameras();
        if rt_cams.is_empty() {
            return;
        }
        let target_format = self.target_format;
        let rtt_opts = RenderOptions::default();
        let views = rt_cams.into_iter().filter_map(|(_, tr, cam, key)| {
            let [rw, rh] = cam.render_target_size.map(|size| size.clamp(32, 1024));
            let cam3d = compute_camera_from_entity(&tr, &cam, rw as f32 / rh as f32)?;
            Some((key, rw, rh, cam3d))
        });
        for (idx, (rt_key, rw, rh, cam3d)) in views.take(4).enumerate() {
            let (msaa_hdr_view, hdr_view, msaa_depth_view, output_view, output_tex, rebuilt) = {
                let (tgt, rebuilt) =
                    self.rtt_cache
                        .ensure_target(device, &rt_key, rw, rh, target_format);
                (
                    tgt.msaa_hdr_view.clone(),
                    tgt.hdr_view.clone(),
                    tgt.msaa_depth_view.clone(),
                    tgt.output_view.clone(),
                    tgt.output_texture.clone(),
                    rebuilt,
                )
            };
            let mut rtt_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some(&format!("flopr_rtt3d_enc_{idx}")),
            });
            self.render_scene_hdr(
                device,
                queue,
                &mut rtt_enc,
                &hdr_view,
                &msaa_hdr_view,
                &msaa_depth_view,
                rw,
                rh,
                cam3d,
                world,
                &rtt_opts,
                textures_2d,
                false,
            );
            self.hdr_post.render_simple_tonemap(
                device,
                queue,
                &mut rtt_enc,
                &hdr_view,
                &output_view,
                rw,
                rh,
                &world.env3d,
                world.elapsed as f32,
            );
            queue.submit(Some(rtt_enc.finish()));
            let mat_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.materials.register_virtual_texture(&rt_key, mat_view, rebuilt);
            textures_2d.register_virtual_texture(device, &rt_key, &output_view, rebuilt);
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
        let w = width.max(1);
        let h = height.max(1);
        let aspect = w as f32 / h as f32;
        let cam3d = compute_camera_3d(world, aspect, options.camera_override);
        let (hdr_v, msaa_hdr_v, msaa_depth_v) = {
            let (hv, mhv, mdv) = self.hdr_post.ensure_msaa_targets(device, w, h);
            (hv.clone(), mhv.clone(), mdv.clone())
        };
        let (inv_view_proj, cam_pos, env) = self.render_scene_hdr(
            device,
            queue,
            encoder,
            &hdr_v,
            &msaa_hdr_v,
            &msaa_depth_v,
            w,
            h,
            cam3d,
            world,
            options,
            textures_2d,
            true,
        );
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

    #[allow(clippy::too_many_arguments)]
    fn render_scene_hdr(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        hdr_view: &wgpu::TextureView,
        msaa_hdr_view: &wgpu::TextureView,
        msaa_depth_view: &wgpu::TextureView,
        w: u32,
        h: u32,
        cam3d: ResolvedCamera3D,
        world: &EngineWorld,
        options: &RenderOptions,
        textures_2d: &mut TextureCache,
        include_shadows_and_gtao: bool,
    ) -> (Mat4, Vec3, flopr_core::Environment3D) {
        if include_shadows_and_gtao {
            self.last_opaque_draw_calls = 0;
            self.last_opaque_instances = 0;
        }
        let aspect = w as f32 / h as f32;
        let cam_pos = cam3d.eye;
        let cam_view = cam3d.view;
        let cam_proj = cam3d.proj;
        let fov_rad = cam3d.fov_rad;
        let near = cam3d.near;
        let view_proj = cam_proj * cam_view;
        let inv_view_proj = view_proj.inverse();
        let frustum = Frustum3D::from_view_proj(view_proj);

        let mut env = world.env3d.clone();
        let ibl_changed = self
            .ibl_cache
            .sync(device, queue, world, env.hdri_path.as_deref());
        let mut scratch = std::mem::take(&mut self.frame_scratch);
        scratch.clear();
        let lights::FrameLights {
            sun_dir,
            sun_color,
            sun_intensity,
            shadows_enabled,
            light_buf,
            local_shadow_jobs,
        } = lights::gather_lights(
            world,
            &frustum,
            cam_pos,
            include_shadows_and_gtao,
            options.show_camera_bounds,
            &mut scratch.debug_verts,
        );
        let needs_casters = shadows_enabled || !local_shadow_jobs.is_empty();
        let local_shadow_u = LocalShadowPass::make_uniform(&local_shadow_jobs);

        if options.show_camera_bounds {
            for (meta, cam) in world.ecs.query::<(&EntityMeta, &flopr_core::Camera)>().iter() {
                if !world.is_entity_active_in_hierarchy(meta.id) {
                    continue;
                }
                if let CameraMode::Perspective3D { target, .. } | CameraMode::Ortho3D { target, .. } =
                    cam.mode
                {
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
                    push_camera_frustum_gizmo(&mut scratch.debug_verts, p, fwd, right, up, [0.45, 0.85, 1.0, 0.9]);
                }
            }
        }
        if options.show_colliders {
            push_colliders_3d(&mut scratch.debug_verts, world);
        }

        let to_sun = -sun_dir;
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
            fog_end_exposure: [
                env.fog_end,
                env.exposure,
                if env.contact_shadows { 1.0 } else { 0.0 },
                world.elapsed as f32,
            ],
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
            cam3d.ortho_height,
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

        for (meta, mesh) in world.ecs.query::<(&EntityMeta, &Mesh3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if mesh.kind == MeshKind::Asset
                && let Some(p) = &mesh.asset_path
            {
                scratch.asset_paths.push(p.clone());
            } else {
                let _ = self.meshes.get_or_build_primitive(device, mesh.kind);
            }
        }
        for p in &scratch.asset_paths {
            if self.meshes.ensure_asset_loaded(device, world, p) {
                self.materials.invalidate(p);
            }
        }

        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();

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
                        bone_offset = scratch.gpu_bones.len() as u32;
                        bone_count = mats.len() as u32;
                        for m in mats {
                            scratch.gpu_bones.push(m.to_cols_array_2d());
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
                        uv_metric_scale: [1.0, 1.0, 1.0, 0.0],
                    };
                    if let Some(prims) = asset.submeshes.get(nd.mesh_index) {
                        for (pi, prim) in prims.iter().enumerate() {
                            if options.is_selected(meta.id) {
                                push_wire_aabb(
                                    &mut scratch.debug_verts,
                                    part_model,
                                    prim.aabb_min,
                                    prim.aabb_max,
                                    [1.0, 0.85, 0.25, 1.0],
                                );
                            }
                            let visible_cam = frustum.intersects_aabb(part_model, prim.aabb_min, prim.aabb_max);
                            if !visible_cam && !(needs_casters && mesh.cast_shadows) {
                                continue;
                            }
                            let (resolved_mat, emb_idx) = resolve_asset_submesh_material_indexed(
                                mat_opt,
                                &asset.materials,
                                prim.material_index,
                                mesh.unlit,
                            );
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
                            let (wc, wr) =
                                world_bounds_from_aabb(part_model, prim.aabb_min, prim.aabb_max);
                            let pending = PendingDraw3D {
                                mesh_key: MeshSourceKey::Asset(ap.to_string(), nd.mesh_index, pi),
                                mat_key,
                                shader_key: resolved_mat
                                    .shader
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string),
                                double_sided: resolved_mat.double_sided,
                                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                                has_outline: resolved_mat.outline_width > 0.0001,
                                cast_shadows: mesh.cast_shadows,
                                visible_cam,
                                is_skinned: bone_count > 0,
                                world_center: wc,
                                world_radius: wr,
                                dist_sq,
                                gpu_obj,
                            };
                            if transparent {
                                scratch.trans_pending.push(pending);
                            } else {
                                scratch.opaque_pending.push(pending);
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
                uv_metric_scale: primitive_uv_metric_scale(mesh.kind),
            };

            let sub = self.meshes.get_or_build_primitive(device, mesh.kind);
            if options.is_selected(meta.id) {
                push_wire_aabb(&mut scratch.debug_verts, model, sub.aabb_min, sub.aabb_max, [1.0, 0.85, 0.25, 1.0]);
            }
            let visible_cam = frustum.intersects_aabb(model, sub.aabb_min, sub.aabb_max);
            if !visible_cam && !(needs_casters && mesh.cast_shadows) {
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
            let (wc, wr) = world_bounds_from_aabb(model, sub.aabb_min, sub.aabb_max);
            let pending = PendingDraw3D {
                mesh_key: MeshSourceKey::Primitive(kind_key(mesh.kind)),
                mat_key,
                shader_key: resolved_mat
                    .shader
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                double_sided: resolved_mat.double_sided,
                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                has_outline: resolved_mat.outline_width > 0.0001,
                cast_shadows: mesh.cast_shadows,
                visible_cam,
                is_skinned: false,
                world_center: wc,
                world_radius: wr,
                dist_sq,
                gpu_obj,
            };
            if transparent {
                scratch.trans_pending.push(pending);
            } else {
                scratch.opaque_pending.push(pending);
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
                push_wire_aabb(&mut scratch.debug_verts, model, sub.aabb_min, sub.aabb_max, [0.4, 0.95, 0.55, 1.0]);
            }
            let visible_cam = frustum.intersects_aabb(model, sub.aabb_min, sub.aabb_max);
            if !visible_cam && !(needs_casters && ter.cast_shadows) {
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
            let (wc, wr) = world_bounds_from_aabb(model, sub.aabb_min, sub.aabb_max);
            let pending = PendingDraw3D {
                mesh_key: MeshSourceKey::Terrain(t_key),
                mat_key,
                shader_key: resolved_mat
                    .shader
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                double_sided: resolved_mat.double_sided,
                alpha_masked: matches!(resolved_mat.alpha_mode, AlphaMode3D::Mask { .. }),
                has_outline: resolved_mat.outline_width > 0.0001,
                cast_shadows: ter.cast_shadows,
                visible_cam,
                is_skinned: false,
                world_center: wc,
                world_radius: wr,
                dist_sq,
                gpu_obj: Object3DGpu {
                    model: model.to_cols_array_2d(),
                    normal_mat: normal_mat.to_cols_array_2d(),
                    tint_linear: [1.0, 1.0, 1.0, 1.0],
                    flags: [0, 0, if ter.receive_shadows { 1 } else { 0 }, 0],
                    uv_metric_scale: [
                        ter.width.abs().max(0.01) / ter.uv_tile.abs().max(0.01),
                        ter.depth.abs().max(0.01) / ter.uv_tile.abs().max(0.01),
                        1.0,
                        0.0,
                    ],
                },
            };
            if transparent {
                scratch.trans_pending.push(pending);
            } else {
                scratch.opaque_pending.push(pending);
            }
        }

        let cam_right =
            Vec3::new(cam_view.x_axis.x, cam_view.y_axis.x, cam_view.z_axis.x).normalize_or_zero();
        let cam_up =
            Vec3::new(cam_view.x_axis.y, cam_view.y_axis.y, cam_view.z_axis.y).normalize_or_zero();
        let cam_fwd_toward =
            Vec3::new(cam_view.x_axis.z, cam_view.y_axis.z, cam_view.z_axis.z).normalize_or_zero();

        for (meta, bb, mat_opt) in world
            .ecs
            .query::<(&EntityMeta, &Billboard3D, Option<&Material3D>)>()
            .iter()
        {
            if (bb.unlit && !bb.cast_shadows)
                || options.exclude_mesh_id == Some(meta.id)
                || !world.is_entity_active_in_hierarchy(meta.id)
            {
                continue;
            }
            self.meshes.get_or_build_billboard_quad(device);
            let wt = world.world_transform(meta.id);
            let (right_u, up_u, fwd_u) = compute_billboard_basis(
                bb.resolved_facing(),
                &wt,
                cam_pos,
                cam_right,
                cam_up,
                cam_fwd_toward,
            );
            let w_bb = (bb.size[0] * wt.scale[0]).abs().max(1e-4);
            let h_bb = (bb.size[1] * wt.scale[1]).abs().max(1e-4);
            let center = Vec3::from_array(wt.position)
                + right_u * ((0.5 - bb.pivot[0]) * w_bb)
                + up_u * ((0.5 - bb.pivot[1]) * h_bb);
            let model = Mat4::from_cols(
                (right_u * w_bb).extend(0.0),
                (up_u * h_bb).extend(0.0),
                fwd_u.extend(0.0),
                center.extend(1.0),
            );
            let normal_mat = model.inverse().transpose();
            let dist_sq = (center - cam_pos).length_squared();
            let (uv_scale, uv_offset) = billboard_uv_scale_offset(bb);

            let mut eff_mat = if let Some(m) = mat_opt {
                let mut cloned = m.clone();
                cloned.base_color = [
                    m.base_color[0] * bb.color[0],
                    m.base_color[1] * bb.color[1],
                    m.base_color[2] * bb.color[2],
                    m.base_color[3] * bb.color[3],
                ];
                cloned
            } else {
                Material3D {
                    base_color: bb.color,
                    metallic: 0.0,
                    roughness: 0.9,
                    alpha_mode: if bb.alpha_cutoff > 0.0 {
                        AlphaMode3D::Mask {
                            cutoff: bb.alpha_cutoff.clamp(0.01, 0.99),
                        }
                    } else {
                        AlphaMode3D::Blend
                    },
                    ..Default::default()
                }
            };
            if let Some(tex) = &bb.texture {
                eff_mat.albedo_texture = Some(tex.clone());
            }
            eff_mat.uv_scale = uv_scale;
            eff_mat.uv_offset = uv_offset;
            eff_mat.pixel_art = bb.pixel_art;
            eff_mat.double_sided = true;
            if mat_opt.is_none() {
                eff_mat.unlit = bb.unlit;
            }

            let mat_key = self.materials.get_or_build_key(
                device,
                queue,
                &eff_mat,
                project_root,
                pack,
                None,
                &[],
                [None; 5],
            );
            let alpha_masked = matches!(eff_mat.alpha_mode, AlphaMode3D::Mask { .. });
            let transparent = matches!(eff_mat.alpha_mode, AlphaMode3D::Blend)
                || (!alpha_masked && eff_mat.base_color[3] < 0.999);
            let visible_cam =
                frustum.intersects_aabb(model, [-0.5, -0.5, -0.01], [0.5, 0.5, 0.01]);
            if !visible_cam && !(needs_casters && bb.cast_shadows) {
                continue;
            }
            if options.is_selected(meta.id) {
                push_wire_aabb(
                    &mut scratch.debug_verts,
                    model,
                    [-0.5, -0.5, -0.01],
                    [0.5, 0.5, 0.01],
                    [1.0, 0.85, 0.25, 1.0],
                );
            }
            let (wc, wr) = world_bounds_from_aabb(model, [-0.5, -0.5, -0.01], [0.5, 0.5, 0.01]);
            let pending = PendingDraw3D {
                mesh_key: MeshSourceKey::BillboardQuad,
                mat_key,
                shader_key: eff_mat
                    .shader
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                double_sided: true,
                alpha_masked,
                has_outline: eff_mat.outline_width > 0.0001,
                cast_shadows: bb.cast_shadows,
                visible_cam,
                is_skinned: false,
                world_center: wc,
                world_radius: wr,
                dist_sq,
                gpu_obj: Object3DGpu {
                    model: model.to_cols_array_2d(),
                    normal_mat: normal_mat.to_cols_array_2d(),
                    tint_linear: [1.0, 1.0, 1.0, 1.0],
                    flags: [0, 0, if bb.receive_shadows { 1 } else { 0 }, 0],
                    uv_metric_scale: [1.0, 1.0, 1.0, 0.0],
                },
            };
            if transparent {
                scratch.trans_pending.push(pending);
            } else {
                scratch.opaque_pending.push(pending);
            }
        }

        scratch.opaque_pending.sort_by(|a, b| {
            a.shader_key
                .cmp(&b.shader_key)
                .then_with(|| a.double_sided.cmp(&b.double_sided))
                .then_with(|| a.is_skinned.cmp(&b.is_skinned))
                .then_with(|| a.mesh_key.cmp(&b.mesh_key))
                .then_with(|| a.mat_key.cmp(&b.mat_key))
                .then_with(|| (!a.visible_cam).cmp(&!b.visible_cam))
        });
        scratch.trans_pending.sort_by(|a, b| {
            b.dist_sq
                .partial_cmp(&a.dist_sq)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let pack_item = |p: PendingDraw3D, objs: &mut Vec<Object3DGpu>| -> DrawItem3D {
            let obj_idx = objs.len() as u32;
            objs.push(p.gpu_obj);
            DrawItem3D {
                mesh_key: p.mesh_key,
                obj_idx,
                mat_key: p.mat_key,
                shader_key: p.shader_key,
                double_sided: p.double_sided,
                alpha_masked: p.alpha_masked,
                has_outline: p.has_outline,
                cast_shadows: p.cast_shadows,
                visible_cam: p.visible_cam,
                is_skinned: p.is_skinned,
                world_center: p.world_center,
                world_radius: p.world_radius,
            }
        };
        for p in scratch.opaque_pending.drain(..) {
            scratch.opaque_items.push(pack_item(p, &mut scratch.gpu_objects));
        }
        for p in scratch.trans_pending.drain(..) {
            scratch.trans_items.push(pack_item(p, &mut scratch.gpu_objects));
        }

        for item in &scratch.opaque_items {
            if item.visible_cam
                && let Some(ref sk) = item.shader_key
            {
                self.custom_shaders.ensure_loaded(
                    device,
                    &self.pbr_layout,
                    world,
                    sk,
                    item.double_sided,
                    false,
                );
            }
        }
        for item in &scratch.trans_items {
            if item.visible_cam
                && let Some(ref sk) = item.shader_key
            {
                self.custom_shaders.ensure_loaded(
                    device,
                    &self.pbr_layout,
                    world,
                    sk,
                    item.double_sided,
                    true,
                );
            }
        }

        if !scratch.gpu_objects.is_empty() {
            self.ensure_object_and_bone_capacity(
                device,
                scratch.gpu_objects.len(),
                scratch.gpu_bones.len(),
            );
            queue.write_buffer(&self.object_buffer, 0, bytemuck::cast_slice(&scratch.gpu_objects));
            queue.write_buffer(&self.bone_buffer, 0, bytemuck::cast_slice(&scratch.gpu_bones));
        }

        // Empty passes clear stale occlusion for transparent receivers and volumetric fog.
        if needs_casters {
            if shadows_enabled {
                let shadow_draws =
                    build_coalesced_depth_draws(&scratch.opaque_items, &self.meshes, |it| {
                        it.cast_shadows && !it.alpha_masked
                    });
                let masked_shadow_draws = build_coalesced_masked_shadow_draws(
                    &scratch.opaque_items,
                    &self.meshes,
                    &self.materials,
                    |it| it.cast_shadows && it.alpha_masked,
                );
                self.shadow_pass.render(
                    queue,
                    encoder,
                    &self.object_bg,
                    &shadow_u,
                    &shadow_draws,
                    &masked_shadow_draws,
                );
            }
            for (layer_idx, job) in local_shadow_jobs
                .iter()
                .take(types::MAX_LOCAL_SHADOW_LAYERS)
                .enumerate()
            {
                let jf = Frustum3D::from_view_proj(job.vp);
                let l_draws =
                    build_coalesced_depth_draws(&scratch.opaque_items, &self.meshes, |it| {
                        it.cast_shadows
                            && !it.alpha_masked
                            && jf.intersects_sphere(it.world_center, it.world_radius)
                    });
                let l_masked = build_coalesced_masked_shadow_draws(
                    &scratch.opaque_items,
                    &self.meshes,
                    &self.materials,
                    |it| {
                        it.cast_shadows
                            && it.alpha_masked
                            && jf.intersects_sphere(it.world_center, it.world_radius)
                    },
                );
                self.local_shadows.render_layer(
                    queue,
                    encoder,
                    &self.object_bg,
                    layer_idx,
                    job,
                    &l_draws,
                    &l_masked,
                );
            }
        }

        for (meta, bb) in world.ecs.query::<(&EntityMeta, &Billboard3D)>().iter() {
            if !bb.unlit || bb.cast_shadows || !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = world.world_transform(meta.id);
            let (right_u, up_u, _) = compute_billboard_basis(
                bb.resolved_facing(),
                &wt,
                cam_pos,
                cam_right,
                cam_up,
                cam_fwd_toward,
            );
            let w_bb = (bb.size[0] * wt.scale[0]).abs().max(1e-4);
            let h_bb = (bb.size[1] * wt.scale[1]).abs().max(1e-4);
            let center = Vec3::from_array(wt.position)
                + right_u * ((0.5 - bb.pivot[0]) * w_bb)
                + up_u * ((0.5 - bb.pivot[1]) * h_bb);
            let right = right_u * (w_bb * 0.5);
            let up = up_u * (h_bb * 0.5);
            let uv_rect = billboard_uv_rect(bb);
            let col = srgb_rgba_to_linear(bb.color);
            let vs = scratch.bb_verts.len() as u32;
            push_bb_quad_uv(&mut scratch.bb_verts, center, right, up, col, uv_rect);
            if let Some(t) = &bb.texture {
                textures_2d.ensure_loaded_ex(device, queue, project_root, pack, Some(t.as_str()), bb.pixel_art, false);
            }
            scratch.bb_draws.push(BillboardDraw {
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
            let vs = scratch.bb_verts.len() as u32;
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
                push_bb_quad(&mut scratch.bb_verts, pos, cam_right * sz, cam_up * sz, srgb_rgba_to_linear(col_srgb));
            }
            scratch.bb_draws.push(BillboardDraw {
                vertex_start: vs,
                vertex_count: (em.particles.len() * 6) as u32,
                texture: em.texture.clone(),
                pixel_art: false,
                additive: em.additive,
                soft_fallback: em.texture.is_none(),
            });
        }

        if !scratch.bb_verts.is_empty() {
            let bytes = bytemuck::cast_slice(&scratch.bb_verts);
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

        if !scratch.debug_verts.is_empty() {
            let bytes = bytemuck::cast_slice(&scratch.debug_verts);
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

        let gtao_rebuilt = include_shadows_and_gtao && self.gtao_pass.ensure_targets(device, w, h);
        if gtao_rebuilt || ibl_changed {
            let make_scene_bg = |sample_ao, depth_v| {
                create_scene_bg(
                    device,
                    &self.scene_bgl,
                    &self.cam_buffer,
                    &self.lights_buffer,
                    &self.shadow_u_buffer,
                    &self.shadow_pass,
                    &self.gtao_pass,
                    sample_ao,
                    &self.local_shadow_u_buffer,
                    &self.local_shadows,
                    &self.ibl_cache,
                    &self.probe_system.probe_u_buffer,
                    &self.probe_system.probe_env_view,
                    depth_v,
                )
            };
            self.scene_bg = make_scene_bg(true, self.gtao_pass.depth_view());
            if ibl_changed {
                self.rtt_scene_bg = make_scene_bg(false, self.gtao_pass.fallback_depth_view());
                self.probe_face_bgs = std::array::from_fn(|face| {
                    create_scene_bg(
                        device,
                        &self.scene_bgl,
                        self.probe_system.face_cam_buffer(face),
                        &self.lights_buffer,
                        &self.shadow_u_buffer,
                        &self.shadow_pass,
                        &self.gtao_pass,
                        false,
                        &self.local_shadow_u_buffer,
                        &self.local_shadows,
                        &self.ibl_cache,
                        self.probe_system.empty_probe_u_buffer(),
                        &self.probe_system.probe_env_view,
                        self.gtao_pass.fallback_depth_view(),
                    )
                });
            }
        }
        if include_shadows_and_gtao {
            let pending_probes = self.probe_system.collect_and_upload(queue, world, ibl_changed);
            if !pending_probes.is_empty() {
                let probe_draws: Vec<ProbeDrawRef<'_>> = scratch
                    .opaque_items
                    .iter()
                    .filter_map(|it| {
                        let sub = get_submesh_by_key(&self.meshes, &it.mesh_key)?;
                        Some(ProbeDrawRef {
                            vertex_buffer: &sub.vertex_buffer,
                            index_buffer: &sub.index_buffer,
                            index_count: sub.index_count,
                            instance_range: it.obj_idx..(it.obj_idx + 1),
                            mat_bg: self.materials.get_cached(it.mat_key),
                            double_sided: it.double_sided,
                        })
                    })
                    .collect();
                for (eid, slot, center) in pending_probes {
                    self.probe_system.bake_probe(
                        device,
                        queue,
                        encoder,
                        eid,
                        slot,
                        center,
                        &cam_u,
                        &self.probe_face_bgs,
                        &self.object_bg,
                        &probe_draws,
                    );
                }
            }
            let depth_draws =
                build_coalesced_depth_draws(&scratch.opaque_items, &self.meshes, |it| {
                    it.visible_cam && !it.alpha_masked
                });
            let masked_depth_draws = build_coalesced_masked_shadow_draws(
                &scratch.opaque_items,
                &self.meshes,
                &self.materials,
                |it| it.visible_cam && it.alpha_masked,
            );
            self.gtao_pass
                .render(encoder, &self.object_bg, &depth_draws, &masked_depth_draws);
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
        }
        // Screen-space AO belongs only to the view that produced it.
        let scene_bg = if include_shadows_and_gtao {
            &self.scene_bg
        } else {
            &self.rtt_scene_bg
        };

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
            rpass.set_bind_group(0, scene_bg, &[]);
            rpass.draw(0..3, 0..1);

            if !scratch.opaque_items.is_empty() {
                rpass.set_bind_group(0, scene_bg, &[]);
                rpass.set_bind_group(1, &self.object_bg, &[]);
                let mut last_pipe: Option<(bool, bool, Option<&str>)> = None;
                let mut idx = 0usize;
                while idx < scratch.opaque_items.len() {
                    let first = &scratch.opaque_items[idx];
                    if !first.visible_cam {
                        idx += 1;
                        continue;
                    }
                    let start_obj = first.obj_idx;
                    let mut end_obj = first.obj_idx + 1;
                    let mut next = idx + 1;
                    if !first.is_skinned {
                        while next < scratch.opaque_items.len() {
                            let cand = &scratch.opaque_items[next];
                            if cand.visible_cam
                                && !cand.is_skinned
                                && cand.shader_key == first.shader_key
                                && cand.double_sided == first.double_sided
                                && cand.alpha_masked == first.alpha_masked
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
                        let custom_pipe = first
                            .shader_key
                            .as_deref()
                            .and_then(|sk| self.custom_shaders.get(sk, first.double_sided, false));
                        let desired_key = (
                            first.double_sided,
                            first.alpha_masked,
                            custom_pipe.and(first.shader_key.as_deref()),
                        );
                        if last_pipe != Some(desired_key) {
                            let pipe = custom_pipe.unwrap_or(match (first.double_sided, first.alpha_masked) {
                                (true, true) => &self.pbr_masked_ds,
                                (false, true) => &self.pbr_masked,
                                (true, false) => &self.pbr_opaque_ds,
                                (false, false) => &self.pbr_opaque,
                            });
                            rpass.set_pipeline(pipe);
                            last_pipe = Some(desired_key);
                        }
                        rpass.set_bind_group(2, self.materials.get_cached(first.mat_key), &[]);
                        rpass.set_vertex_buffer(0, sub.vertex_buffer.slice(..));
                        rpass.set_index_buffer(sub.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, start_obj..end_obj);
                        if include_shadows_and_gtao {
                            self.last_opaque_draw_calls += 1;
                            self.last_opaque_instances += end_obj - start_obj;
                        }
                    }
                    idx = next;
                }

                let mut outline_active = false;
                let mut oidx = 0usize;
                while oidx < scratch.opaque_items.len() {
                    let first = &scratch.opaque_items[oidx];
                    if !first.visible_cam || !first.has_outline {
                        oidx += 1;
                        continue;
                    }
                    let start_obj = first.obj_idx;
                    let mut end_obj = first.obj_idx + 1;
                    let mut next = oidx + 1;
                    if !first.is_skinned {
                        while next < scratch.opaque_items.len() {
                            let cand = &scratch.opaque_items[next];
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
                rpass.set_bind_group(0, scene_bg, &[]);
                rpass.draw(0..3, 0..1);
            }

            if !scratch.trans_items.is_empty() {
                rpass.set_bind_group(0, scene_bg, &[]);
                rpass.set_bind_group(1, &self.object_bg, &[]);
                let mut last_pipe: Option<(bool, Option<&str>)> = None;
                for item in &scratch.trans_items {
                    let Some(sub) = get_submesh_by_key(&self.meshes, &item.mesh_key) else {
                        continue;
                    };
                    let custom_pipe = item
                        .shader_key
                        .as_deref()
                        .and_then(|sk| self.custom_shaders.get(sk, item.double_sided, true));
                    let desired_key = (
                        item.double_sided,
                        custom_pipe.and(item.shader_key.as_deref()),
                    );
                    if last_pipe != Some(desired_key) {
                        let pipe = custom_pipe.unwrap_or(if item.double_sided {
                            &self.pbr_blend_ds
                        } else {
                            &self.pbr_blend
                        });
                        rpass.set_pipeline(pipe);
                        last_pipe = Some(desired_key);
                    }
                    rpass.set_bind_group(2, self.materials.get_cached(item.mat_key), &[]);
                    rpass.set_vertex_buffer(0, sub.vertex_buffer.slice(..));
                    rpass.set_index_buffer(sub.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..sub.index_count, 0, item.obj_idx..(item.obj_idx + 1));
                }
            }

            if !scratch.bb_draws.is_empty()
                && let Some(vb) = &self.bb_vb
            {
                rpass.set_bind_group(0, scene_bg, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                for d in &scratch.bb_draws {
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

            if !scratch.debug_verts.is_empty()
                && let Some(vb) = &self.line_vb
            {
                rpass.set_pipeline(&self.debug_pipeline);
                rpass.set_bind_group(0, scene_bg, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                rpass.draw(0..scratch.debug_verts.len() as u32, 0..1);
            }
        }

        if include_shadows_and_gtao {
            self.decal_pass.render(
                device,
                queue,
                encoder,
                world,
                &self.cam_buffer,
                hdr_view,
                self.gtao_pass.depth_view(),
            );
            if env.ssr_enabled && env.ssr_intensity > 0.001 {
                let ssr_draws: Vec<SsrDrawRef<'_>> = scratch
                    .opaque_items
                    .iter()
                    .filter(|it| it.visible_cam)
                    .filter_map(|it| {
                        let sub = get_submesh_by_key(&self.meshes, &it.mesh_key)?;
                        Some(SsrDrawRef {
                            vertex_buffer: &sub.vertex_buffer,
                            index_buffer: &sub.index_buffer,
                            index_count: sub.index_count,
                            instance_range: it.obj_idx..(it.obj_idx + 1),
                            mat_bg: self.materials.get_cached(it.mat_key),
                            double_sided: it.double_sided,
                        })
                    })
                    .collect();
                self.ssr_pass.render_and_composite(
                    device,
                    queue,
                    encoder,
                    w,
                    h,
                    env.ssr_intensity,
                    &self.cam_buffer,
                    hdr_view,
                    self.gtao_pass.depth_view(),
                    &self.object_bg,
                    &ssr_draws,
                );
            }
        }

        self.frame_scratch = scratch;
        (inv_view_proj, cam_pos, env)
    }
}

fn world_bounds_from_aabb(model: Mat4, local_min: [f32; 3], local_max: [f32; 3]) -> (Vec3, f32) {
    let min_v = Vec3::from_array(local_min);
    let max_v = Vec3::from_array(local_max);
    let center = (min_v + max_v) * 0.5;
    let half = (max_v - min_v) * 0.5;
    let world_center = model.transform_point3(center);
    let world_half = model.x_axis.truncate().abs() * half.x
        + model.y_axis.truncate().abs() * half.y
        + model.z_axis.truncate().abs() * half.z;
    (world_center, world_half.length())
}

fn primitive_uv_metric_scale(kind: MeshKind) -> [f32; 4] {
    match kind {
        MeshKind::Cube | MeshKind::Plane | MeshKind::Pyramid | MeshKind::Asset => {
            [1.0, 1.0, 1.0, 0.0]
        }
        MeshKind::Cylinder => [1.0, 1.0, std::f32::consts::PI, 0.0],
        MeshKind::Cone => [1.0, 1.118, std::f32::consts::PI * 0.5, 0.0],
        MeshKind::Sphere => [std::f32::consts::PI * 0.75, std::f32::consts::FRAC_PI_2, 1.0, 0.0],
        MeshKind::Capsule => [std::f32::consts::PI * 0.8, 2.2, 1.0, 0.0],
        MeshKind::Torus => [
            std::f32::consts::TAU * 0.36,
            std::f32::consts::TAU * 0.14,
            1.0,
            0.0,
        ],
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
        MeshSourceKey::BillboardQuad => meshes.get_billboard_quad(),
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
        let mut bounds_min = first.world_center - Vec3::splat(first.world_radius);
        let mut bounds_max = first.world_center + Vec3::splat(first.world_radius);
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
                    let r = Vec3::splat(cand.world_radius);
                    bounds_min = bounds_min.min(cand.world_center - r);
                    bounds_max = bounds_max.max(cand.world_center + r);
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
                    bounds_min,
                    bounds_max,
                },
                first.double_sided,
            ));
        }
        i = next;
    }
    out
}

fn build_coalesced_masked_shadow_draws<'a>(
    items: &[DrawItem3D],
    meshes: &'a Mesh3DCache,
    materials: &'a MaterialGpuCache,
    filter: impl Fn(&DrawItem3D) -> bool,
) -> Vec<MaskedShadowDrawRef<'a>> {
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
        let mut bounds_min = first.world_center - Vec3::splat(first.world_radius);
        let mut bounds_max = first.world_center + Vec3::splat(first.world_radius);
        let mut next = i + 1;
        if !first.is_skinned {
            while next < items.len() {
                let cand = &items[next];
                if filter(cand)
                    && !cand.is_skinned
                    && cand.double_sided == first.double_sided
                    && cand.mesh_key == first.mesh_key
                    && cand.mat_key == first.mat_key
                    && cand.obj_idx == end_obj
                {
                    let r = Vec3::splat(cand.world_radius);
                    bounds_min = bounds_min.min(cand.world_center - r);
                    bounds_max = bounds_max.max(cand.world_center + r);
                    end_obj += 1;
                    next += 1;
                } else {
                    break;
                }
            }
        }
        if let Some(sub) = get_submesh_by_key(meshes, &first.mesh_key) {
            out.push(MaskedShadowDrawRef {
                vertex_buffer: &sub.vertex_buffer,
                index_buffer: &sub.index_buffer,
                index_count: sub.index_count,
                instance_range: start_obj..end_obj,
                mat_bg: materials.get_cached(first.mat_key),
                double_sided: first.double_sided,
                bounds_min,
                bounds_max,
            });
        }
        i = next;
    }
    out
}

fn compute_billboard_basis(
    facing: BillboardFacing3D,
    wt: &Transform,
    cam_pos: Vec3,
    cam_right: Vec3,
    cam_up: Vec3,
    cam_fwd_toward: Vec3,
) -> (Vec3, Vec3, Vec3) {
    match facing {
        BillboardFacing3D::Spherical => {
            let fwd = cam_right.cross(cam_up).normalize_or_zero();
            (
                cam_right,
                cam_up,
                if fwd.length_squared() > 1e-6 { fwd } else { Vec3::Z },
            )
        }
        BillboardFacing3D::Cylindrical => {
            let up = Vec3::Y;
            let mut to_cam = Vec3::new(cam_pos.x - wt.position[0], 0.0, cam_pos.z - wt.position[2]);
            if to_cam.length_squared() < 1e-6 {
                to_cam = Vec3::new(cam_fwd_toward.x, 0.0, cam_fwd_toward.z);
            }
            let fwd = if to_cam.length_squared() > 1e-6 {
                to_cam.normalize()
            } else {
                Vec3::Z
            };
            let right = up.cross(fwd).normalize_or_zero();
            (
                if right.length_squared() > 1e-6 {
                    right
                } else {
                    Vec3::X
                },
                up,
                fwd,
            )
        }
        BillboardFacing3D::Fixed => {
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                wt.rotation_deg[1].to_radians(),
                wt.rotation_deg[0].to_radians(),
                wt.rotation_deg[2].to_radians(),
            );
            (rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z)
        }
    }
}

fn billboard_frame_bounds(bb: &Billboard3D) -> (f32, f32, f32, f32) {
    let cols = bb.sheet_grid[0].max(1);
    let rows = bb.sheet_grid[1].max(1);
    let total = cols.saturating_mul(rows).max(1);
    let f = bb.frame % total;
    let col = f % cols;
    let row = f / cols;
    let du = 1.0 / cols as f32;
    let dv = 1.0 / rows as f32;
    (col as f32 * du, row as f32 * dv, du, dv)
}

fn billboard_uv_scale_offset(bb: &Billboard3D) -> ([f32; 2], [f32; 2]) {
    let (u0, v0, du, dv) = billboard_frame_bounds(bb);
    let (su, ou) = if bb.flip_x { (-du, u0 + du) } else { (du, u0) };
    let (sv, ov) = if bb.flip_y { (-dv, v0 + dv) } else { (dv, v0) };
    ([su, sv], [ou, ov])
}

fn billboard_uv_rect(bb: &Billboard3D) -> [f32; 4] {
    let (u0, v0, du, dv) = billboard_frame_bounds(bb);
    let u1 = u0 + du;
    let v1 = v0 + dv;
    let (ul, ur) = if bb.flip_x { (u1, u0) } else { (u0, u1) };
    let (vt, vb) = if bb.flip_y { (v1, v0) } else { (v0, v1) };
    [ul, ur, vt, vb]
}

fn push_bb_quad(
    verts: &mut Vec<BillboardVertex3D>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    color: [f32; 4],
) {
    push_bb_quad_uv(verts, center, right, up, color, [0.0, 1.0, 0.0, 1.0]);
}

fn push_bb_quad_uv(
    verts: &mut Vec<BillboardVertex3D>,
    center: Vec3,
    right: Vec3,
    up: Vec3,
    color: [f32; 4],
    uv_rect: [f32; 4],
) {
    let [u_l, u_r, v_t, v_b] = uv_rect;
    let p0 = (center - right - up).to_array();
    let p1 = (center + right - up).to_array();
    let p2 = (center + right + up).to_array();
    let p3 = (center - right + up).to_array();
    verts.push(BillboardVertex3D { position: p0, color, uv: [u_l, v_b] });
    verts.push(BillboardVertex3D { position: p1, color, uv: [u_r, v_b] });
    verts.push(BillboardVertex3D { position: p2, color, uv: [u_r, v_t] });
    verts.push(BillboardVertex3D { position: p0, color, uv: [u_l, v_b] });
    verts.push(BillboardVertex3D { position: p2, color, uv: [u_r, v_t] });
    verts.push(BillboardVertex3D { position: p3, color, uv: [u_l, v_t] });
}

pub(crate) struct ResolvedCamera3D {
    pub eye: Vec3,
    pub view: Mat4,
    pub proj: Mat4,
    pub fov_rad: f32,
    pub ortho_height: Option<f32>,
    pub near: f32,
}

pub(crate) fn compute_camera_3d(
    world: &EngineWorld,
    aspect: f32,
    override_cam: Option<EditorCameraOverride>,
) -> ResolvedCamera3D {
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
                let view = flopr_core::camera_view_3d(eye, tgt, Vec3::Y);
                let proj = perspective(fov, aspect, 0.1, 500.0);
                return ResolvedCamera3D {
                    eye,
                    view,
                    proj,
                    fov_rad: fov,
                    ortho_height: None,
                    near: 0.1,
                };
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
                let view = flopr_core::camera_view_3d(eye, eye + fwd, Vec3::Y);
                let proj = perspective(fov, aspect, 0.1, 500.0);
                return ResolvedCamera3D {
                    eye,
                    view,
                    proj,
                    fov_rad: fov,
                    ortho_height: None,
                    near: 0.1,
                };
            }
            EditorCameraOverride::Ortho2D { .. } => {}
        }
    }

    if let Some((tr, cam)) = world.active_camera()
        && let Some(resolved) = compute_camera_from_entity(&tr, &cam, aspect)
    {
        return resolved;
    }

    let eye = Vec3::new(6.0, 5.0, 8.0);
    let fov = 55.0_f32.to_radians();
    let view = flopr_core::camera_view_3d(eye, Vec3::ZERO, Vec3::Y);
    let proj = perspective(fov, aspect, 0.1, 500.0);
    ResolvedCamera3D {
        eye,
        view,
        proj,
        fov_rad: fov,
        ortho_height: None,
        near: 0.1,
    }
}

fn compute_camera_from_entity(
    tr: &Transform,
    cam: &Camera,
    aspect: f32,
) -> Option<ResolvedCamera3D> {
    match cam.mode {
        CameraMode::Perspective3D { fov_deg, target } => {
            let eye = Vec3::from_array(tr.position);
            let tgt = if cam.use_transform_rotation {
                eye + Vec3::from_array(transform_forward(tr))
            } else {
                Vec3::from_array(target)
            };
            let up = if cam.use_transform_rotation {
                Vec3::from_array(transform_up(tr))
            } else {
                Vec3::Y
            };
            let near = cam.near.max(0.02);
            let far = cam.far.max(near + 1.0);
            let fov = fov_deg.clamp(15.0, 140.0).to_radians();
            let view = flopr_core::camera_view_3d(eye, tgt, up);
            let proj = perspective(fov, aspect, near, far);
            Some(ResolvedCamera3D {
                eye,
                view,
                proj,
                fov_rad: fov,
                ortho_height: None,
                near,
            })
        }
        CameraMode::Ortho3D {
            ortho_height,
            target,
        } => {
            let eye = Vec3::from_array(tr.position);
            let tgt = if cam.use_transform_rotation {
                eye + Vec3::from_array(transform_forward(tr))
            } else {
                Vec3::from_array(target)
            };
            let up = if cam.use_transform_rotation {
                Vec3::from_array(transform_up(tr))
            } else {
                Vec3::Y
            };
            let near = cam.near.max(0.02);
            let far = cam.far.max(near + 1.0);
            let oh = ortho_height.max(0.2);
            let half_h = oh * 0.5;
            let half_w = half_h * aspect;
            let view = flopr_core::camera_view_3d(eye, tgt, up);
            let proj = orthographic(-half_w, half_w, -half_h, half_h, near, far);
            Some(ResolvedCamera3D {
                eye,
                view,
                proj,
                fov_rad: 55.0_f32.to_radians(),
                ortho_height: Some(oh),
                near,
            })
        }
        CameraMode::Ortho2D { .. } => None,
    }
}
