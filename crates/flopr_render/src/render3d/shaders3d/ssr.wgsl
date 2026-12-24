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

struct SsrUniform {
    params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> cam: Camera3DUniform;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

@group(2) @binding(0)
var<uniform> mat: Material3DUniform;

@group(2) @binding(3)
var mr_tex: texture_2d<f32>;

@group(2) @binding(6)
var mat_sampler: sampler;

struct PropVsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) joints: vec4<u32>,
    @location(6) weights: vec4<f32>,
};

struct PropVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_props(in: PropVsIn, @builtin(instance_index) instance_idx: u32) -> PropVsOut {
    let obj = objects[instance_idx];
    var lp = vec4<f32>(in.position, 1.0);
    var ln = vec4<f32>(in.normal, 0.0);
    let bone_off = obj.flags.x;
    let bone_cnt = obj.flags.y;
    if (bone_cnt > 0u) {
        let w = in.weights;
        let ws = w.x + w.y + w.z + w.w;
        if (ws > 0.0001) {
            let sm = bones[bone_off + min(in.joints.x, bone_cnt - 1u)] * w.x
                + bones[bone_off + min(in.joints.y, bone_cnt - 1u)] * w.y
                + bones[bone_off + min(in.joints.z, bone_cnt - 1u)] * w.z
                + bones[bone_off + min(in.joints.w, bone_cnt - 1u)] * w.w;
            lp = sm * lp;
            ln = sm * ln;
        }
    }
    var out: PropVsOut;
    out.clip_pos = cam.view_proj * (obj.model * lp);
    let wn = (obj.normal_mat * ln).xyz;
    out.world_normal = select(vec3<f32>(0.0, 1.0, 0.0), normalize(wn), dot(wn, wn) > 1e-8);
    out.uv = in.uv * mat.uv_params.xy + mat.uv_params.zw;
    return out;
}

@fragment
fn fs_props(in: PropVsOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let mr = textureSample(mr_tex, mat_sampler, in.uv);
    let wetness = clamp(mat.clay_params.z, 0.0, 1.0);
    let raw_rough = clamp(mat.pbr_params.y * mr.g, 0.045, 1.0);
    let eff_rough = clamp(mix(raw_rough, 0.05, wetness * 0.85), 0.045, 1.0);
    let wn = select(-in.world_normal, in.world_normal, is_front);
    return vec4<f32>(normalize(wn), eff_rough);
}

struct FsVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fs(@builtin(vertex_index) vid: u32) -> FsVsOut {
    var out: FsVsOut;
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

@group(0) @binding(1)
var<uniform> ssr_u: SsrUniform;

@group(0) @binding(2)
var hdr_tex: texture_2d<f32>;

@group(0) @binding(3)
var depth_tex: texture_depth_2d;

@group(0) @binding(4)
var props_tex: texture_2d<f32>;

@group(0) @binding(5)
var lin_sampler: sampler;

fn load_depth_uv(uv: vec2<f32>) -> f32 {
    let dims = vec2<f32>(textureDimensions(depth_tex));
    let px = clamp(
        vec2<i32>(uv * dims),
        vec2<i32>(0),
        max(vec2<i32>(dims) - vec2<i32>(1), vec2<i32>(0)),
    );
    return textureLoad(depth_tex, px, 0);
}

fn world_pos_from_uv_depth(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = cam.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    return wp.xyz / max(wp.w, 1e-5);
}

fn project_world(wp: vec3<f32>) -> vec3<f32> {
    let cp = cam.view_proj * vec4<f32>(wp, 1.0);
    let ndc = cp.xyz / max(cp.w, 1e-5);
    return vec3<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, ndc.z);
}

@fragment
fn fs_ssr(in: FsVsOut) -> @location(0) vec4<f32> {
    let intensity = ssr_u.params.x;
    let max_dist = max(ssr_u.params.y, 1.0);
    let thickness = max(ssr_u.params.z, 0.05);
    if (intensity <= 0.001) {
        return vec4<f32>(0.0);
    }

    let depth = load_depth_uv(in.uv);
    if (depth >= 0.9999) {
        return vec4<f32>(0.0);
    }
    let props = textureSampleLevel(props_tex, lin_sampler, in.uv, 0.0);
    let roughness = props.a;
    if (roughness < 0.0 || roughness >= 0.55) {
        return vec4<f32>(0.0);
    }
    let n_len2 = dot(props.rgb, props.rgb);
    if (n_len2 < 0.25) {
        return vec4<f32>(0.0);
    }
    let n = props.rgb / sqrt(n_len2);
    let wp = world_pos_from_uv_depth(in.uv, depth);
    let v = normalize(cam.camera_pos.xyz - wp);
    let r = normalize(reflect(-v, n));

    let rough_fade = smoothstep(0.55, 0.05, roughness);
    let n_dot_v = max(dot(n, v), 0.0);
    let fresnel = 0.08 + 0.92 * pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 4.0);

    let origin = wp + n * 0.04;
    let steps = 24u;
    let step_len = max_dist / f32(steps);
    var prev_p = origin;
    var hit_uv = vec2<f32>(0.0);
    var hit = false;

    for (var i = 1u; i <= steps; i = i + 1u) {
        let cur_p = origin + r * (f32(i) * step_len);
        let proj = project_world(cur_p);
        if (proj.x < 0.0 || proj.x > 1.0 || proj.y < 0.0 || proj.y > 1.0 || proj.z < 0.0 || proj.z > 1.0) {
            break;
        }
        let scene_d = load_depth_uv(proj.xy);
        if (proj.z >= scene_d && scene_d < 0.9999) {
            let scene_wp = world_pos_from_uv_depth(proj.xy, scene_d);
            let dz = length(cur_p - scene_wp);
            if (dz < thickness + step_len * 1.4) {
                var lo = prev_p;
                var hi = cur_p;
                for (var b = 0u; b < 5u; b = b + 1u) {
                    let mid = (lo + hi) * 0.5;
                    let mp = project_world(mid);
                    let md = load_depth_uv(clamp(mp.xy, vec2<f32>(0.0), vec2<f32>(1.0)));
                    if (mp.z >= md) {
                        hi = mid;
                        hit_uv = mp.xy;
                    } else {
                        lo = mid;
                    }
                }
                hit = true;
                break;
            }
        }
        prev_p = cur_p;
    }

    if (!hit) {
        return vec4<f32>(0.0);
    }

    let edge_x = smoothstep(0.0, 0.12, hit_uv.x) * smoothstep(1.0, 0.88, hit_uv.x);
    let edge_y = smoothstep(0.0, 0.12, hit_uv.y) * smoothstep(1.0, 0.88, hit_uv.y);
    let edge_fade = edge_x * edge_y;
    let alpha = clamp(edge_fade * rough_fade * fresnel * intensity, 0.0, 0.90);
    let refl_col = min(textureSampleLevel(hdr_tex, lin_sampler, hit_uv, 0.0).rgb, vec3<f32>(12.0));
    return vec4<f32>(refl_col, alpha);
}

@group(0) @binding(0)
var comp_ssr_tex: texture_2d<f32>;

@group(0) @binding(1)
var comp_sampler: sampler;

@fragment
fn fs_composite(in: FsVsOut) -> @location(0) vec4<f32> {
    let ssr = textureSampleLevel(comp_ssr_tex, comp_sampler, in.uv, 0.0);
    if (ssr.a <= 0.001) {
        discard;
    }
    return vec4<f32>(ssr.rgb, ssr.a);
}
