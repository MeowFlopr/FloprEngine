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

@group(0) @binding(9)
var env_hdri_tex: texture_2d<f32>;

@group(0) @binding(10)
var env_hdri_sampler: sampler;

const SKY_PI: f32 = 3.14159265359;

fn dir_to_equirect_uv(dir: vec3<f32>, rot_rad: f32) -> vec2<f32> {
    let c = cos(rot_rad);
    let s = sin(rot_rad);
    let d = normalize(vec3<f32>(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c));
    let u = atan2(d.z, d.x) / (2.0 * SKY_PI) + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) / SKY_PI;
    return vec2<f32>(u, v);
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

fn sky_hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    return fract(dot(q, q + 45.32));
}

fn sky_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = sky_hash2(i);
    let b = sky_hash2(i + vec2<f32>(1.0, 0.0));
    let c = sky_hash2(i + vec2<f32>(0.0, 1.0));
    let d = sky_hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn cloud_fbm(p: vec2<f32>) -> f32 {
    var acc = 0.0;
    var amp = 0.5;
    var q = p;
    for (var i = 0u; i < 4u; i = i + 1u) {
        acc = acc + amp * sky_noise2(q);
        q = q * 2.03 + vec2<f32>(17.1, 31.7);
        amp = amp * 0.5;
    }
    return acc;
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 1.0, 1.0);
    out.ndc = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let near_p = cam.inv_view_proj * vec4<f32>(in.ndc, 0.0, 1.0);
    let far_p = cam.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let near_w = near_p.xyz / max(near_p.w, 0.0001);
    let far_w = far_p.xyz / max(far_p.w, 0.0001);
    let dir = normalize(far_w - near_w);

    let mode = u32(cam.sky_top.w + 0.5);
    if (mode == 2u) {
        return vec4<f32>(cam.sky_horizon.rgb, 1.0);
    }
    if (mode == 3u && cam.hdri_params.x > 0.5) {
        let uv = dir_to_equirect_uv(dir, cam.hdri_params.y);
        let hdri = textureSampleLevel(env_hdri_tex, env_hdri_sampler, uv, 0.0).rgb;
        return vec4<f32>(hdri, 1.0);
    }

    let y = dir.y;
    var col = cam.sky_horizon.rgb;
    if (y >= 0.0) {
        col = mix(cam.sky_horizon.rgb, cam.sky_top.rgb, pow(y, 0.55));
    } else {
        col = mix(cam.sky_horizon.rgb, cam.sky_ground.rgb, pow(-y, 0.7));
    }

    let sun_dir = normalize(cam.sun_dir_int.xyz);
    let sun_active = mode == 0u && cam.sun_dir_int.w > 0.001;
    let cos_s = max(dot(dir, sun_dir), 0.0);

    if (mode == 0u) {
        let haze_amt = clamp(cam.sky_atmosphere.z, 0.0, 1.0);
        if (haze_amt > 0.001) {
            let haze_band = exp(-abs(y) * 5.2);
            let warm_sun = mix(vec3<f32>(0.92, 0.96, 1.0), cam.sun_color_flags.rgb, 0.45);
            let haze_col = mix(cam.sky_horizon.rgb, warm_sun, pow(cos_s, 3.0) * 0.45 + 0.15);
            col = mix(col, haze_col, haze_band * haze_amt * 0.65);
        }
    }

    var sun_transmittance = 1.0;
    if (mode == 0u && cam.sky_atmosphere.x > 0.01 && y > 0.015) {
        let cov = clamp(cam.sky_atmosphere.x, 0.0, 1.0);
        let t = cam.fog_end_exposure.w * cam.sky_atmosphere.y;
        let cloud_uv = dir.xz / (y + 0.22) * 1.15 + vec2<f32>(t, t * 0.38);
        let n = cloud_fbm(cloud_uv);
        let thresh = mix(0.76, 0.26, cov);
        let horizon_fade = smoothstep(0.015, 0.20, y);
        let density = smoothstep(thresh, thresh + 0.24, n) * horizon_fade * 0.92;
        if (density > 0.001) {
            let sun_off = normalize(vec2<f32>(sun_dir.x, sun_dir.z) + vec2<f32>(0.0001, 0.0));
            let n_lit = cloud_fbm(cloud_uv + sun_off * 0.09);
            let lit_term = clamp(0.58 + (n - n_lit) * 3.0 + pow(cos_s, 4.0) * 0.35, 0.0, 1.0);
            let cloud_dark = mix(cam.sky_horizon.rgb * 0.68, vec3<f32>(0.42, 0.48, 0.58), 0.45);
            let cloud_light = mix(vec3<f32>(0.98, 0.97, 0.95), cam.sun_color_flags.rgb * 1.15, 0.35);
            let cloud_col = mix(cloud_dark, cloud_light, lit_term);
            col = mix(col, cloud_col, density);
            sun_transmittance = 1.0 - density * 0.78;
        }
    }

    if (sun_active) {
        let halo = pow(cos_s, 12.0) * 0.25 + pow(cos_s, 128.0) * 0.85;
        let disc = smoothstep(0.9992, 0.9997, cos_s) * 4.5;
        col = col + cam.sun_color_flags.rgb * (halo + disc * sun_transmittance) * min(cam.sun_dir_int.w, 3.0);
    }

    if (cam.sky_horizon.w > 0.5) {
        let horizon_band = exp(-abs(y) * 9.0);
        col = mix(col, cam.fog_color_range.rgb, horizon_band * 0.55);
    }

    return vec4<f32>(col, 1.0);
}
