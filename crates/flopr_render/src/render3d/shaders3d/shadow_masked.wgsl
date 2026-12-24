struct ShadowCamUniform {
    light_vp: mat4x4<f32>,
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
var<uniform> shadow_cam: ShadowCamUniform;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

@group(2) @binding(0)
var<uniform> mat: Material3DUniform;

@group(2) @binding(1)
var albedo_tex: texture_2d<f32>;

@group(2) @binding(6)
var mat_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha_mul: f32,
};

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> VsOut {
    let obj = objects[instance_idx];
    var local_pos = vec4<f32>(in.position, 1.0);
    var local_nrm = vec4<f32>(in.normal, 0.0);
    var local_tan = vec4<f32>(in.tangent.xyz, 0.0);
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
            local_tan = skin_m * local_tan;
        }
    }

    var base_uv = in.uv;
    if (mat.tile_params.x > 0.0001) {
        let local_n_unit = select(vec3<f32>(0.0, 1.0, 0.0), normalize(local_nrm.xyz), dot(local_nrm.xyz, local_nrm.xyz) > 1e-8);
        let local_t_unit = select(vec3<f32>(1.0, 0.0, 0.0), normalize(local_tan.xyz), dot(local_tan.xyz, local_tan.xyz) > 1e-8);
        let local_bit = cross(local_n_unit, local_t_unit) * in.tangent.w;
        let is_side = obj.uv_metric_scale.z > 1.5 && abs(local_n_unit.y) < 0.7;
        let u_local = obj.uv_metric_scale.x * select(1.0, obj.uv_metric_scale.z, is_side);
        let v_local = select(1.0, obj.uv_metric_scale.y, obj.uv_metric_scale.z <= 1.5 || is_side);
        let u_m = length((obj.model * vec4<f32>(local_t_unit, 0.0)).xyz) * u_local;
        let v_m = length((obj.model * vec4<f32>(local_bit, 0.0)).xyz) * v_local;
        base_uv = in.uv * vec2<f32>(
            u_m / max(mat.tile_params.x, 0.01),
            v_m / max(mat.tile_params.y, 0.01)
        );
    }

    var out: VsOut;
    out.clip_pos = shadow_cam.light_vp * obj.model * local_pos;
    out.uv = base_uv * mat.uv_params.xy + mat.uv_params.zw;
    out.alpha_mul = mat.base_color_linear.a * in.color.a * obj.tint_linear.a;
    return out;
}

@fragment
fn fs_main(in: VsOut) {
    let tex_a = textureSample(albedo_tex, mat_sampler, in.uv).a;
    let alpha = tex_a * in.alpha_mul;
    let cutoff = mat.flags.x;
    if ((cutoff >= 0.0 && alpha < cutoff) || alpha < 0.002) {
        discard;
    }
}
