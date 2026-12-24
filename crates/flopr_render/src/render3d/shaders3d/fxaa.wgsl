struct FxaaUniform {
    inv_size: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> fxaa_u: FxaaUniform;

@group(0) @binding(1)
var src_tex: texture_2d<f32>;

@group(0) @binding(2)
var src_sampler: sampler;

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

fn luma_perceptual(rgb: vec3<f32>) -> f32 {
    return sqrt(max(dot(rgb, vec3<f32>(0.299, 0.587, 0.114)), 0.0));
}

const EDGE_THRESHOLD_MIN: f32 = 0.0312;
const EDGE_THRESHOLD_MAX: f32 = 0.125;
const SUBPIXEL_QUALITY: f32 = 0.75;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let inv = fxaa_u.inv_size.xy;
    let uv = in.uv;
    let rgb_m = textureSampleLevel(src_tex, src_sampler, uv, 0.0).rgb;
    let luma_m = luma_perceptual(rgb_m);
    let luma_d = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(0.0, inv.y), 0.0).rgb);
    let luma_u = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv - vec2<f32>(0.0, inv.y), 0.0).rgb);
    let luma_l = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv - vec2<f32>(inv.x, 0.0), 0.0).rgb);
    let luma_r = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(inv.x, 0.0), 0.0).rgb);

    let luma_min = min(luma_m, min(min(luma_d, luma_u), min(luma_l, luma_r)));
    let luma_max = max(luma_m, max(max(luma_d, luma_u), max(luma_l, luma_r)));
    let luma_range = luma_max - luma_min;
    if (luma_range < max(EDGE_THRESHOLD_MIN, luma_max * EDGE_THRESHOLD_MAX)) {
        return vec4<f32>(rgb_m, 1.0);
    }

    let luma_dl = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-inv.x, inv.y), 0.0).rgb);
    let luma_ur = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(inv.x, -inv.y), 0.0).rgb);
    let luma_ul = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(-inv.x, -inv.y), 0.0).rgb);
    let luma_dr = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv + vec2<f32>(inv.x, inv.y), 0.0).rgb);

    let du = luma_d + luma_u;
    let lr = luma_l + luma_r;
    let left_c = luma_dl + luma_ul;
    let down_c = luma_dl + luma_dr;
    let right_c = luma_dr + luma_ur;
    let up_c = luma_ur + luma_ul;

    let edge_h = abs(-2.0 * luma_l + left_c) + abs(-2.0 * luma_m + du) * 2.0 + abs(-2.0 * luma_r + right_c);
    let edge_v = abs(-2.0 * luma_u + up_c) + abs(-2.0 * luma_m + lr) * 2.0 + abs(-2.0 * luma_d + down_c);
    let is_horizontal = edge_h >= edge_v;

    let luma1 = select(luma_l, luma_d, is_horizontal);
    let luma2 = select(luma_r, luma_u, is_horizontal);
    let grad1 = luma1 - luma_m;
    let grad2 = luma2 - luma_m;
    let is1_steepest = abs(grad1) >= abs(grad2);
    let grad_scaled = 0.25 * max(abs(grad1), abs(grad2));

    var step_len = select(inv.x, inv.y, is_horizontal);
    var luma_local_avg = 0.0;
    if (is1_steepest) {
        step_len = -step_len;
        luma_local_avg = 0.5 * (luma1 + luma_m);
    } else {
        luma_local_avg = 0.5 * (luma2 + luma_m);
    }

    var cur_uv = uv;
    if (is_horizontal) {
        cur_uv.y = cur_uv.y + step_len * 0.5;
    } else {
        cur_uv.x = cur_uv.x + step_len * 0.5;
    }

    let offset = select(vec2<f32>(0.0, inv.y), vec2<f32>(inv.x, 0.0), is_horizontal);
    var uv1 = cur_uv - offset;
    var uv2 = cur_uv + offset;
    var end1 = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv1, 0.0).rgb) - luma_local_avg;
    var end2 = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv2, 0.0).rgb) - luma_local_avg;
    var reached1 = abs(end1) >= grad_scaled;
    var reached2 = abs(end2) >= grad_scaled;
    var reached_both = reached1 && reached2;

    if (!reached1) { uv1 = uv1 - offset; }
    if (!reached2) { uv2 = uv2 + offset; }

    if (!reached_both) {
        for (var i = 2; i < 12; i = i + 1) {
            var q = 1.0;
            if (i >= 6 && i < 10) { q = 2.0; }
            else if (i == 10) { q = 4.0; }
            else if (i == 11) { q = 8.0; }
            if (!reached1) {
                end1 = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv1, 0.0).rgb) - luma_local_avg;
            }
            if (!reached2) {
                end2 = luma_perceptual(textureSampleLevel(src_tex, src_sampler, uv2, 0.0).rgb) - luma_local_avg;
            }
            reached1 = abs(end1) >= grad_scaled;
            reached2 = abs(end2) >= grad_scaled;
            reached_both = reached1 && reached2;
            if (!reached1) { uv1 = uv1 - offset * q; }
            if (!reached2) { uv2 = uv2 + offset * q; }
            if (reached_both) { break; }
        }
    }

    let dist1 = select(uv.y - uv1.y, uv.x - uv1.x, is_horizontal);
    let dist2 = select(uv2.y - uv.y, uv2.x - uv.x, is_horizontal);
    let is_dir1 = dist1 < dist2;
    let dist_final = min(dist1, dist2);
    let edge_thick = max(dist1 + dist2, 1e-6);
    let pixel_offset = -dist_final / edge_thick + 0.5;
    let is_luma_m_smaller = luma_m < luma_local_avg;
    let correct_var = (select(end2, end1, is_dir1) < 0.0) != is_luma_m_smaller;
    var final_offset = select(0.0, pixel_offset, correct_var);

    let luma_avg = (1.0 / 12.0) * (2.0 * (du + lr) + left_c + right_c);
    let sub1 = clamp(abs(luma_avg - luma_m) / max(luma_range, 1e-6), 0.0, 1.0);
    let sub2 = (-2.0 * sub1 + 3.0) * sub1 * sub1;
    let sub_off = sub2 * sub2 * SUBPIXEL_QUALITY;
    final_offset = max(final_offset, sub_off);

    var final_uv = uv;
    if (is_horizontal) {
        final_uv.y = final_uv.y + final_offset * step_len;
    } else {
        final_uv.x = final_uv.x + final_offset * step_len;
    }
    let out_rgb = textureSampleLevel(src_tex, src_sampler, clamp(final_uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    return vec4<f32>(out_rgb, 1.0);
}
