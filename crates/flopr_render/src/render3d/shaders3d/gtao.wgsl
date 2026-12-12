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
var depth_tex: texture_depth_2d;

@group(1) @binding(1)
var src_ao_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    var out: VsOut;
    out.clip_pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

const TAU: f32 = 6.28318530718;

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn load_depth(coord: vec2<i32>, dims: vec2<i32>) -> f32 {
    let c = clamp(coord, vec2<i32>(0), dims - vec2<i32>(1));
    return textureLoad(depth_tex, c, 0);
}

fn world_pos_from_coord(coord: vec2<i32>, dims: vec2<i32>) -> vec3<f32> {
    let d = load_depth(coord, dims);
    let uv = (vec2<f32>(coord) + vec2<f32>(0.5)) / vec2<f32>(dims);
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let wp = cam.inv_view_proj * ndc;
    return wp.xyz / select(0.0001, wp.w, abs(wp.w) > 0.0001);
}

fn reconstruct_world_normal(coord: vec2<i32>, dims: vec2<i32>, wp_c: vec3<f32>) -> vec3<f32> {
    let wp_l = world_pos_from_coord(coord + vec2<i32>(-1, 0), dims);
    let wp_r = world_pos_from_coord(coord + vec2<i32>(1, 0), dims);
    let wp_u = world_pos_from_coord(coord + vec2<i32>(0, -1), dims);
    let wp_d = world_pos_from_coord(coord + vec2<i32>(0, 1), dims);

    let dl = length(wp_l - wp_c);
    let dr = length(wp_r - wp_c);
    let du = length(wp_u - wp_c);
    let dd = length(wp_d - wp_c);

    let dx = select(wp_c - wp_l, wp_r - wp_c, dr < dl);
    let dy = select(wp_d - wp_c, wp_c - wp_u, du < dd);
    var n = normalize(cross(dx, dy));
    let to_cam = cam.camera_pos.xyz - wp_c;
    if (dot(n, to_cam) < 0.0) {
        n = -n;
    }
    if (dot(n, n) < 0.5) {
        return normalize(to_cam);
    }
    return n;
}

@fragment
fn fs_gtao(in: VsOut) -> @location(0) vec4<f32> {
    let full_dims = vec2<i32>(textureDimensions(depth_tex));
    let center = clamp(
        vec2<i32>(in.uv * vec2<f32>(full_dims)),
        vec2<i32>(0),
        full_dims - vec2<i32>(1),
    );
    let d_c = load_depth(center, full_dims);
    if (d_c >= 0.99998) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }

    let wp_c = world_pos_from_coord(center, full_dims);
    let to_cam = cam.camera_pos.xyz - wp_c;
    let cam_dist = max(length(to_cam), 0.1);
    let n = reconstruct_world_normal(center, full_dims, wp_c);
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.y) < 0.9);
    let t = normalize(cross(up, n));
    let b = cross(n, t);

    let radius = clamp(cam_dist * 0.16, 0.06, 0.65);
    let bias = clamp(cam_dist * 0.0025, 0.002, 0.015);
    let noise_a = ign(in.clip_pos.xy) * TAU;
    let noise_r = ign(in.clip_pos.xy + vec2<f32>(17.3, 41.7));

    var occ = 0.0;
    let dirs = 8u;
    let steps = 3u;
    for (var di = 0u; di < dirs; di = di + 1u) {
        let ang = noise_a + (f32(di) / f32(dirs)) * TAU;
        let dir_t = cos(ang) * t + sin(ang) * b;
        var h_max = 0.0;
        for (var si = 0u; si < steps; si = si + 1u) {
            let frac = (f32(si) + 0.30 + 0.55 * noise_r) / f32(steps);
            let sample_w = wp_c + dir_t * (radius * frac) + n * bias;
            let clip = cam.view_proj * vec4<f32>(sample_w, 1.0);
            if (clip.w <= 0.0001) {
                continue;
            }
            let s_uv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
            if (s_uv.x < 0.0 || s_uv.x > 1.0 || s_uv.y < 0.0 || s_uv.y > 1.0) {
                continue;
            }
            let s_coord = clamp(
                vec2<i32>(s_uv * vec2<f32>(full_dims)),
                vec2<i32>(0),
                full_dims - vec2<i32>(1),
            );
            let s_d = load_depth(s_coord, full_dims);
            if (s_d >= 0.99998) {
                continue;
            }
            let hit_w = world_pos_from_coord(s_coord, full_dims);
            let diff = hit_w - wp_c;
            let dist = length(diff);
            if (dist > 0.0005 && dist < radius * 1.5) {
                let norm_dot = dot(n, diff / dist);
                let dist_falloff = clamp(1.0 - dist / (radius * 1.15), 0.0, 1.0);
                // Smoothly drop occluders behind thickness threshold to avoid foreground halos against distant walls.
                let thickness = smoothstep(radius * 1.5, radius * 0.45, dist);
                let horizon = max(norm_dot - 0.10, 0.0) * dist_falloff * thickness;
                h_max = max(h_max, horizon);
            }
        }
        occ = occ + h_max * (1.4 - 0.4 * h_max);
    }
    let ao = clamp(1.0 - (occ / f32(dirs)) * 1.75, 0.18, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}

fn linear_depth_at(half_coord: vec2<i32>, ao_dims: vec2<i32>, full_dims: vec2<i32>) -> f32 {
    let clamped = clamp(half_coord, vec2<i32>(0), ao_dims - vec2<i32>(1));
    let uv = (vec2<f32>(clamped) + vec2<f32>(0.5)) / vec2<f32>(ao_dims);
    let fcoord = clamp(vec2<i32>(uv * vec2<f32>(full_dims)), vec2<i32>(0), full_dims - vec2<i32>(1));
    let wp = world_pos_from_coord(fcoord, full_dims);
    return length(cam.camera_pos.xyz - wp);
}

fn bilateral_blur(in: VsOut, axis: vec2<i32>) -> vec4<f32> {
    let ao_dims = vec2<i32>(textureDimensions(src_ao_tex));
    let full_dims = vec2<i32>(textureDimensions(depth_tex));
    let center = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), ao_dims - vec2<i32>(1));
    let c_ao = textureLoad(src_ao_tex, center, 0).r;
    let c_dist = linear_depth_at(center, ao_dims, full_dims);

    var acc = c_ao * 0.25;
    var wsum = 0.25;
    let inv_sig = 38.0 / max(c_dist, 0.25);
    for (var i = -3; i <= 3; i = i + 1) {
        if (i == 0) {
            continue;
        }
        let tap = clamp(center + axis * i, vec2<i32>(0), ao_dims - vec2<i32>(1));
        let s_ao = textureLoad(src_ao_tex, tap, 0).r;
        let s_dist = linear_depth_at(tap, ao_dims, full_dims);
        let spatial = exp(-0.18 * f32(i * i));
        let depth_w = exp(-abs(s_dist - c_dist) * inv_sig);
        let w = spatial * depth_w;
        acc = acc + s_ao * w;
        wsum = wsum + w;
    }
    let final_ao = clamp(acc / max(wsum, 0.0001), 0.20, 1.0);
    return vec4<f32>(final_ao, final_ao, final_ao, 1.0);
}

@fragment
fn fs_blur_h(in: VsOut) -> @location(0) vec4<f32> {
    return bilateral_blur(in, vec2<i32>(1, 0));
}

@fragment
fn fs_blur_v(in: VsOut) -> @location(0) vec4<f32> {
    return bilateral_blur(in, vec2<i32>(0, 1));
}
