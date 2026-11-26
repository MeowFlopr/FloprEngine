struct PostUniform {
    texel_size: vec2<f32>,
    bloom_intensity: f32,
    bloom_threshold: f32,
    vignette: f32,
    chromatic_aberration: f32,
    use_lightmap: f32,
    _pad: f32,
    tint: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> pp: PostUniform;

@group(0) @binding(1)
var scene_tex: texture_2d<f32>;

@group(0) @binding(2)
var lightmap_tex: texture_2d<f32>;

@group(0) @binding(3)
var pp_sampler: sampler;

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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    var color = textureSample(scene_tex, pp_sampler, uv);

    if (abs(pp.chromatic_aberration) > 0.00001) {
        let off = (uv - vec2<f32>(0.5, 0.5)) * pp.chromatic_aberration;
        let r = textureSample(scene_tex, pp_sampler, clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0))).r;
        let b = textureSample(scene_tex, pp_sampler, clamp(uv - off, vec2<f32>(0.0), vec2<f32>(1.0))).b;
        color = vec4<f32>(r, color.g, b, color.a);
    }

    if (pp.use_lightmap > 0.5) {
        let lm = textureSample(lightmap_tex, pp_sampler, uv).rgb;
        color = vec4<f32>(color.rgb * lm, color.a);
    }

    if (pp.bloom_intensity > 0.001) {
        let step_uv = pp.texel_size * 2.5;
        var bloom = vec3<f32>(0.0);
        let offsets = array<vec2<f32>, 4>(
            vec2<f32>(step_uv.x, 0.0),
            vec2<f32>(-step_uv.x, 0.0),
            vec2<f32>(0.0, step_uv.y),
            vec2<f32>(0.0, -step_uv.y),
        );
        for (var i = 0; i < 4; i = i + 1) {
            let s = textureSample(scene_tex, pp_sampler, clamp(uv + offsets[i], vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
            let lum = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
            if (lum > pp.bloom_threshold) {
                bloom = bloom + s * (lum - pp.bloom_threshold);
            }
        }
        color = vec4<f32>(color.rgb + bloom * (0.25 * pp.bloom_intensity), color.a);
    }

    if (pp.vignette > 0.001) {
        let d = distance(uv, vec2<f32>(0.5, 0.5)) * 1.4142135;
        let v = clamp(1.0 - d * d * pp.vignette, 0.0, 1.0);
        color = vec4<f32>(color.rgb * v, color.a);
    }

    if (pp.tint.a > 0.001) {
        color = vec4<f32>(mix(color.rgb, color.rgb * pp.tint.rgb, pp.tint.a), color.a);
    }

    return color;
}
