use crate::font::TtfFontAtlas;
use bytemuck::{Pod, Zeroable};
use flopr_core::{BlendMode2D, StartupConfig};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("No GPU adapter found")]
    NoAdapter,
    #[error("GPU device request failed: {0}")]
    DeviceRequest(#[from] wgpu::RequestDeviceError),
    #[error("Image encode failed: {0}")]
    ImageEncode(#[from] image::ImageError),
    #[error("Buffer map failed")]
    BufferMap,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
    pub lit: f32,
    pub uv: [f32; 2],
    pub shader_params: [f32; 4],
}

impl Vertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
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
                    format: wgpu::VertexFormat::Float32,
                },
                wgpu::VertexAttribute {
                    offset: 44,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 52,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(crate) struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    pub ambient: [f32; 4],
    pub params: [f32; 4],
}

#[derive(Debug, Clone, Copy)]
pub enum EditorCameraOverride {
    Ortho2D { center: [f32; 2], zoom: f32 },
    Orbit3D { target: [f32; 3], yaw: f32, pitch: f32, distance: f32 },
    Fly3D { position: [f32; 3], yaw: f32, pitch: f32 },
}

#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    pub show_grid: bool,
    pub show_colliders: bool,
    pub show_camera_bounds: bool,
    pub show_ui: bool,
    pub selected_entity_id: Option<u64>,
    pub selected_entity_ids: Vec<u64>,
    pub exclude_mesh_id: Option<u64>,
    pub camera_override: Option<EditorCameraOverride>,
}

impl RenderOptions {
    pub(crate) fn is_selected(&self, id: u64) -> bool {
        self.selected_entity_id == Some(id) || self.selected_entity_ids.contains(&id)
    }
}

/// Converts an sRGB component `[0.0..1.0]` to linear space.
///
/// INVARIANT: Stored component/UI colors in `flopr_core` are sRGB; convert CPU vertex and clear
/// colors once here before writing to `Rgba8UnormSrgb` targets (never on sRGB-sampled textures).
pub(crate) fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn srgb_rgba_to_linear(c: [f32; 4]) -> [f32; 4] {
    [
        srgb_to_linear(c[0]),
        srgb_to_linear(c[1]),
        srgb_to_linear(c[2]),
        c[3],
    ]
}

/// Offscreen color target shared between `SceneRenderer` and the editor viewport.
///
/// INVARIANT: Render scene passes into `view` (`Rgba8UnormSrgb`), but register `unorm_view`
/// (`Rgba8Unorm`) with `egui-wgpu` because `egui` applies its own gamma transform.
pub struct OffscreenTarget {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub unorm_view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct DrawBatch {
    pub index_start: u32,
    pub index_count: u32,
    pub texture: Option<String>,
    pub pixel_art: bool,
    pub repeat: bool,
    pub blend_mode: BlendMode2D,
    pub clip_rect: Option<[f32; 4]>,
    pub shader: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadingOverlayState<'a> {
    pub config: &'a StartupConfig,
    pub title: &'a str,
    pub stage_label: &'a str,
    pub progress: f32,
    pub elapsed: f32,
    pub overlay_alpha: f32,
    pub clear_background: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum UiBatchTex {
    White,
    Font,
    BrandLogo,
    TtfFont(String),
    Image(String, bool),
}

pub(crate) struct GpuTtfFont {
    pub atlas: TtfFontAtlas,
    pub texture: Option<wgpu::Texture>,
    pub bind_group: Option<wgpu::BindGroup>,
}

pub(crate) struct UiBatch {
    pub index_start: u32,
    pub index_count: u32,
    pub tex: UiBatchTex,
    pub clip_rect: Option<[f32; 4]>,
}

#[derive(Default)]
pub(crate) struct GpuMeshBuffers {
    pub vertex_buffer: Option<wgpu::Buffer>,
    vb_capacity: usize,
    pub index_buffer: Option<wgpu::Buffer>,
    ib_capacity: usize,
}

impl GpuMeshBuffers {
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[Vertex],
        indices: &[u32],
        label_prefix: &str,
    ) {
        if vertices.is_empty() || indices.is_empty() {
            return;
        }
        let vb_bytes = bytemuck::cast_slice(vertices);
        if self.vertex_buffer.is_none() || self.vb_capacity < vb_bytes.len() {
            let cap = vb_bytes.len().next_power_of_two().max(4096);
            self.vertex_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{label_prefix}_vb")),
                size: cap as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.vb_capacity = cap;
        }
        if let Some(vb) = &self.vertex_buffer {
            queue.write_buffer(vb, 0, vb_bytes);
        }

        let ib_bytes = bytemuck::cast_slice(indices);
        if self.index_buffer.is_none() || self.ib_capacity < ib_bytes.len() {
            let cap = ib_bytes.len().next_power_of_two().max(2048);
            self.index_buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{label_prefix}_ib")),
                size: cap as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.ib_capacity = cap;
        }
        if let Some(ib) = &self.index_buffer {
            queue.write_buffer(ib, 0, ib_bytes);
        }
    }
}
