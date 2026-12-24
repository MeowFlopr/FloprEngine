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

struct DecalUniform {
    model: mat4x4<f32>,
    inv_model: mat4x4<f32>,
    color_linear: vec4<f32>,
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(0) @binding(1)
var depth_tex: texture_depth_2d;

@group(1) @binding(0)
var<uniform> decal: DecalUniform;

@group(1) @binding(1)
var decal_tex: texture_2d<f32>;

@group(1) @binding(2)
var decal_sampler: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>) -> VsOut {
    var out: VsOut;
    out.clip_pos = cam.view_proj * (decal.model * vec4<f32>(position, 1.0));
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(depth_tex));
    let px = clamp(
        vec2<i32>(in.clip_pos.xy),
        vec2<i32>(0),
        max(vec2<i32>(dims) - vec2<i32>(1), vec2<i32>(0)),
    );
    let depth = textureLoad(depth_tex, px, 0);
    if (depth >= 0.9999) {
        discard;
    }

    let uv_screen = in.clip_pos.xy * cam.viewport_params.zw;
    let ndc = vec2<f32>(uv_screen.x * 2.0 - 1.0, 1.0 - uv_screen.y * 2.0);
    let wp_h = cam.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let world_pos = wp_h.xyz / max(wp_h.w, 1e-5);
    let local_p = (decal.inv_model * vec4<f32>(world_pos, 1.0)).xyz;
    if (any(abs(local_p) > vec3<f32>(0.5))) {
        discard;
    }

    let duv = local_p.xz + vec2<f32>(0.5);
    let y_fade = smoothstep(0.5, 0.25, abs(local_p.y));
    let opacity = clamp(decal.params.x, 0.0, 1.0);
    let has_tex = decal.params.y > 0.5;

    var tex_col = vec4<f32>(1.0);
    if (has_tex) {
        tex_col = textureSample(decal_tex, decal_sampler, duv);
    } else {
        let d = length(duv - vec2<f32>(0.5)) * 2.0;
        let radial = smoothstep(1.0, 0.35, d);
        tex_col = vec4<f32>(1.0, 1.0, 1.0, radial);
    }

    let alpha = tex_col.a * decal.color_linear.a * opacity * y_fade;
    if (alpha < 0.005) {
        discard;
    }
    let lit = max(cam.ambient_ibl.rgb + cam.sun_color_flags.rgb * (0.35 * max(cam.sun_dir_int.w, 0.2)), vec3<f32>(0.08));
    let rgb = tex_col.rgb * decal.color_linear.rgb * min(lit, vec3<f32>(2.5));
    return vec4<f32>(rgb, alpha);
}
