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

struct Object3DGpu {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    tint_linear: vec4<f32>,
    flags: vec4<u32>,
    uv_metric_scale: vec4<f32>,
};

struct Material3DUniform {
    base_color_linear: vec4<f32>,
    emissive_linear_strength: vec4<f32>,
    pbr_params: vec4<f32>,
    uv_params: vec4<f32>,
    flags: vec4<f32>,
    stylize_params: vec4<f32>,
    shadow_tint_params: vec4<f32>,
    outline_params: vec4<f32>,
    clay_params: vec4<f32>,
    surface_params: vec4<f32>,
    subsurface_color_linear: vec4<f32>,
    tile_params: vec4<f32>,
    shader_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

@group(2) @binding(0)
var<uniform> mat: Material3DUniform;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
    @location(7) outline_normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> VertexOutput {
    let obj = objects[instance_idx];
    var local_pos = vec4<f32>(in.position, 1.0);
    var local_nrm = vec4<f32>(in.outline_normal, 0.0);

    let bone_off = obj.flags.x;
    let bone_cnt = obj.flags.y;
    if (bone_cnt > 0u) {
        let w = in.weights;
        let w_sum = w.x + w.y + w.z + w.w;
        if (w_sum > 0.0001) {
            let j0 = min(in.joints.x, bone_cnt - 1u);
            let j1 = min(in.joints.y, bone_cnt - 1u);
            let j2 = min(in.joints.z, bone_cnt - 1u);
            let j3 = min(in.joints.w, bone_cnt - 1u);
            let skin_m = bones[bone_off + j0] * w.x
                + bones[bone_off + j1] * w.y
                + bones[bone_off + j2] * w.z
                + bones[bone_off + j3] * w.w;
            local_pos = skin_m * local_pos;
            local_nrm = skin_m * local_nrm;
        }
    }

    let base_world = (obj.model * local_pos).xyz;
    let wn_raw = (obj.normal_mat * local_nrm).xyz;
    let wn = select(vec3<f32>(0.0, 1.0, 0.0), normalize(wn_raw), dot(wn_raw, wn_raw) > 1e-8);
    let view_pos = cam.view * vec4<f32>(base_world, 1.0);
    let dist = max(-view_pos.z, 0.25);
    let width = max(mat.outline_params.w, 0.0) * clamp(pow(dist * 0.42, 0.55), 0.72, 2.25);
    let world_pos = base_world + wn * width;

    var clip = cam.view_proj * vec4<f32>(world_pos, 1.0);
    clip.z = clip.z + 0.00018 * clip.w;

    var out: VertexOutput;
    out.clip_position = clip;
    out.world_pos = world_pos;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    var out_rgb = mat.outline_params.rgb;
    if (cam.sky_horizon.w > 0.5) {
        let dist = length(cam.camera_pos.xyz - in.world_pos);
        let start = cam.fog_color_range.w;
        let end = max(cam.fog_end_exposure.x, start + 0.1);
        let lin_fog = clamp((dist - start) / (end - start), 0.0, 1.0);
        let exp_fog = 1.0 - exp(-max(dist - start, 0.0) * cam.sky_ground.w);
        let fog_f = clamp(max(lin_fog * 0.6, exp_fog), 0.0, 1.0);
        out_rgb = mix(out_rgb, cam.fog_color_range.rgb, fog_f);
    }
    return vec4<f32>(out_rgb, 1.0);
}
