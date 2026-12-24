use crate::render3d::make_pbr_pipeline;
use flopr_core::EngineWorld;
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

const CUSTOM_SHADER3D_PRELUDE: &str = r#"
struct Camera3DUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    camera_pos: vec4<f32>,
    ambient_ibl: vec4<f32>,
    sun_dir_int: vec4<f32>,
    sun_color_flags: vec4<f32>,
    sky_top: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_ground: vec4<f32>,
    fog_color_range: vec4<f32>,
    fog_end_exposure: vec4<f32>,
    viewport_params: vec4<f32>,
    sky_atmosphere: vec4<f32>,
    hdri_params: vec4<f32>,
    vol_params: vec4<f32>,
};

struct Object3DGpu {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    tint_linear: vec4<f32>,
    flags: vec4<u32>,
    uv_metric_scale: vec4<f32>,
};

struct Material3DUniform {
    base_color_linear: vec4<f32>,
    emissive_linear_strength: vec4<f32>,
    pbr_params: vec4<f32>,
    uv_params: vec4<f32>,
    flags: vec4<f32>,
    stylize_params: vec4<f32>,
    shadow_tint_params: vec4<f32>,
    outline_params: vec4<f32>,
    clay_params: vec4<f32>,
    surface_params: vec4<f32>,
    subsurface_color_linear: vec4<f32>,
    tile_params: vec4<f32>,
    shader_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

@group(2) @binding(0)
var<uniform> mat: Material3DUniform;

@group(2) @binding(1)
var albedo_tex: texture_2d<f32>;

@group(2) @binding(5)
var emissive_tex: texture_2d<f32>;

@group(2) @binding(6)
var mat_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct CustomFragIn {
    world_pos: vec3<f32>,
    world_normal: vec3<f32>,
    uv: vec2<f32>,
    color: vec4<f32>,
    view_dir: vec3<f32>,
    time: f32,
};

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> VertexOutput {
    let obj = objects[instance_idx];
    var local_pos = vec4<f32>(in.position, 1.0);
    var local_nrm = vec4<f32>(in.normal, 0.0);
    let bone_off = obj.flags.x;
    let bone_cnt = obj.flags.y;
    if (bone_cnt > 0u) {
        let w = in.weights;
        let w_sum = w.x + w.y + w.z + w.w;
        if (w_sum > 0.0001) {
            let j0 = min(in.joints.x, bone_cnt - 1u);
            let j1 = min(in.joints.y, bone_cnt - 1u);
            let j2 = min(in.joints.z, bone_cnt - 1u);
            let j3 = min(in.joints.w, bone_cnt - 1u);
            let skin_m = bones[bone_off + j0] * w.x
                + bones[bone_off + j1] * w.y
                + bones[bone_off + j2] * w.z
                + bones[bone_off + j3] * w.w;
            local_pos = skin_m * local_pos;
            local_nrm = skin_m * local_nrm;
        }
    }
    let wp = obj.model * local_pos;
    let wn = normalize((obj.normal_mat * vec4<f32>(local_nrm.xyz, 0.0)).xyz);
    var out: VertexOutput;
    out.clip_position = cam.view_proj * wp;
    out.world_pos = wp.xyz;
    out.world_normal = wn;
    out.uv = in.uv * mat.uv_params.xy + mat.uv_params.zw;
    out.color = in.color * obj.tint_linear * mat.base_color_linear;
    return out;
}
"#;

const CUSTOM_SHADER3D_FS_ENTRY: &str = r#"
@fragment
fn fs_main(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    var n = normalize(in.world_normal);
    if (!is_front) {
        n = -n;
    }
    var fin: CustomFragIn;
    fin.world_pos = in.world_pos;
    fin.world_normal = n;
    fin.uv = in.uv;
    fin.color = in.color;
    fin.view_dir = normalize(cam.camera_pos.xyz - in.world_pos);
    fin.time = cam.fog_end_exposure.w;
    let res = custom_fragment(fin);
    let cutoff = mat.flags.x;
    if (cutoff >= 0.0 && res.a < cutoff) {
        discard;
    }
    return res;
}
"#;

const BUILTIN_HOLOGRAM_HOOK: &str = r#"
fn custom_fragment(in: CustomFragIn) -> vec4<f32> {
    let freq = select(mat.shader_params.x, 18.0, abs(mat.shader_params.x) < 0.001);
    let speed = select(mat.shader_params.y, 2.5, abs(mat.shader_params.y) < 0.001);
    let fpow = select(mat.shader_params.z, 2.0, mat.shader_params.z <= 0.001);
    let alpha_mul = select(mat.shader_params.w, 0.85, mat.shader_params.w <= 0.001);
    let ndotv = abs(dot(normalize(in.world_normal), in.view_dir));
    let fresnel = pow(clamp(1.0 - ndotv, 0.0, 1.0), fpow);
    let scan = 0.55 + 0.45 * sin(in.world_pos.y * freq - in.time * speed * 6.2831);
    let tex = textureSample(albedo_tex, mat_sampler, in.uv);
    let col = in.color.rgb * tex.rgb * (0.45 + fresnel * 1.8) * (0.7 + 0.6 * scan);
    let a = clamp(tex.a * in.color.a * alpha_mul * (0.35 + 0.65 * fresnel), 0.0, 1.0);
    return vec4<f32>(col, a);
}
"#;

const BUILTIN_WATER_HOOK: &str = r#"
fn custom_fragment(in: CustomFragIn) -> vec4<f32> {
    let scale = select(mat.shader_params.x, 3.0, abs(mat.shader_params.x) < 0.001);
    let speed = select(mat.shader_params.y, 1.4, abs(mat.shader_params.y) < 0.001);
    let foam_amt = clamp(select(mat.shader_params.z, 0.35, mat.shader_params.z < 0.0), 0.0, 2.0);
    let opacity = select(mat.shader_params.w, 0.82, mat.shader_params.w <= 0.001);
    let p = in.world_pos.xz * scale;
    let t = in.time * speed;
    let w1 = sin(p.x * 2.1 + t * 2.3 + cos(p.y * 1.7 - t));
    let w2 = cos(p.y * 2.6 - t * 1.9 + sin(p.x * 1.5 + t));
    let n = normalize(vec3<f32>(w1 * 0.14, 1.0, w2 * 0.14));
    let ndotv = clamp(dot(n, in.view_dir), 0.0, 1.0);
    let fresnel = pow(1.0 - ndotv, 3.0);
    let sun_dir = normalize(cam.sun_dir_int.xyz);
    let half_v = normalize(sun_dir + in.view_dir);
    let spec = pow(clamp(dot(n, half_v), 0.0, 1.0), 48.0) * cam.sun_dir_int.w;
    let caustic = pow(clamp(0.5 + 0.5 * (w1 * w2), 0.0, 1.0), 4.0) * foam_amt;
    let tex = textureSample(albedo_tex, mat_sampler, in.uv + vec2<f32>(w1, w2) * 0.02);
    let base = in.color.rgb * tex.rgb;
    let rgb = base * (0.55 + 0.45 * max(dot(n, sun_dir), 0.15)) + cam.sky_horizon.rgb * fresnel * 0.6 + vec3<f32>(spec + caustic);
    return vec4<f32>(rgb, clamp(in.color.a * opacity, 0.0, 1.0));
}
"#;

const BUILTIN_CRT_HOOK: &str = r#"
fn custom_fragment(in: CustomFragIn) -> vec4<f32> {
    let lines = select(mat.shader_params.x, 120.0, mat.shader_params.x <= 0.001);
    let chroma = select(mat.shader_params.y, 0.004, abs(mat.shader_params.y) < 0.00001);
    let vig_str = clamp(select(mat.shader_params.z, 0.35, mat.shader_params.z < 0.0), 0.0, 1.0);
    let glow = select(mat.shader_params.w, 1.15, mat.shader_params.w <= 0.001);
    let uv = in.uv;
    let r = textureSample(albedo_tex, mat_sampler, uv + vec2<f32>(chroma, 0.0)).r;
    let g = textureSample(albedo_tex, mat_sampler, uv).g;
    let b = textureSample(albedo_tex, mat_sampler, uv - vec2<f32>(chroma, 0.0)).b;
    let a = textureSample(albedo_tex, mat_sampler, uv).a * in.color.a;
    let scan = 0.84 + 0.16 * sin(uv.y * lines * 6.2831);
    let d = uv - vec2<f32>(0.5, 0.5);
    let vig = 1.0 - vig_str * dot(d, d) * 2.2;
    let rgb = vec3<f32>(r, g, b) * in.color.rgb * scan * max(vig, 0.15) * glow;
    return vec4<f32>(rgb, a);
}
"#;

const BUILTIN_PAPER_HOOK: &str = r#"
fn custom_fragment(in: CustomFragIn) -> vec4<f32> {
    let gscale = select(mat.shader_params.x, 42.0, abs(mat.shader_params.x) < 0.001);
    let gstr = select(mat.shader_params.y, 0.09, mat.shader_params.y < 0.0001);
    let warmth = mat.shader_params.z;
    let wrap = clamp(select(mat.shader_params.w, 0.35, mat.shader_params.w <= 0.0), 0.0, 0.8);
    let tex = textureSample(albedo_tex, mat_sampler, in.uv);
    let grain_uv = in.uv * gscale;
    let fiber = fract(sin(dot(floor(grain_uv), vec2<f32>(12.9898, 78.233))) * 43758.5453);
    let crease = abs(sin(in.world_pos.x * 3.1 + in.world_pos.z * 2.7)) * 0.04;
    let n = normalize(in.world_normal);
    let sun_dir = normalize(cam.sun_dir_int.xyz);
    let ndotl = clamp((dot(n, sun_dir) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let light = cam.ambient_ibl.rgb + cam.sun_color_flags.rgb * cam.sun_dir_int.w * ndotl;
    let paper_tint = vec3<f32>(1.0 + warmth * 0.08, 1.0, 1.0 - warmth * 0.08) * (1.0 - gstr * 0.5 + fiber * gstr - crease);
    return vec4<f32>(in.color.rgb * tex.rgb * paper_tint * light, in.color.a * tex.a);
}
"#;

type DiskStamp = (Option<SystemTime>, u64);

struct CachedShader3D {
    pipeline: Option<wgpu::RenderPipeline>,
    stamp: Option<DiskStamp>,
}

fn disk_shader_stamp(world: &EngineWorld, key: &str) -> Option<DiskStamp> {
    if world.asset_pack.is_some() || key.starts_with("builtin:") {
        return None;
    }
    let p = Path::new(key);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        world.project_root.as_ref()?.join(p)
    };
    let meta = std::fs::metadata(target).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

fn wrap_custom_shader_source(src: &str) -> String {
    if !src.contains("@vertex") && src.contains("fn custom_fragment") {
        format!("{CUSTOM_SHADER3D_PRELUDE}\n{src}\n{CUSTOM_SHADER3D_FS_ENTRY}")
    } else {
        src.to_string()
    }
}

#[derive(Default)]
pub(crate) struct Shader3DCache {
    entries: HashMap<(String, bool, bool), CachedShader3D>,
}

impl Shader3DCache {
    pub fn ensure_loaded(
        &mut self,
        device: &wgpu::Device,
        pbr_layout: &wgpu::PipelineLayout,
        world: &EngineWorld,
        shader_key: &str,
        double_sided: bool,
        transparent: bool,
    ) {
        let trimmed = shader_key.trim();
        if trimmed.is_empty() {
            return;
        }
        let cache_key = (trimmed.to_string(), double_sided, transparent);
        let stamp = disk_shader_stamp(world, trimmed);
        if let Some(cached) = self.entries.get(&cache_key)
            && (trimmed.starts_with("builtin:") || world.asset_pack.is_some() || cached.stamp == stamp)
        {
            return;
        }

        let src = match trimmed {
            "builtin:hologram" => wrap_custom_shader_source(BUILTIN_HOLOGRAM_HOOK),
            "builtin:water" => wrap_custom_shader_source(BUILTIN_WATER_HOOK),
            "builtin:crt" => wrap_custom_shader_source(BUILTIN_CRT_HOOK),
            "builtin:paper" => wrap_custom_shader_source(BUILTIN_PAPER_HOOK),
            _ => match world.read_project_string(trimmed) {
                Ok(raw) => wrap_custom_shader_source(&raw),
                Err(_) => {
                    self.entries.insert(
                        cache_key,
                        CachedShader3D {
                            pipeline: None,
                            stamp,
                        },
                    );
                    return;
                }
            },
        };

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(trimmed),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        let cull = if double_sided {
            None
        } else {
            Some(wgpu::Face::Back)
        };
        let (blend, depth_write) = if transparent {
            (Some(wgpu::BlendState::ALPHA_BLENDING), false)
        } else {
            (None, true)
        };
        let pipeline = make_pbr_pipeline(
            device,
            &module,
            pbr_layout,
            cull,
            blend,
            depth_write,
            trimmed,
        );
        let err = pollster::block_on(scope.pop());
        self.entries.insert(
            cache_key,
            CachedShader3D {
                pipeline: if err.is_some() { None } else { Some(pipeline) },
                stamp,
            },
        );
    }

    pub fn get(
        &self,
        shader_key: &str,
        double_sided: bool,
        transparent: bool,
    ) -> Option<&wgpu::RenderPipeline> {
        let trimmed = shader_key.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.entries
            .get(&(trimmed.to_string(), double_sided, transparent))
            .and_then(|c| c.pipeline.as_ref())
    }

    #[allow(dead_code)]
    pub fn invalidate(&mut self, path: &str) {
        let trimmed = path.trim();
        self.entries.retain(|(k, _, _), _| k != trimmed);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
