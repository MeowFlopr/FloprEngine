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
    @location(0) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) lit: f32,
    @location(3) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.color = in.color;
    out.lit = in.lit;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(diffuse_tex, diffuse_sampler, in.uv);
    let base = tex_color * in.color;
    if (base.a < 0.004) {
        discard;
    }
    if (in.lit < 0.5) {
        return base;
    }
    let n = normalize(in.normal);
    let l = normalize(-camera.light_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let lighting = camera.ambient.xyz + vec3<f32>(0.85, 0.84, 0.80) * ndotl;
    return vec4<f32>(base.rgb * lighting, base.a);
}
