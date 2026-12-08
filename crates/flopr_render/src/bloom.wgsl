struct BloomUniform {
    texel_size: vec2<f32>,
    threshold: f32,
    _pad: f32,
};

@group(0) @binding(0)
var<uniform> bloom: BloomUniform;

@group(0) @binding(1)
var src_tex: texture_2d<f32>;

@group(0) @binding(2)
var bloom_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn bright_sample(uv: vec2<f32>) -> vec3<f32> {
    let c = textureSample(src_tex, bloom_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let lum = max(c.r, max(c.g, c.b));
    let knee = max(bloom.threshold * 0.5, 0.05);
    let soft = clamp(lum - bloom.threshold + knee, 0.0, 2.0 * knee);
    let contrib = max(lum - bloom.threshold, (soft * soft) / max(4.0 * knee, 0.0001));
    let scale = contrib / max(lum, 0.0001);
    return c * max(scale, 0.0);
}

@fragment
fn fs_bright_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let t = bloom.texel_size;
    let c0 = bright_sample(in.uv);
    let c1 = bright_sample(in.uv + vec2<f32>(-t.x, -t.y));
    let c2 = bright_sample(in.uv + vec2<f32>(t.x, -t.y));
    let c3 = bright_sample(in.uv + vec2<f32>(-t.x, t.y));
    let c4 = bright_sample(in.uv + vec2<f32>(t.x, t.y));
    let avg = c0 * 0.4 + (c1 + c2 + c3 + c4) * 0.15;
    return vec4<f32>(avg, 1.0);
}

@fragment
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let t = bloom.texel_size;
    let c0 = textureSample(src_tex, bloom_sampler, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c1 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(-t.x, -t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c2 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(t.x, -t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c3 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(-t.x, t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c4 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(t.x, t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let avg = c0 * 0.5 + (c1 + c2 + c3 + c4) * 0.125;
    return vec4<f32>(avg, 1.0);
}

@fragment
fn fs_upsample(in: VsOut) -> @location(0) vec4<f32> {
    let t = bloom.texel_size;
    let c0 = textureSample(src_tex, bloom_sampler, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb * 4.0;
    let c1 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(-t.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * 2.0;
    let c2 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(t.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * 2.0;
    let c3 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(0.0, -t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * 2.0;
    let c4 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(0.0, t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * 2.0;
    let c5 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(-t.x, -t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c6 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(t.x, -t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c7 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(-t.x, t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let c8 = textureSample(src_tex, bloom_sampler, clamp(in.uv + vec2<f32>(t.x, t.y), vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
    let sum = (c0 + c1 + c2 + c3 + c4 + c5 + c6 + c7 + c8) * (1.0 / 16.0);
    return vec4<f32>(sum, 1.0);
}
