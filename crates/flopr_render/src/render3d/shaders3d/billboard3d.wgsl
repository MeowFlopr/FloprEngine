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

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(1) @binding(0)
var bb_tex: texture_2d<f32>;

@group(1) @binding(1)
var bb_sampler: sampler;

struct BillboardVertex {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_main(in: BillboardVertex) -> VsOut {
    var out: VsOut;
    out.clip_pos = cam.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(bb_tex, bb_sampler, in.uv);
    let c = tex * in.color;
    if (c.a < 0.004) {
        discard;
    }
    return c;
}
