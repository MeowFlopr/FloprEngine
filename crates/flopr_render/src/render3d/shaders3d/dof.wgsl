struct DofUniform {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> dof_u: DofUniform;

@group(0) @binding(1)
var hdr_tex: texture_2d<f32>;

@group(0) @binding(2)
var depth_tex: texture_depth_2d;

@group(0) @binding(3)
var hdr_sampler: sampler;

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

fn world_dist_at(uv: vec2<f32>, depth_dims: vec2<f32>) -> f32 {
    let px = clamp(
        vec2<i32>(uv * depth_dims),
        vec2<i32>(0),
        max(vec2<i32>(depth_dims) - vec2<i32>(1), vec2<i32>(0)),
    );
    let d = textureLoad(depth_tex, px, 0);
    if (d >= 0.9999) {
        return 1000.0;
    }
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = dof_u.inv_view_proj * vec4<f32>(ndc, d, 1.0);
    let world_pos = wp.xyz / max(wp.w, 0.0001);
    return length(world_pos - dof_u.camera_pos.xyz);
}

fn compute_coc(dist: f32) -> f32 {
    let focus_dist = max(dof_u.params.z, 0.1);
    let focus_range = max(dof_u.params.w, 0.25);
    let half_range = focus_range * 0.5;
    let delta = max(abs(dist - focus_dist) - half_range, 0.0);
    return clamp(delta / focus_range, 0.0, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let depth_dims = vec2<f32>(textureDimensions(depth_tex));
    let center_col = textureSampleLevel(hdr_tex, hdr_sampler, in.uv, 0.0).rgb;
    let center_dist = world_dist_at(in.uv, depth_dims);
    let center_coc = compute_coc(center_dist);
    let max_rad = clamp(dof_u.camera_pos.w, 0.0, 24.0);
    if (center_coc * max_rad < 0.2) {
        return vec4<f32>(center_col, 1.0);
    }

    let texel = dof_u.params.xy;
    var acc = center_col;
    var weight_sum = 1.0;

    let taps = 24u;
    let golden_angle = 2.39996323;
    for (var i = 0u; i < taps; i = i + 1u) {
        let frac = (f32(i) + 0.5) / f32(taps);
        let r = sqrt(frac) * max_rad * center_coc;
        let ang = f32(i) * golden_angle;
        let off = vec2<f32>(cos(ang), sin(ang)) * r * texel;
        let suv = clamp(in.uv + off, vec2<f32>(0.0), vec2<f32>(1.0));
        let s_dist = world_dist_at(suv, depth_dims);
        let s_coc = compute_coc(s_dist);
        let fg_ok = select(s_coc, 1.0, s_dist < center_dist);
        let w = clamp(fg_ok, 0.05, 1.0);
        let scol = textureSampleLevel(hdr_tex, hdr_sampler, suv, 0.0).rgb;
        acc = acc + scol * w;
        weight_sum = weight_sum + w;
    }

    return vec4<f32>(acc / max(weight_sum, 0.001), 1.0);
}
