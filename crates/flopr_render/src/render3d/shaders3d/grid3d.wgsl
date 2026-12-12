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

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) near_pt: vec3<f32>,
    @location(1) far_pt: vec3<f32>,
};

struct FragOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

fn unproject(x: f32, y: f32, z: f32) -> vec3<f32> {
    let p = cam.inv_view_proj * vec4<f32>(x, y, z, 1.0);
    return p.xyz / p.w;
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    var out: VsOut;
    out.clip_pos = vec4<f32>(x, y, 0.0, 1.0);
    out.near_pt = unproject(x, y, 0.0);
    out.far_pt = unproject(x, y, 1.0);
    return out;
}

fn grid_line(coord: vec2<f32>, scale: f32) -> f32 {
    let p = coord / scale;
    let deriv = fwidth(p);
    let g = abs(fract(p - 0.5) - 0.5) / max(deriv, vec2<f32>(0.0001));
    let line = min(g.x, g.y);
    return 1.0 - min(line, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> FragOut {
    let denom = in.far_pt.y - in.near_pt.y;
    if (abs(denom) < 0.00001) {
        discard;
    }
    let t = -in.near_pt.y / denom;
    if (t <= 0.0) {
        discard;
    }
    let world_p = in.near_pt + t * (in.far_pt - in.near_pt);
    let clip = cam.view_proj * vec4<f32>(world_p, 1.0);
    let ndc_z = clip.z / clip.w;
    if (ndc_z <= 0.0 || ndc_z >= 1.0) {
        discard;
    }

    let minor = grid_line(world_p.xz, 1.0);
    let major = grid_line(world_p.xz, 10.0);

    let dx_axis = 1.0 - min(abs(world_p.z) / max(fwidth(world_p.z) * 1.5, 0.0001), 1.0);
    let dz_axis = 1.0 - min(abs(world_p.x) / max(fwidth(world_p.x) * 1.5, 0.0001), 1.0);

    var col = vec3<f32>(0.16, 0.18, 0.23) * minor + vec3<f32>(0.26, 0.29, 0.36) * major;
    var alpha = max(minor * 0.35, major * 0.65);

    if (dx_axis > 0.01) {
        col = mix(col, vec3<f32>(0.85, 0.18, 0.22), dx_axis);
        alpha = max(alpha, dx_axis * 0.85);
    }
    if (dz_axis > 0.01) {
        col = mix(col, vec3<f32>(0.18, 0.42, 0.90), dz_axis);
        alpha = max(alpha, dz_axis * 0.85);
    }

    let dist = length(world_p.xz - cam.camera_pos.xz);
    let fade = 1.0 - smoothstep(25.0, 120.0, dist);
    alpha = alpha * fade;
    if (alpha < 0.005) {
        discard;
    }

    var out: FragOut;
    out.color = vec4<f32>(col, alpha);
    out.depth = ndc_z;
    return out;
}
