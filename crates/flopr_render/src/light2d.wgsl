struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct LightVertexIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) cone: vec4<f32>,
};

struct LightVertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) cone: vec4<f32>,
};

@vertex
fn vs_main(in: LightVertexIn) -> LightVertexOut {
    var out: LightVertexOut;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    out.cone = in.cone;
    return out;
}

@fragment
fn fs_main(in: LightVertexOut) -> @location(0) vec4<f32> {
    let dist = length(in.uv);
    let atten = max(1.0 - dist, 0.0);
    let falloff = atten * atten;
    var spot = 1.0;
    if (in.cone.z > -1.5 && dist > 0.0001) {
        let dir = in.uv / dist;
        let ang = dot(dir, in.cone.xy);
        spot = smoothstep(in.cone.z, max(in.cone.w, in.cone.z + 0.001), ang);
    }
    return vec4<f32>(in.color.rgb * (in.color.a * falloff * spot), 0.0);
}
