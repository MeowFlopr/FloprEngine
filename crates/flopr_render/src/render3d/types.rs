use bytemuck::{Pod, Zeroable};

pub const MAX_LIGHTS_3D: usize = 64;
pub const SHADOW_CASCADE_COUNT: usize = 3;
pub const SHADOW_MAP_SIZE: u32 = 2048;
pub const MAX_LOCAL_SHADOW_LAYERS: usize = 32;
pub const LOCAL_SHADOW_SIZE: u32 = 1024;
pub const MAX_REFLECTION_PROBES: usize = 8;
pub const PROBE_FACE_SIZE: u32 = 128;
pub const PROBE_EQUIRECT_W: u32 = 256;
pub const PROBE_EQUIRECT_H: u32 = 128;
pub const PROBE_MIP_LEVELS: u32 = 5;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Vertex3DGpu {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
    pub outline_normal: [f32; 3],
}

impl Vertex3DGpu {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3DGpu>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Uint32x4,
                },
                wgpu::VertexAttribute {
                    offset: 80,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 96,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x3,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Camera3DUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub ambient_ibl: [f32; 4],
    pub sun_dir_int: [f32; 4],
    pub sun_color_flags: [f32; 4],
    pub sky_top: [f32; 4],
    pub sky_horizon: [f32; 4],
    pub sky_ground: [f32; 4],
    pub fog_color_range: [f32; 4],
    pub fog_end_exposure: [f32; 4],
    pub viewport_params: [f32; 4],
    pub sky_atmosphere: [f32; 4],
    pub hdri_params: [f32; 4],
    pub vol_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Light3DGpu {
    pub pos_range: [f32; 4],
    pub dir_kind: [f32; 4],
    pub color_int: [f32; 4],
    pub spot_params: [f32; 4],
    pub area_right_hw: [f32; 4],
    pub area_up_hh: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct LightBufferGpu {
    pub count: [u32; 4],
    pub items: [Light3DGpu; MAX_LIGHTS_3D],
}

impl Default for LightBufferGpu {
    fn default() -> Self {
        Self {
            count: [0; 4],
            items: [Light3DGpu {
                pos_range: [0.0; 4],
                dir_kind: [0.0; 4],
                color_int: [0.0; 4],
                spot_params: [0.0, -1.0, 0.0015, 0.0],
                area_right_hw: [0.0; 4],
                area_up_hh: [0.0; 4],
            }; MAX_LIGHTS_3D],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct ShadowUniformGpu {
    pub light_vp: [[[f32; 4]; 4]; SHADOW_CASCADE_COUNT],
    pub splits: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct LocalShadowUniformGpu {
    pub light_vp: [[[f32; 4]; 4]; MAX_LOCAL_SHADOW_LAYERS],
    pub params: [[f32; 4]; MAX_LOCAL_SHADOW_LAYERS],
}

impl Default for LocalShadowUniformGpu {
    fn default() -> Self {
        Self {
            light_vp: [[[0.0; 4]; 4]; MAX_LOCAL_SHADOW_LAYERS],
            params: [[0.0; 4]; MAX_LOCAL_SHADOW_LAYERS],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct ProbeEntryGpu {
    pub center_intensity: [f32; 4],
    pub extents_blend: [f32; 4],
    pub meta: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct ProbeUniformGpu {
    pub count: [u32; 4],
    pub items: [ProbeEntryGpu; MAX_REFLECTION_PROBES],
}

impl Default for ProbeUniformGpu {
    fn default() -> Self {
        Self {
            count: [0; 4],
            items: [ProbeEntryGpu {
                center_intensity: [0.0; 4],
                extents_blend: [1.0, 1.0, 1.0, 1.0],
                meta: [0.0; 4],
            }; MAX_REFLECTION_PROBES],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct ShadowCamUniformGpu {
    pub light_vp: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Object3DGpu {
    pub model: [[f32; 4]; 4],
    pub normal_mat: [[f32; 4]; 4],
    pub tint_linear: [f32; 4],
    pub flags: [u32; 4],
    pub uv_metric_scale: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Material3DUniform {
    pub base_color_linear: [f32; 4],
    pub emissive_linear_strength: [f32; 4],
    pub pbr_params: [f32; 4],
    pub uv_params: [f32; 4],
    pub flags: [f32; 4],
    pub stylize_params: [f32; 4],
    pub shadow_tint_params: [f32; 4],
    pub outline_params: [f32; 4],
    pub clay_params: [f32; 4],
    pub surface_params: [f32; 4],
    pub subsurface_color_linear: [f32; 4],
    pub tile_params: [f32; 4],
    pub shader_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct LineVertex3D {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

impl LineVertex3D {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LineVertex3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct BillboardVertex3D {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub uv: [f32; 2],
}

impl BillboardVertex3D {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<BillboardVertex3D>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 28,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
            ],
        }
    }
}
