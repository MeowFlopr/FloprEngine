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

struct Light3DGpu {
    pos_range: vec4<f32>,
    dir_kind: vec4<f32>,
    color_int: vec4<f32>,
    spot_params: vec4<f32>,
    area_right_hw: vec4<f32>,
    area_up_hh: vec4<f32>,
};

struct LightBuffer {
    count: vec4<u32>,
    items: array<Light3DGpu, 64>,
};

struct ShadowUniform {
    light_vp: array<mat4x4<f32>, 3>,
    splits: vec4<f32>,
};

struct LocalShadowUniform {
    light_vp: array<mat4x4<f32>, 32>,
    params: array<vec4<f32>, 32>,
};

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(0) @binding(1)
var<uniform> lights: LightBuffer;

@group(0) @binding(2)
var<uniform> shadow_u: ShadowUniform;

@group(0) @binding(3)
var shadow_map: texture_depth_2d_array;

@group(0) @binding(4)
var shadow_sampler: sampler_comparison;

@group(0) @binding(7)
var<uniform> local_shadow_u: LocalShadowUniform;

@group(0) @binding(8)
var local_shadow_map: texture_depth_2d_array;

@group(1) @binding(0)
var depth_tex: texture_depth_2d;

struct BlurParams {
    texel_dir: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> blur_u: BlurParams;

@group(0) @binding(1)
var blur_src: texture_2d<f32>;

@group(0) @binding(2)
var blur_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

const VOL_PI: f32 = 3.14159265359;

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn ign(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.05);
    return (1.0 - g2) / (4.0 * VOL_PI * pow(denom, 1.5));
}

fn sample_csm_point(world_pos: vec3<f32>, view_depth: f32) -> f32 {
    var cascade = 2;
    if (view_depth < shadow_u.splits.x) {
        cascade = 0;
    } else if (view_depth < shadow_u.splits.y) {
        cascade = 1;
    }
    if (view_depth > shadow_u.splits.z) {
        return 1.0;
    }
    let sc = shadow_u.light_vp[cascade] * vec4<f32>(world_pos, 1.0);
    let proj = sc.xyz / max(sc.w, 0.0001);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, cascade, proj.z - 0.002);
}

fn sample_spot_point(world_pos: vec3<f32>, layer: u32, bias: f32) -> f32 {
    let sc = local_shadow_u.light_vp[layer] * vec4<f32>(world_pos, 1.0);
    if (sc.w <= 0.0001) {
        return 0.0;
    }
    let proj = sc.xyz / sc.w;
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 || proj.z > 1.0) {
        return 0.0;
    }
    return textureSampleCompareLevel(local_shadow_map, shadow_sampler, uv, i32(layer), proj.z - bias);
}

@fragment
fn fs_volumetric(in: VsOut) -> @location(0) vec4<f32> {
    let full_dims = vec2<f32>(textureDimensions(depth_tex));
    let px = clamp(
        vec2<i32>(in.uv * full_dims),
        vec2<i32>(0),
        max(vec2<i32>(full_dims) - vec2<i32>(1), vec2<i32>(0)),
    );
    let depth_ndc = textureLoad(depth_tex, px, 0);
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let wp_h = cam.inv_view_proj * vec4<f32>(ndc, min(depth_ndc, 0.9995), 1.0);
    let hit_pos = wp_h.xyz / max(wp_h.w, 0.0001);

    let ray_vec = hit_pos - cam.camera_pos.xyz;
    let max_march = clamp(cam.fog_end_exposure.x, 24.0, 90.0);
    let ray_len = min(length(ray_vec), max_march);
    let ray_dir = ray_vec / max(length(ray_vec), 0.0001);

    let steps = clamp(u32(cam.vol_params.z + 0.5), 8u, 48u);
    let step_len = ray_len / f32(steps);
    let jitter = ign(in.pos.xy);
    let g = clamp(cam.vol_params.y, -0.85, 0.92);

    let sun_ok = cam.sun_dir_int.w > 0.001 && dot(cam.sun_dir_int.xyz, cam.sun_dir_int.xyz) > 1e-6;
    let sun_l = select(vec3<f32>(0.0, 1.0, 0.0), normalize(cam.sun_dir_int.xyz), sun_ok);
    let sun_phase = hg_phase(dot(ray_dir, sun_l), g);
    let sun_rad = cam.sun_color_flags.rgb * min(cam.sun_dir_int.w, 4.0);

    let h_falloff = max(cam.hdri_params.z, 0.0);
    let h_base = cam.hdri_params.w;
    let lcount = min(lights.count.x, 64u);

    var accum = vec3<f32>(0.0);
    for (var s = 0u; s < steps; s = s + 1u) {
        let t = (f32(s) + jitter) * step_len;
        let sample_pos = cam.camera_pos.xyz + ray_dir * t;
        let view_depth = max(-(cam.view * vec4<f32>(sample_pos, 1.0)).z, 0.1);
        var h_density = 1.0;
        if (h_falloff > 0.0001) {
            h_density = exp(-h_falloff * max(sample_pos.y - h_base, 0.0));
        }

        if (sun_ok) {
            var vis = 1.0;
            if (cam.sun_color_flags.w > 0.5) {
                vis = sample_csm_point(sample_pos, view_depth);
            }
            accum = accum + sun_rad * (vis * sun_phase * h_density * step_len * 0.055);
        }

        for (var i = 0u; i < lcount; i = i + 1u) {
            let lgt = lights.items[i];
            let vol_w = lgt.spot_params.w;
            if (vol_w <= 0.001) {
                continue;
            }
            let kind = u32(lgt.dir_kind.w + 0.5);
            if (kind != 1u && kind != 2u) {
                continue;
            }
            let to_l = lgt.pos_range.xyz - sample_pos;
            let dist = length(to_l);
            let range = max(lgt.pos_range.w, 0.01);
            if (dist >= range) {
                continue;
            }
            let ld = to_l / max(dist, 0.0001);
            let ratio = clamp(dist / range, 0.0, 1.0);
            let falloff = pow(1.0 - ratio * ratio, 2.0) / max(dist * dist + 1.0, 1.0);
            var spot_att = 1.0;
            var vis = 1.0;
            if (kind == 2u) {
                let cos_ang = dot(-ld, normalize(lgt.dir_kind.xyz));
                let inner_c = lgt.color_int.w;
                let outer_c = lgt.spot_params.x;
                spot_att = clamp((cos_ang - outer_c) / max(inner_c - outer_c, 1e-6), 0.0, 1.0);
                if (spot_att <= 0.001) {
                    continue;
                }
                if (lgt.spot_params.y >= 0.0) {
                    vis = sample_spot_point(sample_pos, u32(lgt.spot_params.y + 0.5), lgt.spot_params.z);
                }
            } else if (lgt.spot_params.y >= 0.0) {
                let d = sample_pos - lgt.pos_range.xyz;
                let ad = abs(d);
                var face = 0u;
                if (ad.x >= ad.y && ad.x >= ad.z) {
                    face = select(1u, 0u, d.x >= 0.0);
                } else if (ad.y >= ad.x && ad.y >= ad.z) {
                    face = select(3u, 2u, d.y >= 0.0);
                } else {
                    face = select(5u, 4u, d.z >= 0.0);
                }
                vis = sample_spot_point(sample_pos, u32(lgt.spot_params.y + 0.5) + face, lgt.spot_params.z);
            }
            let phase = hg_phase(dot(ray_dir, ld), g);
            let kind_scale = select(0.28, 0.45, kind == 2u);
            accum = accum + lgt.color_int.rgb * (falloff * spot_att * vis * phase * vol_w * h_density * step_len * kind_scale);
        }
    }

    return vec4<f32>(min(accum, vec3<f32>(6.0)), 1.0);
}

@fragment
fn fs_blur(in: VsOut) -> @location(0) vec4<f32> {
    let d = blur_u.texel_dir.xy;
    let c0 = textureSampleLevel(blur_src, blur_sampler, in.uv - d * 2.0, 0.0).rgb * 0.12;
    let c1 = textureSampleLevel(blur_src, blur_sampler, in.uv - d, 0.0).rgb * 0.22;
    let c2 = textureSampleLevel(blur_src, blur_sampler, in.uv, 0.0).rgb * 0.32;
    let c3 = textureSampleLevel(blur_src, blur_sampler, in.uv + d, 0.0).rgb * 0.22;
    let c4 = textureSampleLevel(blur_src, blur_sampler, in.uv + d * 2.0, 0.0).rgb * 0.12;
    return vec4<f32>(c0 + c1 + c2 + c3 + c4, 1.0);
}
