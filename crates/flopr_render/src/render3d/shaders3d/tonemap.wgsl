struct TonemapUniform {
    texel_size: vec2<f32>,
    bloom_intensity: f32,
    vignette: f32,
    chromatic_aberration: f32,
    exposure: f32,
    tonemap_mode: f32,
    _pad: f32,
    tint: vec4<f32>,
    grade_params: vec4<f32>,
    grade_lift: vec4<f32>,
    grade_gamma: vec4<f32>,
    grade_gain: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> params: TonemapUniform;

@group(0) @binding(1)
var hdr_tex: texture_2d<f32>;

@group(0) @binding(2)
var bloom_tex: texture_2d<f32>;

@group(0) @binding(3)
var post_sampler: sampler;

@group(0) @binding(4)
var volumetric_tex: texture_2d<f32>;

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

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn agx_tonemap(val: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772, 0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104)
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433, 1.15107367264116)
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var v = max(val, vec3<f32>(1e-6));
    v = agx_mat * v;
    v = clamp(log2(max(v, vec3<f32>(1e-6))), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = agx_default_contrast_approx(v);
    v = agx_mat_inv * v;
    return clamp(pow(max(v, vec3<f32>(0.0)), vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn pbr_neutral_tonemap(color_in: vec3<f32>) -> vec3<f32> {
    var color = max(color_in, vec3<f32>(0.0));
    let start_compression = 0.76;
    let desaturation = 0.15;
    let x = min(color.r, min(color.g, color.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    color = color - vec3<f32>(offset);
    let peak = max(color.r, max(color.g, color.b));
    if (peak < start_compression) {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color = color * (new_peak / max(peak, 1e-6));
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return clamp(mix(color, vec3<f32>(new_peak), g), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn apply_color_grading(col_in: vec3<f32>) -> vec3<f32> {
    var c = col_in;
    let temp = params.grade_params.x;
    let tint_wb = params.grade_params.y;
    if (abs(temp) > 0.0001 || abs(tint_wb) > 0.0001) {
        c.r = c.r * (1.0 + temp * 0.18 + tint_wb * 0.06);
        c.g = c.g * (1.0 - tint_wb * 0.14);
        c.b = c.b * (1.0 - temp * 0.18 + tint_wb * 0.06);
        c = max(c, vec3<f32>(0.0));
    }

    let lift = params.grade_lift.rgb;
    let gamma = max(params.grade_gamma.rgb, vec3<f32>(0.2));
    let gain = max(params.grade_gain.rgb, vec3<f32>(0.0));
    c = clamp(c * gain + lift * (1.0 - c), vec3<f32>(0.0), vec3<f32>(1.0));
    c = pow(c, vec3<f32>(1.0) / gamma);

    let contrast = params.grade_params.w;
    if (abs(contrast - 1.0) > 0.0005) {
        c = clamp((c - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let sat = max(params.grade_params.z, 0.0);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = clamp(mix(vec3<f32>(luma), c, sat), vec3<f32>(0.0), vec3<f32>(1.0));
    return c;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    var hdr = vec3<f32>(0.0);
    if (abs(params.chromatic_aberration) > 0.00001) {
        let dir = in.uv - vec2<f32>(0.5, 0.5);
        let off = dir * params.chromatic_aberration;
        hdr.r = textureSample(hdr_tex, post_sampler, clamp(in.uv + off, vec2<f32>(0.0), vec2<f32>(1.0))).r;
        hdr.g = textureSample(hdr_tex, post_sampler, in.uv).g;
        hdr.b = textureSample(hdr_tex, post_sampler, clamp(in.uv - off, vec2<f32>(0.0), vec2<f32>(1.0))).b;
    } else {
        hdr = textureSample(hdr_tex, post_sampler, in.uv).rgb;
    }

    let vol_int = params.grade_gain.w;
    if (vol_int > 0.001) {
        let vol = textureSample(volumetric_tex, post_sampler, in.uv).rgb;
        hdr = hdr + vol * vol_int;
    }

    if (params.bloom_intensity > 0.001) {
        let bloom = textureSample(bloom_tex, post_sampler, in.uv).rgb;
        hdr = hdr + bloom * params.bloom_intensity;
    }

    hdr = hdr * params.exposure;
    let mode = u32(params.tonemap_mode + 0.5);
    var mapped = hdr;
    if (mode == 0u) {
        mapped = aces_filmic(hdr);
    } else if (mode == 1u) {
        mapped = hdr / (hdr + vec3<f32>(1.0));
    } else if (mode == 3u) {
        mapped = agx_tonemap(hdr);
    } else if (mode == 4u) {
        mapped = pbr_neutral_tonemap(hdr);
    } else {
        mapped = clamp(hdr, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    mapped = apply_color_grading(mapped);

    if (params.vignette > 0.001) {
        let dist = length(in.uv - vec2<f32>(0.5, 0.5)) * 1.4142;
        let vig = 1.0 - smoothstep(0.45, 1.05, dist) * params.vignette;
        mapped = mapped * max(vig, 0.0);
    }

    if (params.tint.a > 0.001) {
        mapped = mix(mapped, mapped * params.tint.rgb, params.tint.a);
    }

    let grain_amt = params.grade_lift.w;
    if (grain_amt > 0.0005) {
        let seed_uv = in.pos.xy + vec2<f32>(params.grade_gamma.w * 17.3, params.grade_gamma.w * 9.7);
        let n = fract(sin(dot(seed_uv, vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
        let luma = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
        let weight = mix(0.6, 1.0, 1.0 - luma);
        mapped = clamp(mapped + vec3<f32>(n * grain_amt * weight), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return vec4<f32>(mapped, 1.0);
}
