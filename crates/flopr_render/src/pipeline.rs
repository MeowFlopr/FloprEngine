use crate::types::Vertex;
use flopr_core::{BlendMode2D, EngineWorld};
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    depth_write_enabled: Option<bool>,
    depth_compare: Option<wgpu::CompareFunction>,
    blend: wgpu::BlendState,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(Vertex::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled,
            depth_compare,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn additive_blend_state() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

const BUILTIN_FLASH_WGSL: &str = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;

@group(1) @binding(1)
var diffuse_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) lit: f32,
    @location(4) uv: vec2<f32>,
    @location(5) shader_params: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shader_params: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    out.shader_params = in.shader_params;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(diffuse_tex, diffuse_sampler, in.uv);
    let base = tex_color * in.color;
    if (base.a < 0.004) {
        discard;
    }
    let amt = clamp(in.shader_params.a, 0.0, 1.0);
    let flash_rgb = mix(base.rgb, in.shader_params.rgb, amt);
    return vec4<f32>(flash_rgb, base.a);
}
"#;

const BUILTIN_OUTLINE_WGSL: &str = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;

@group(1) @binding(1)
var diffuse_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) lit: f32,
    @location(4) uv: vec2<f32>,
    @location(5) shader_params: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shader_params: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    out.shader_params = in.shader_params;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(diffuse_tex, diffuse_sampler, in.uv);
    let base = tex_color * in.color;
    if (base.a >= 0.1) {
        return base;
    }
    let width_px = max(in.shader_params.a, 1.0);
    let dims = vec2<f32>(textureDimensions(diffuse_tex));
    let step_uv = vec2<f32>(width_px / max(dims.x, 1.0), width_px / max(dims.y, 1.0));
    var hit = 0.0;
    let dirs = array<vec2<f32>, 8>(
        vec2<f32>(1.0, 0.0),
        vec2<f32>(-1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, -1.0),
        vec2<f32>(0.707, 0.707),
        vec2<f32>(-0.707, 0.707),
        vec2<f32>(0.707, -0.707),
        vec2<f32>(-0.707, -0.707),
    );
    for (var i = 0; i < 8; i = i + 1) {
        let a = textureSample(diffuse_tex, diffuse_sampler, in.uv + dirs[i] * step_uv).a;
        hit = max(hit, a);
    }
    if (hit > 0.25) {
        return vec4<f32>(in.shader_params.rgb, in.color.a);
    }
    discard;
    return vec4<f32>(0.0);
}
"#;

const BUILTIN_PALETTE_SWAP_WGSL: &str = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;

@group(1) @binding(1)
var diffuse_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) lit: f32,
    @location(4) uv: vec2<f32>,
    @location(5) shader_params: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shader_params: vec4<f32>,
};

fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
    let k = vec4<f32>(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
    let p = mix(vec4<f32>(c.bg, k.wz), vec4<f32>(c.gb, k.xy), step(c.b, c.g));
    let q = mix(vec4<f32>(p.xyw, c.r), vec4<f32>(c.r, p.yzx), step(p.x, c.r));
    let d = q.x - min(q.w, q.y);
    let e = 1.0e-10;
    return vec3<f32>(abs(q.z + (q.w - q.y) / (6.0 * d + e)), d / (q.x + e), q.x);
}

fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
    let k = vec4<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    let p = abs(fract(c.xxx + k.xyz) * 6.0 - k.www);
    return c.z * mix(k.xxx, clamp(p - k.xxx, vec3<f32>(0.0), vec3<f32>(1.0)), c.y);
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    out.shader_params = in.shader_params;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(diffuse_tex, diffuse_sampler, in.uv);
    let base = tex_color * in.color;
    if (base.a < 0.004) {
        discard;
    }
    var hsv = rgb_to_hsv(tex_color.rgb);
    let src_hue = fract(in.shader_params.x);
    let dst_hue = fract(in.shader_params.y);
    let tol = in.shader_params.z;
    let sat_boost = 1.0 + in.shader_params.w;
    if (hsv.y > 0.08) {
        if (tol <= 0.0) {
            hsv.x = fract(hsv.x + dst_hue - src_hue);
            hsv.y = clamp(hsv.y * sat_boost, 0.0, 1.0);
        } else {
            let dh = abs(hsv.x - src_hue);
            let dist = min(dh, 1.0 - dh);
            if (dist <= tol) {
                hsv.x = dst_hue;
                hsv.y = clamp(hsv.y * sat_boost, 0.0, 1.0);
            }
        }
    }
    let rgb = hsv_to_rgb(hsv) * in.color.rgb;
    return vec4<f32>(rgb, base.a);
}
"#;

#[derive(Default)]
pub(crate) struct ShaderCache {
    entries: HashMap<(String, bool), Option<wgpu::RenderPipeline>>,
}

impl ShaderCache {
    pub fn ensure_loaded(
        &mut self,
        device: &wgpu::Device,
        pipeline_layout: &wgpu::PipelineLayout,
        target_format: wgpu::TextureFormat,
        world: &EngineWorld,
        shader_path: &str,
        blend_mode: BlendMode2D,
    ) {
        let trimmed = shader_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let is_add = blend_mode == BlendMode2D::Additive;
        let key = (trimmed.to_string(), is_add);
        if self.entries.contains_key(&key) {
            return;
        }
        let src = match trimmed {
            "builtin:flash" => BUILTIN_FLASH_WGSL.to_string(),
            "builtin:outline" => BUILTIN_OUTLINE_WGSL.to_string(),
            "builtin:palette_swap" => BUILTIN_PALETTE_SWAP_WGSL.to_string(),
            _ => match world.read_project_string(trimmed) {
                Ok(s) => s,
                Err(_) => {
                    self.entries.insert(key, None);
                    return;
                }
            },
        };
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(trimmed),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        let blend = if is_add {
            additive_blend_state()
        } else {
            wgpu::BlendState::ALPHA_BLENDING
        };
        let pipeline = create_render_pipeline(
            device,
            &module,
            pipeline_layout,
            target_format,
            Some(false),
            Some(wgpu::CompareFunction::Always),
            blend,
            trimmed,
        );
        let err = pollster::block_on(scope.pop());
        if err.is_some() {
            self.entries.insert(key, None);
        } else {
            self.entries.insert(key, Some(pipeline));
        }
    }

    pub fn get(&self, shader_path: &str, blend_mode: BlendMode2D) -> Option<&wgpu::RenderPipeline> {
        let trimmed = shader_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let is_add = blend_mode == BlendMode2D::Additive;
        self.entries
            .get(&(trimmed.to_string(), is_add))
            .and_then(|o| o.as_ref())
    }

    pub fn invalidate(&mut self, path: &str) {
        let trimmed = path.trim();
        self.entries.retain(|(k, _), _| k != trimmed);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
