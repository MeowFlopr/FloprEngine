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

@group(0) @binding(0)
var<uniform> shadow_cam: ShadowCamUniform;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> @builtin(position) vec4<f32> {
    let obj = objects[instance_idx];
    var local_pos = vec4<f32>(in.position, 1.0);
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
        }
    }
    return shadow_cam.light_vp * obj.model * local_pos;
}
