// Apple-style Liquid Glass & Dual Kawase blur shaders.
// INVARIANT: Inputs from sRGB textures are hardware-decoded to linear RGB; CPU uniforms
// pass linear RGB values. Outputs go directly to sRGB targets (or apply linear->sRGB when
// `output_srgb > 0.5` for non-sRGB fallback surfaces).

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_fullscreen(@builtin(vertex_index) idx: u32) -> VsOut {
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

struct BackdropUniform {
    shell_rgb: vec4<f32>,
    accent_rgb: vec4<f32>,
    cool_rgb: vec4<f32>,
    pointer_uv: vec4<f32>, // xy = pointer uv, z = time, w = output_srgb
}

@group(0) @binding(0) var<uniform> bd: BackdropUniform;

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn eval_aurora(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let p = uv - 0.5;
    let drift = t * 0.14;
    let w1 = sin(uv.x * 4.2 + drift + cos(uv.y * 3.1 - drift * 0.7) * 1.15);
    let w2 = cos(uv.y * 3.6 - drift * 0.8 + sin(uv.x * 2.8 + drift * 0.6) * 1.25);

    let fold_a = uv.y - (0.34 + 0.18 * sin(uv.x * 3.8 + drift * 0.9) + 0.12 * cos(uv.x * 1.9 - drift * 0.5));
    let ribbon_a = exp(-12.0 * fold_a * fold_a);
    let fold_b = uv.y - (0.68 + 0.16 * cos(uv.x * 3.1 - drift * 0.65) + 0.08 * w1);
    let ribbon_b = exp(-16.0 * fold_b * fold_b);

    let orb_a = vec2<f32>(0.18 + 0.07 * sin(drift * 0.8), 0.22 + 0.06 * cos(drift * 0.6));
    let orb_b = vec2<f32>(0.84 + 0.06 * cos(drift * 0.7), 0.78 + 0.07 * sin(drift * 0.5));
    let orb_c = vec2<f32>(0.52 + 0.10 * sin(drift * 0.4), 0.48 + 0.09 * w2 * 0.35);

    let pool_a = exp(-3.4 * dot(uv - orb_a, uv - orb_a));
    let pool_b = exp(-3.8 * dot(uv - orb_b, uv - orb_b));
    let pool_c = exp(-5.2 * dot(uv - orb_c, uv - orb_c));

    let warm_tint = mix(bd.accent_rgb.rgb, vec3<f32>(0.24, 0.72, 0.96), 0.32);
    let violet = mix(bd.cool_rgb.rgb, vec3<f32>(0.42, 0.25, 0.88), 0.45);

    var col = bd.shell_rgb.rgb * (0.92 + 0.16 * (1.0 - dot(p, p) * 1.2));
    col = mix(col, bd.accent_rgb.rgb, clamp(pool_a * 0.30 + ribbon_a * 0.16, 0.0, 0.55));
    col = mix(col, violet, clamp(pool_b * 0.34 + ribbon_b * 0.14, 0.0, 0.58));
    col += warm_tint * (pool_c * 0.09 + ribbon_a * ribbon_b * 0.06);

    if bd.pointer_uv.x >= 0.0 {
        let dp = uv - bd.pointer_uv.xy;
        let cursor_glow = exp(-18.0 * dot(dp, dp));
        col += bd.accent_rgb.rgb * (cursor_glow * 0.085);
    }

    return max(col, vec3<f32>(0.0));
}

@fragment
fn fs_backdrop(in: VsOut) -> @location(0) vec4<f32> {
    var col = eval_aurora(in.uv, bd.pointer_uv.z);
    let dither = (hash12(in.pos.xy) - 0.5) / 255.0;
    col = max(col + dither, vec3<f32>(0.0));
    if bd.pointer_uv.w > 0.5 {
        col = linear_to_srgb(col);
    }
    return vec4<f32>(col, 1.0);
}

struct BlurUniform {
    texel_offset: vec4<f32>, // xy = texel_size, z = offset, w = unused
}

@group(0) @binding(0) var blur_tex: texture_2d<f32>;
@group(0) @binding(1) var blur_samp: sampler;
@group(0) @binding(2) var<uniform> blur_u: BlurUniform;

@fragment
fn fs_kawase_down(in: VsOut) -> @location(0) vec4<f32> {
    let hp = blur_u.texel_offset.xy * blur_u.texel_offset.z;
    var sum = textureSample(blur_tex, blur_samp, in.uv) * 4.0;
    sum += textureSample(blur_tex, blur_samp, in.uv - hp);
    sum += textureSample(blur_tex, blur_samp, in.uv + hp);
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(hp.x, -hp.y));
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(-hp.x, hp.y));
    return sum * 0.125;
}

@fragment
fn fs_kawase_up(in: VsOut) -> @location(0) vec4<f32> {
    let hp = blur_u.texel_offset.xy * blur_u.texel_offset.z;
    var sum = textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(-hp.x * 2.0, 0.0));
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(-hp.x, hp.y)) * 2.0;
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(0.0, hp.y * 2.0));
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(hp.x, hp.y)) * 2.0;
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(hp.x * 2.0, 0.0));
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(hp.x, -hp.y)) * 2.0;
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(0.0, -hp.y * 2.0));
    sum += textureSample(blur_tex, blur_samp, in.uv + vec2<f32>(-hp.x, -hp.y)) * 2.0;
    return sum / 12.0;
}

struct GlassUniform {
    rect_px: vec4<f32>,        // x, y, w, h in physical pixels
    source_rect_px: vec4<f32>, // x, y, w, h in physical pixels
    pointer_px: vec4<f32>,     // x, y, weight, time
    tint_rgba: vec4<f32>,      // linear rgb + tint alpha
    accent_rgb: vec4<f32>,     // linear rgb + radius_px in w
    shell_rgb: vec4<f32>,      // linear rgb + source_mode (0=backdrop, 1=viewport, 2=preview) in w
    params: vec4<f32>,         // x=refraction_px, y=dispersion, z=blur_mix, w=output_srgb
}

@group(0) @binding(0) var<uniform> gu: GlassUniform;
@group(1) @binding(0) var src_sharp: texture_2d<f32>;
@group(1) @binding(1) var src_blur: texture_2d<f32>;
@group(1) @binding(2) var src_samp: sampler;

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

fn sd_round_box_normal(p: vec2<f32>, b: vec2<f32>, r: f32) -> vec2<f32> {
    let eps = 0.75;
    let dx = sd_round_box(p + vec2<f32>(eps, 0.0), b, r) - sd_round_box(p - vec2<f32>(eps, 0.0), b, r);
    let dy = sd_round_box(p + vec2<f32>(0.0, eps), b, r) - sd_round_box(p - vec2<f32>(0.0, eps), b, r);
    let g = vec2<f32>(dx, dy);
    let len_sq = dot(g, g);
    if len_sq < 1e-6 {
        return vec2<f32>(0.0, -1.0);
    }
    return g * inverseSqrt(len_sq);
}

fn boost_vibrancy(rgb: vec3<f32>, amount: f32) -> vec3<f32> {
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(mix(vec3<f32>(luma), rgb, amount), vec3<f32>(0.0));
}

fn eval_preview_aurora(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let bend = uv.y - 0.30 - 0.36 * uv.x + 0.22 * sin(uv.x * 5.2 + t * 0.4);
    let fold = exp(-20.0 * bend * bend);
    let cyan = exp(-4.0 * dot(uv - vec2<f32>(0.12, 0.14), uv - vec2<f32>(0.12, 0.14)));
    let violet = exp(-5.0 * dot(uv - vec2<f32>(0.92, 0.84), uv - vec2<f32>(0.92, 0.84)));
    let cool = mix(gu.accent_rgb.rgb, vec3<f32>(0.16, 0.22, 0.68), 0.72);
    var col = mix(gu.shell_rgb.rgb, cool, violet * 0.45);
    col = mix(col, gu.accent_rgb.rgb, clamp(cyan * 0.30 + fold * 0.18, 0.0, 0.65));
    return col;
}

fn sample_glass_bg(uv: vec2<f32>, blur_weight: f32) -> vec3<f32> {
    let clamped = clamp(uv, vec2<f32>(0.002), vec2<f32>(0.998));
    if gu.shell_rgb.w > 1.5 {
        let sharp = eval_preview_aurora(clamped, gu.pointer_px.w);
        let soft = eval_preview_aurora(mix(clamped, vec2<f32>(0.5), 0.06), gu.pointer_px.w);
        return mix(sharp, soft, blur_weight);
    }
    let sharp = textureSampleLevel(src_sharp, src_samp, clamped, 0.0).rgb;
    let soft = textureSampleLevel(src_blur, src_samp, clamped, 0.0).rgb;
    return mix(sharp, soft, blur_weight);
}

fn sample_adaptive_luma(rect_origin: vec2<f32>, rect_size: vec2<f32>, src_origin: vec2<f32>, src_size: vec2<f32>) -> f32 {
    let center_uv = (rect_origin + rect_size * 0.5 - src_origin) / src_size;
    let half_span = (rect_size * 0.35) / src_size;
    let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
    let c0 = dot(sample_glass_bg(center_uv, 1.0), luma_w);
    let c1 = dot(sample_glass_bg(center_uv + vec2<f32>(-half_span.x, -half_span.y), 1.0), luma_w);
    let c2 = dot(sample_glass_bg(center_uv + vec2<f32>(half_span.x, -half_span.y), 1.0), luma_w);
    let c3 = dot(sample_glass_bg(center_uv + vec2<f32>(-half_span.x, half_span.y), 1.0), luma_w);
    let c4 = dot(sample_glass_bg(center_uv + vec2<f32>(half_span.x, half_span.y), 1.0), luma_w);
    return (c0 * 2.0 + c1 + c2 + c3 + c4) / 6.0;
}

@fragment
fn fs_glass_surface(in: VsOut) -> @location(0) vec4<f32> {
    let half_size = gu.rect_px.zw * 0.5;
    let radius = min(gu.accent_rgb.w, min(half_size.x, half_size.y));
    let center = gu.rect_px.xy + half_size;
    let p = in.pos.xy - center;

    let d = sd_round_box(p, half_size, radius);
    let shape_alpha = smoothstep(0.75, -0.75, d);
    if shape_alpha <= 0.001 {
        discard;
    }

    let n = sd_round_box_normal(p, half_size, radius);

    // Dual-zone Snell lensing (IOR 1.45): steep refractive bezel transitioning to subtle dome center.
    let ior = 1.45;
    let bevel = clamp(max(radius * 0.90, 14.0), 10.0, 32.0);
    let t = clamp(-d / bevel, 0.0, 1.0);
    let one_minus_t = 1.0 - t;
    let rim_zone = pow(one_minus_t, 1.65);
    let dome_zone = 1.0 - smoothstep(0.0, 1.0, length(p / max(half_size, vec2<f32>(1.0))));
    let eta = 1.0 / ior;
    let lens_slope = (one_minus_t / sqrt(max(1.0 - one_minus_t * one_minus_t, 0.04))) * 0.58;
    let normal_3d = normalize(vec3<f32>(n * lens_slope, 1.0));
    let refract_xy = refract(vec3<f32>(0.0, 0.0, -1.0), normal_3d, eta).xy;

    let src_size = max(gu.source_rect_px.zw, vec2<f32>(1.0));
    let base_uv = (in.pos.xy - gu.source_rect_px.xy) / src_size;

    let center_zoom = (base_uv - ((center - gu.source_rect_px.xy) / src_size)) * (-0.028 * dome_zone);
    let edge_bend = (refract_xy * gu.params.x * 1.35 * rim_zone - n * (gu.params.x * 0.35 * rim_zone)) / src_size;
    let disp_uv = edge_bend + center_zoom * t;

    let blur_w = clamp(gu.params.z * (0.20 + 0.80 * smoothstep(0.0, 0.82, t)), 0.0, 1.0);

    let disp_scale = gu.params.y * pow(one_minus_t, 1.45);
    let uv_r = base_uv + disp_uv * (1.0 + disp_scale);
    let uv_g = base_uv + disp_uv;
    let uv_b = base_uv + disp_uv * (1.0 - disp_scale);

    var refracted = vec3<f32>(
        sample_glass_bg(uv_r, blur_w).r,
        sample_glass_bg(uv_g, blur_w).g,
        sample_glass_bg(uv_b, blur_w).b,
    );

    refracted = boost_vibrancy(refracted, 1.26);

    // Adaptive backdrop luminance sampling ensures crisp legibility over bright 3D skies and dark interiors.
    let regional_luma = sample_adaptive_luma(gu.rect_px.xy, gu.rect_px.zw, gu.source_rect_px.xy, src_size);
    let local_luma = dot(refracted, vec3<f32>(0.2126, 0.7152, 0.0722));
    let bg_luma = max(regional_luma, local_luma);
    let tint_cushion = smoothstep(0.18, 0.78, bg_luma) * 0.28;
    let tint_alpha = clamp(gu.tint_rgba.a + tint_cushion, 0.0, 0.80);
    let adapted_tint = mix(gu.tint_rgba.rgb, vec3<f32>(0.025, 0.030, 0.042), tint_cushion * 0.65);
    var glass = mix(refracted, adapted_tint, tint_alpha);

    let fresnel = pow(1.0 - clamp(normal_3d.z, 0.0, 1.0), 2.3);
    let light_top_left = normalize(vec3<f32>(-0.48, -0.78, 0.40));
    let light_bot_right = normalize(vec3<f32>(0.48, 0.78, 0.34));
    let key_spec = pow(max(dot(normal_3d, light_top_left), 0.0), 5.0);
    let bounce_spec = pow(max(dot(normal_3d, light_bot_right), 0.0), 7.0);

    var pointer_spec = 0.0;
    if gu.pointer_px.z > 0.005 {
        let dp = gu.pointer_px.xy - in.pos.xy;
        let dist_sq = dot(dp, dp);
        let dir = dp * inverseSqrt(max(dist_sq, 1.0));
        let align = pow(max(0.5 + 0.5 * dot(n, dir), 0.0), 2.2);
        pointer_spec = gu.pointer_px.z * exp(-dist_sq / 14000.0) * align;
    }

    let rim_band = smoothstep(-2.4, -0.3, d) * smoothstep(0.6, -0.45, d);
    let directional_rim = pow(max(-0.42 * n.x - 0.90 * n.y, 0.0), 2.0);
    let opposite_rim = pow(max(0.42 * n.x + 0.90 * n.y, 0.0), 2.4);
    let luma_rim_boost = 1.0 + smoothstep(0.35, 0.85, regional_luma) * 0.35;

    let specular_col = mix(vec3<f32>(1.0), gu.accent_rgb.rgb, 0.16 + 0.24 * pointer_spec);
    let rim_strength = rim_band * luma_rim_boost * (0.16 + 0.62 * directional_rim + 0.24 * opposite_rim + 0.42 * pointer_spec);
    let body_sheen = (fresnel * 0.22 + key_spec * 0.12 + bounce_spec * 0.05) * (0.35 + 0.65 * one_minus_t);
    glass += specular_col * (rim_strength + body_sheen);

    let bottom_shadow = smoothstep(0.0, 1.0, n.y) * smoothstep(-10.0, 0.0, d) * 0.08;
    glass *= (1.0 - bottom_shadow);

    let dither = (hash12(in.pos.xy) - 0.5) / 255.0;
    glass = max(glass + dither, vec3<f32>(0.0));
    if gu.params.w > 0.5 {
        glass = linear_to_srgb(glass);
    }

    return vec4<f32>(glass, shape_alpha);
}
