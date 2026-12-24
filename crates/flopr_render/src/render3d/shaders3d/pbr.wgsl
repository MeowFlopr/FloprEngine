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

struct ProbeEntryGpu {
    center_intensity: vec4<f32>,
    extents_blend: vec4<f32>,
    probe_info: vec4<f32>,
};

struct ProbeUniform {
    count: vec4<u32>,
    items: array<ProbeEntryGpu, 8>,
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

@group(0) @binding(1)
var<uniform> lights: LightBuffer;

@group(0) @binding(2)
var<uniform> shadow_u: ShadowUniform;

@group(0) @binding(3)
var shadow_map: texture_depth_2d_array;

@group(0) @binding(4)
var shadow_sampler: sampler_comparison;

@group(0) @binding(5)
var gtao_tex: texture_2d<f32>;

@group(0) @binding(6)
var gtao_sampler: sampler;

@group(0) @binding(7)
var<uniform> local_shadow_u: LocalShadowUniform;

@group(0) @binding(8)
var local_shadow_map: texture_depth_2d_array;

@group(0) @binding(9)
var env_hdri_tex: texture_2d<f32>;

@group(0) @binding(10)
var env_hdri_sampler: sampler;

@group(0) @binding(11)
var<uniform> probe_u: ProbeUniform;

@group(0) @binding(12)
var probe_env_tex: texture_2d_array<f32>;

@group(0) @binding(13)
var prepass_depth_tex: texture_depth_2d;

@group(1) @binding(0)
var<storage, read> objects: array<Object3DGpu>;

@group(1) @binding(1)
var<storage, read> bones: array<mat4x4<f32>>;

@group(2) @binding(0)
var<uniform> mat: Material3DUniform;

@group(2) @binding(1)
var albedo_tex: texture_2d<f32>;

@group(2) @binding(2)
var normal_tex: texture_2d<f32>;

@group(2) @binding(3)
var mr_tex: texture_2d<f32>;

@group(2) @binding(4)
var ao_tex: texture_2d<f32>;

@group(2) @binding(5)
var emissive_tex: texture_2d<f32>;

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

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) view_depth: f32,
    @location(6) receive_shadows: f32,
    @location(7) tri_pos: vec3<f32>,
    @location(8) tri_norm: vec3<f32>,
    @location(9) tri_ax: vec3<f32>,
    @location(10) tri_ay: vec3<f32>,
    @location(11) tri_az: vec3<f32>,
};

const PI: f32 = 3.14159265359;

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> VertexOutput {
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

    let world_pos = obj.model * local_pos;
    let view_pos = cam.view * world_pos;
    let wn = (obj.normal_mat * local_nrm).xyz;
    let wt = (obj.model * local_tan).xyz;

    let ax_w = (obj.model * vec4<f32>(1.0, 0.0, 0.0, 0.0)).xyz;
    let ay_w = (obj.model * vec4<f32>(0.0, 1.0, 0.0, 0.0)).xyz;
    let az_w = (obj.model * vec4<f32>(0.0, 0.0, 1.0, 0.0)).xyz;
    let scale_vec = max(vec3<f32>(length(ax_w), length(ay_w), length(az_w)), vec3<f32>(1e-4));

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

    var out: VertexOutput;
    out.clip_position = cam.view_proj * world_pos;
    out.world_pos = world_pos.xyz;
    out.world_normal = select(vec3<f32>(0.0, 1.0, 0.0), normalize(wn), dot(wn, wn) > 1e-8);
    out.world_tangent = vec4<f32>(
        select(vec3<f32>(1.0, 0.0, 0.0), normalize(wt), dot(wt, wt) > 1e-8),
        in.tangent.w
    );
    out.uv = base_uv * mat.uv_params.xy + mat.uv_params.zw;
    out.color = in.color * obj.tint_linear;
    out.view_depth = -view_pos.z;
    out.receive_shadows = f32(obj.flags.z);
    out.tri_pos = local_pos.xyz * scale_vec;
    let tn_raw = local_nrm.xyz / scale_vec;
    out.tri_norm = select(vec3<f32>(0.0, 1.0, 0.0), normalize(tn_raw), dot(tn_raw, tn_raw) > 1e-8);
    out.tri_ax = ax_w / scale_vec.x;
    out.tri_ay = ay_w / scale_vec.y;
    out.tri_az = az_w / scale_vec.z;
    return out;
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = (n_dot_h * n_dot_h) * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 0.0001);
}

fn geometry_schlick_ggx(n_dot_v: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return n_dot_v / max(n_dot_v * (1.0 - k) + k, 0.0001);
}

fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    return geometry_schlick_ggx(n_dot_v, roughness) * geometry_schlick_ggx(n_dot_l, roughness);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (1.0 - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn env_brdf_approx(roughness: f32, n_dot_v: f32, f0: vec3<f32>) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + vec3<f32>(ab.y);
}

fn quantize_toon(x: f32, steps: f32) -> f32 {
    if (steps < 1.5) {
        return x;
    }
    let s = clamp(floor(steps + 0.5), 2.0, 16.0);
    let u = clamp(x, 0.0, 1.0);
    let shifted = u * (s - 1.0) + 0.60;
    let band = floor(shifted);
    let frac = shifted - band;
    let stepped = band + smoothstep(0.94, 1.0, frac);
    return clamp(stepped / max(s - 1.0, 1.0), 0.0, 1.0);
}

fn eval_pbr_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    f0: vec3<f32>,
    toon_steps: f32,
    shadow_mask: f32,
) -> vec3<f32> {
    let raw_ndotl = max(dot(n, l), 0.0);
    if (raw_ndotl <= 0.0001 || shadow_mask <= 0.0001) {
        return vec3<f32>(0.0);
    }
    let v_plus_l = v + l;
    let h = select(n, normalize(v_plus_l), dot(v_plus_l, v_plus_l) > 1e-6);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);

    if (toon_steps >= 1.5) {
        let toon_l = quantize_toon(raw_ndotl * shadow_mask, toon_steps);
        let gloss = clamp(1.0 - roughness, 0.0, 1.0);
        let spec_thresh = mix(0.992, mix(0.95, 0.88, metallic), roughness);
        let spec_band = smoothstep(spec_thresh - 0.010, spec_thresh + 0.010, n_dot_h);
        let spec_lit_gate = smoothstep(0.15, 0.35, toon_l);
        let dielec_spec = smoothstep(0.55, 0.10, roughness) * 0.35;
        let metal_spec = gloss * gloss * 1.05;
        let spec_amp = mix(dielec_spec, metal_spec, metallic);
        let spec_col = mix(vec3<f32>(1.0), albedo, metallic);
        let spec_toon = spec_col * (spec_band * spec_amp * spec_lit_gate);
        let diff_scale = mix(1.0 - metallic * 0.65, 1.0, 0.15) * (1.45 / PI);
        let diff_toon = albedo * diff_scale * toon_l;
        return (diff_toon + spec_toon) * radiance;
    }

    let ndf = distribution_ggx(n_dot_h, roughness);
    let g = geometry_smith(n_dot_v, raw_ndotl, roughness);
    let f = fresnel_schlick(h_dot_v, f0);

    let spec = (ndf * g * f) / max(4.0 * n_dot_v * raw_ndotl, 0.0001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * raw_ndotl * shadow_mask;
}

fn eval_clearcoat_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    cc_rough: f32,
    clearcoat: f32,
    shadow_mask: f32,
) -> vec3<f32> {
    let raw_ndotl = max(dot(n, l), 0.0);
    if (clearcoat <= 0.001 || raw_ndotl <= 0.0001 || shadow_mask <= 0.0001) {
        return vec3<f32>(0.0);
    }
    let v_plus_l = v + l;
    let h = select(n, normalize(v_plus_l), dot(v_plus_l, v_plus_l) > 1e-6);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);
    let ndf = distribution_ggx(n_dot_h, cc_rough);
    let g = geometry_smith(n_dot_v, raw_ndotl, cc_rough);
    let fc = fresnel_schlick(h_dot_v, vec3<f32>(0.04));
    let spec = (ndf * g * fc) / max(4.0 * n_dot_v * raw_ndotl, 0.0001);
    return spec * radiance * raw_ndotl * shadow_mask * clearcoat;
}

fn eval_subsurface_bleed(
    n: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    sss_color: vec3<f32>,
    subsurface: f32,
) -> vec3<f32> {
    if (subsurface <= 0.001) {
        return vec3<f32>(0.0);
    }
    let ndotl_raw = dot(n, l);
    let w = subsurface * 0.65;
    let wrapped = clamp((ndotl_raw + w) / (1.0 + w), 0.0, 1.0);
    let bleed = max(wrapped - max(ndotl_raw, 0.0), 0.0);
    return albedo * sss_color * radiance * bleed * subsurface * (0.90 / PI);
}

const POISSON_12: array<vec2<f32>, 12> = array<vec2<f32>, 12>(
    vec2<f32>(-0.326212, -0.405805),
    vec2<f32>(-0.840144, -0.073580),
    vec2<f32>(-0.695914, 0.457137),
    vec2<f32>(-0.203345, 0.620716),
    vec2<f32>(0.962340, -0.194983),
    vec2<f32>(0.473434, -0.480026),
    vec2<f32>(0.519456, 0.767022),
    vec2<f32>(0.185461, -0.893124),
    vec2<f32>(0.507431, 0.064425),
    vec2<f32>(0.896420, 0.412458),
    vec2<f32>(-0.321940, -0.932615),
    vec2<f32>(-0.791559, -0.597710),
);

fn sample_single_cascade(
    world_pos: vec3<f32>,
    geom_normal: vec3<f32>,
    light_dir: vec3<f32>,
    cascade: i32,
    screen_xy: vec2<f32>,
) -> f32 {
    let n_dot_l = max(dot(geom_normal, light_dir), 0.0);
    let normal_offset = geom_normal * (0.012 * (1.0 - n_dot_l) + 0.003) * f32(cascade + 1);
    let sc = shadow_u.light_vp[cascade] * vec4<f32>(world_pos + normal_offset, 1.0);
    let proj = sc.xyz / max(sc.w, 0.0001);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }

    let bias = shadow_u.splits.w * (1.0 + f32(cascade) * 0.55) * max(1.0 - n_dot_l, 0.22);
    let depth_ref = proj.z - bias;
    let dims = vec2<f32>(textureDimensions(shadow_map));
    let texel = vec2<f32>(1.0) / max(dims, vec2<f32>(1.0));
    let ang = fract(52.9829189 * fract(dot(screen_xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let ca = cos(ang);
    let sa = sin(ang);
    let rot = mat2x2<f32>(ca, -sa, sa, ca);

    let search_r = texel * (4.0 + f32(cascade) * 1.5);
    var blocker_sum = 0.0;
    var blocker_count = 0.0;
    for (var bi = 0u; bi < 6u; bi = bi + 1u) {
        let buv = clamp(uv + (rot * POISSON_12[bi * 2u]) * search_r, vec2<f32>(0.0), vec2<f32>(1.0));
        let bpx = clamp(vec2<i32>(buv * dims), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
        let sd = textureLoad(shadow_map, bpx, cascade, 0);
        if (sd < depth_ref) {
            blocker_sum = blocker_sum + sd;
            blocker_count = blocker_count + 1.0;
        }
    }
    var radius_scale = 1.45 + 0.40 * f32(cascade);
    if (blocker_count > 0.0) {
        let avg_blocker = blocker_sum / blocker_count;
        let penumbra = clamp((depth_ref - avg_blocker) * 85.0, 0.0, 3.2);
        radius_scale = radius_scale + penumbra;
    }
    let radius = texel * radius_scale;

    var shadow = 0.0;
    for (var i = 0u; i < 12u; i = i + 1u) {
        let off = (rot * POISSON_12[i]) * radius;
        shadow = shadow + textureSampleCompareLevel(shadow_map, shadow_sampler, uv + off, cascade, depth_ref);
    }
    return shadow / 12.0;
}

fn sample_cascade_shadow(
    world_pos: vec3<f32>,
    geom_normal: vec3<f32>,
    light_dir: vec3<f32>,
    view_depth: f32,
    screen_xy: vec2<f32>,
) -> f32 {
    if (view_depth > shadow_u.splits.z) {
        return 1.0;
    }
    var cascade = 2;
    if (view_depth < shadow_u.splits.x) {
        cascade = 0;
    } else if (view_depth < shadow_u.splits.y) {
        cascade = 1;
    }
    let s0 = sample_single_cascade(world_pos, geom_normal, light_dir, cascade, screen_xy);
    if (cascade == 0) {
        let band = shadow_u.splits.x * 0.10;
        let start = shadow_u.splits.x - band;
        if (view_depth > start) {
            let t = clamp((view_depth - start) / max(band, 0.01), 0.0, 1.0);
            let s1 = sample_single_cascade(world_pos, geom_normal, light_dir, 1, screen_xy);
            return mix(s0, s1, t);
        }
    } else if (cascade == 1) {
        let band = (shadow_u.splits.y - shadow_u.splits.x) * 0.10;
        let start = shadow_u.splits.y - band;
        if (view_depth > start) {
            let t = clamp((view_depth - start) / max(band, 0.01), 0.0, 1.0);
            let s2 = sample_single_cascade(world_pos, geom_normal, light_dir, 2, screen_xy);
            return mix(s0, s2, t);
        }
    }
    return s0;
}

fn sample_contact_shadow(world_pos: vec3<f32>, geom_normal: vec3<f32>, light_dir: vec3<f32>) -> f32 {
    let dims = vec2<f32>(textureDimensions(prepass_depth_tex));
    if (dims.x < 4.0 || dims.y < 4.0) {
        return 1.0;
    }
    let step_len = 0.075;
    let origin = world_pos + geom_normal * 0.025;
    for (var i = 1u; i <= 5u; i = i + 1u) {
        let p = origin + light_dir * (f32(i) * step_len);
        let cp = cam.view_proj * vec4<f32>(p, 1.0);
        if (cp.w <= 0.0001) {
            break;
        }
        let ndc = cp.xyz / cp.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
            break;
        }
        let px = clamp(vec2<i32>(uv * dims), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
        let sd = textureLoad(prepass_depth_tex, px, 0);
        let diff = ndc.z - sd;
        if (diff > 0.00025 && diff < 0.012) {
            return 0.25;
        }
    }
    return 1.0;
}

fn sample_local_shadow_layer(
    world_pos: vec3<f32>,
    geom_normal: vec3<f32>,
    light_dir: vec3<f32>,
    layer: u32,
    bias_base: f32,
    screen_xy: vec2<f32>,
) -> f32 {
    let n_dot_l = max(dot(geom_normal, light_dir), 0.0);
    let normal_offset = geom_normal * (0.015 * (1.0 - n_dot_l) + 0.004);
    let sc = local_shadow_u.light_vp[layer] * vec4<f32>(world_pos + normal_offset, 1.0);
    if (sc.w <= 0.0001) {
        return 1.0;
    }
    let proj = sc.xyz / sc.w;
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 || proj.z > 1.0) {
        return 1.0;
    }
    let bias = bias_base * max(1.0 - n_dot_l, 0.25);
    let depth_ref = proj.z - bias;
    let dims = vec2<f32>(textureDimensions(local_shadow_map));
    let radius = (vec2<f32>(1.0) / max(dims, vec2<f32>(1.0))) * 1.65;
    let ang = fract(52.9829189 * fract(dot(screen_xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let ca = cos(ang);
    let sa = sin(ang);
    let rot = mat2x2<f32>(ca, -sa, sa, ca);
    var shadow = 0.0;
    for (var i = 0u; i < 8u; i = i + 1u) {
        let off = (rot * POISSON_12[i]) * radius;
        shadow = shadow + textureSampleCompareLevel(local_shadow_map, shadow_sampler, uv + off, i32(layer), depth_ref);
    }
    return shadow / 8.0;
}

fn sample_local_shadow_point(
    world_pos: vec3<f32>,
    light_pos: vec3<f32>,
    geom_normal: vec3<f32>,
    light_dir: vec3<f32>,
    base_layer: u32,
    bias_base: f32,
    screen_xy: vec2<f32>,
) -> f32 {
    let d = world_pos - light_pos;
    let ad = abs(d);
    var face = 0u;
    if (ad.x >= ad.y && ad.x >= ad.z) {
        face = select(1u, 0u, d.x >= 0.0);
    } else if (ad.y >= ad.x && ad.y >= ad.z) {
        face = select(3u, 2u, d.y >= 0.0);
    } else {
        face = select(5u, 4u, d.z >= 0.0);
    }
    return sample_local_shadow_layer(world_pos, geom_normal, light_dir, base_layer + face, bias_base, screen_xy);
}

fn dir_to_equirect_uv(dir: vec3<f32>, rot_rad: f32) -> vec2<f32> {
    let c = cos(rot_rad);
    let s = sin(rot_rad);
    let d = normalize(vec3<f32>(dir.x * c - dir.z * s, dir.y, dir.x * s + dir.z * c));
    let u = atan2(d.z, d.x) / (2.0 * PI) + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) / PI;
    return vec2<f32>(u, v);
}

fn sample_sky_ibl(dir: vec3<f32>) -> vec3<f32> {
    if (cam.hdri_params.x > 0.5) {
        let uv = dir_to_equirect_uv(dir, cam.hdri_params.y);
        return textureSampleLevel(env_hdri_tex, env_hdri_sampler, uv, 4.0).rgb;
    }
    if (u32(cam.sky_top.w + 0.5) == 2u) {
        return cam.sky_horizon.rgb;
    }
    let t = clamp(dir.y, -1.0, 1.0);
    if (t >= 0.0) {
        return mix(cam.sky_horizon.rgb, cam.sky_top.rgb, pow(t, 0.65));
    }
    let bounce = max(
        cam.sky_ground.rgb,
        cam.sky_horizon.rgb * 0.22 + cam.sun_color_flags.rgb * (0.045 * clamp(cam.sun_dir_int.w, 0.0, 3.0)),
    );
    return mix(cam.sky_horizon.rgb, bounce, pow(-t, 0.65));
}

fn sample_sky_ibl_spec(
    r_dir: vec3<f32>,
    n: vec3<f32>,
    roughness: f32,
    sun_l: vec3<f32>,
    sun_rad: vec3<f32>,
    sun_ok: bool,
) -> vec3<f32> {
    if (cam.hdri_params.x > 0.5) {
        let uv = dir_to_equirect_uv(r_dir, cam.hdri_params.y);
        let mip = clamp(roughness * 4.0, 0.0, 4.0);
        return textureSampleLevel(env_hdri_tex, env_hdri_sampler, uv, mip).rgb;
    }
    if (u32(cam.sky_top.w + 0.5) == 2u) {
        return cam.sky_horizon.rgb;
    }
    let base_sky = mix(sample_sky_ibl(r_dir), sample_sky_ibl(n), roughness * roughness);
    let studio_top = smoothstep(0.25, 0.85, r_dir.y) * (1.0 - roughness * 0.65) * 0.24;
    let softbox_side_dir = normalize(vec3<f32>(0.78, 0.36, 0.51));
    let side_lobe = pow(max(dot(r_dir, softbox_side_dir), 0.0), mix(18.0, 3.0, roughness));
    let warm_bounce = smoothstep(-0.75, -0.05, r_dir.y) * 0.10;
    var studio = cam.sky_top.rgb * studio_top
        + mix(cam.sky_horizon.rgb, vec3<f32>(0.84, 0.90, 1.0), 0.55) * (side_lobe * 0.18)
        + mix(cam.sky_ground.rgb, vec3<f32>(0.96, 0.88, 0.78), 0.35) * warm_bounce;
    if (sun_ok) {
        let gloss = pow(max(dot(r_dir, sun_l), 0.0), mix(36.0, 3.0, roughness));
        let fill_dir = normalize(vec3<f32>(-sun_l.x, 0.42, -sun_l.z));
        let rim_lobe = pow(max(dot(r_dir, fill_dir), 0.0), mix(14.0, 2.5, roughness));
        studio = studio + sun_rad * (gloss * 0.24) + mix(cam.sky_horizon.rgb, vec3<f32>(0.82, 0.88, 1.0), 0.5) * (rim_lobe * 0.16);
    }
    return base_sky + studio;
}

fn box_project_dir(world_pos: vec3<f32>, refl_dir: vec3<f32>, center: vec3<f32>, half_ext: vec3<f32>) -> vec3<f32> {
    let bmin = center - half_ext;
    let bmax = center + half_ext;
    let inv_r = 1.0 / select(refl_dir, vec3<f32>(1e-5), abs(refl_dir) < vec3<f32>(1e-5));
    let t_max = (bmax - world_pos) * inv_r;
    let t_min = (bmin - world_pos) * inv_r;
    let t_far = max(t_max, t_min);
    let dist = max(min(min(t_far.x, t_far.y), t_far.z), 0.01);
    let hit = world_pos + refl_dir * dist;
    return normalize(hit - center);
}

fn eval_reflection_probes(
    world_pos: vec3<f32>,
    n: vec3<f32>,
    r_dir: vec3<f32>,
    roughness: f32,
) -> vec4<f32> {
    let pcount = min(probe_u.count.x, 8u);
    if (pcount == 0u) {
        return vec4<f32>(0.0);
    }
    var best_idx = -1;
    var best_priority = -1e9;
    var best_weight = 0.0;
    for (var i = 0u; i < pcount; i = i + 1u) {
        let p = probe_u.items[i];
        if (p.probe_info.w < 0.5) {
            continue;
        }
        let d = abs(world_pos - p.center_intensity.xyz);
        let ext = p.extents_blend.xyz;
        if (any(d > ext)) {
            continue;
        }
        let margin = min(min(ext.x - d.x, ext.y - d.y), ext.z - d.z);
        let w = clamp(margin / max(p.extents_blend.w, 0.01), 0.0, 1.0);
        if (w > 0.001 && p.probe_info.y > best_priority) {
            best_priority = p.probe_info.y;
            best_idx = i32(i);
            best_weight = w;
        }
    }
    if (best_idx < 0) {
        return vec4<f32>(0.0);
    }
    let bp = probe_u.items[u32(best_idx)];
    let layer = i32(bp.probe_info.x + 0.5);
    let corr_r = box_project_dir(world_pos, r_dir, bp.center_intensity.xyz, bp.extents_blend.xyz);
    let uv = dir_to_equirect_uv(corr_r, 0.0);
    let mip = clamp(roughness * 4.0, 0.0, 4.0);
    let spec_col = textureSampleLevel(probe_env_tex, env_hdri_sampler, uv, layer, mip).rgb * bp.center_intensity.w;
    let indoor_w = select(best_weight, 1.0, bp.probe_info.z > 0.5 && best_weight > 0.05);
    return vec4<f32>(spec_col, indoor_w);
}

fn eval_reflection_probes_diffuse(world_pos: vec3<f32>, n: vec3<f32>) -> vec4<f32> {
    let pcount = min(probe_u.count.x, 8u);
    if (pcount == 0u) {
        return vec4<f32>(0.0);
    }
    for (var i = 0u; i < pcount; i = i + 1u) {
        let p = probe_u.items[i];
        if (p.probe_info.w < 0.5) {
            continue;
        }
        let d = abs(world_pos - p.center_intensity.xyz);
        let ext = p.extents_blend.xyz;
        if (all(d <= ext)) {
            let margin = min(min(ext.x - d.x, ext.y - d.y), ext.z - d.z);
            let w = clamp(margin / max(p.extents_blend.w, 0.01), 0.0, 1.0);
            let uv = dir_to_equirect_uv(n, 0.0);
            let irr = textureSampleLevel(probe_env_tex, env_hdri_sampler, uv, i32(p.probe_info.x + 0.5), 4.0).rgb * p.center_intensity.w;
            let indoor_w = select(w, 1.0, p.probe_info.z > 0.5 && w > 0.05);
            return vec4<f32>(irr, indoor_w);
        }
    }
    return vec4<f32>(0.0);
}

@fragment
fn fs_main(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let dndx = dpdx(in.world_normal);
    let dndy = dpdy(in.world_normal);
    let spec_aa_var = clamp(dot(dndx, dndx) + dot(dndy, dndy), 0.0, 0.35) * 0.22;
    let raw_n_len2 = dot(in.world_normal, in.world_normal);
    let orig_gn = select(vec3<f32>(0.0, 1.0, 0.0), normalize(in.world_normal), raw_n_len2 > 1e-8);
    let gn = select(-orig_gn, orig_gn, is_front);

    var tex_albedo = vec4<f32>(1.0);
    var mr_sample = vec4<f32>(1.0);
    var ao_sample = 1.0;
    var em_tex = vec3<f32>(0.0);
    var n = gn;

    if (mat.tile_params.z > 0.5) {
        let tri_tile = select(vec2<f32>(1.0, 1.0), max(mat.tile_params.xy, vec2<f32>(0.01)), mat.tile_params.x > 0.0001);
        let tri_scale = mat.uv_params.xy / tri_tile;
        let uv_x = vec2<f32>(in.tri_pos.z, -in.tri_pos.y) * tri_scale + mat.uv_params.zw;
        let uv_y = vec2<f32>(in.tri_pos.x, -in.tri_pos.z) * tri_scale + mat.uv_params.zw;
        let uv_z = vec2<f32>(in.tri_pos.x, -in.tri_pos.y) * tri_scale + mat.uv_params.zw;
        let tn = select(vec3<f32>(0.0, 1.0, 0.0), normalize(in.tri_norm), dot(in.tri_norm, in.tri_norm) > 1e-8);
        let pow_w = pow(abs(tn), vec3<f32>(max(mat.tile_params.w, 1.0)));
        let bw = pow_w / max(pow_w.x + pow_w.y + pow_w.z, 1e-5);

        tex_albedo = textureSample(albedo_tex, mat_sampler, uv_x) * bw.x
            + textureSample(albedo_tex, mat_sampler, uv_y) * bw.y
            + textureSample(albedo_tex, mat_sampler, uv_z) * bw.z;
        mr_sample = textureSample(mr_tex, mat_sampler, uv_x) * bw.x
            + textureSample(mr_tex, mat_sampler, uv_y) * bw.y
            + textureSample(mr_tex, mat_sampler, uv_z) * bw.z;
        ao_sample = textureSample(ao_tex, mat_sampler, uv_x).r * bw.x
            + textureSample(ao_tex, mat_sampler, uv_y).r * bw.y
            + textureSample(ao_tex, mat_sampler, uv_z).r * bw.z;
        em_tex = textureSample(emissive_tex, mat_sampler, uv_x).rgb * bw.x
            + textureSample(emissive_tex, mat_sampler, uv_y).rgb * bw.y
            + textureSample(emissive_tex, mat_sampler, uv_z).rgb * bw.z;

        if (mat.flags.z > 0.5) {
            let ns = mat.pbr_params.w;
            let nmx = textureSample(normal_tex, mat_sampler, uv_x).xyz * 2.0 - vec3<f32>(1.0);
            let nmy = textureSample(normal_tex, mat_sampler, uv_y).xyz * 2.0 - vec3<f32>(1.0);
            let nmz = textureSample(normal_tex, mat_sampler, uv_z).xyz * 2.0 - vec3<f32>(1.0);
            let px = vec3<f32>(0.0, -nmx.y * ns, nmx.x * ns);
            let py = vec3<f32>(nmy.x * ns, 0.0, -nmy.y * ns);
            let pz = vec3<f32>(nmz.x * ns, -nmz.y * ns, 0.0);
            let p_local = px * bw.x + py * bw.y + pz * bw.z;
            let nm_z = max(nmx.z * bw.x + nmy.z * bw.y + nmz.z * bw.z, 0.05);
            let ax = select(vec3<f32>(1.0, 0.0, 0.0), normalize(in.tri_ax), dot(in.tri_ax, in.tri_ax) > 1e-8);
            let ay = select(vec3<f32>(0.0, 1.0, 0.0), normalize(in.tri_ay), dot(in.tri_ay, in.tri_ay) > 1e-8);
            let az = select(vec3<f32>(0.0, 0.0, 1.0), normalize(in.tri_az), dot(in.tri_az, in.tri_az) > 1e-8);
            let p_world = ax * p_local.x + ay * p_local.y + az * p_local.z;
            let p_ortho = p_world - orig_gn * dot(orig_gn, p_world);
            let n_cand = gn * nm_z + p_ortho;
            if (dot(n_cand, n_cand) > 1e-6) {
                n = normalize(n_cand);
            }
        }
    } else {
        tex_albedo = textureSample(albedo_tex, mat_sampler, in.uv);
        mr_sample = textureSample(mr_tex, mat_sampler, in.uv);
        ao_sample = textureSample(ao_tex, mat_sampler, in.uv).r;
        em_tex = textureSample(emissive_tex, mat_sampler, in.uv).rgb;
        if (mat.flags.z > 0.5) {
            let nm = textureSample(normal_tex, mat_sampler, in.uv).xyz * 2.0 - vec3<f32>(1.0);
            let t_raw = in.world_tangent.xyz;
            let t_proj = t_raw - orig_gn * dot(orig_gn, t_raw);
            if (dot(t_proj, t_proj) > 1e-6) {
                let t = normalize(t_proj);
                let b = cross(orig_gn, t) * in.world_tangent.w;
                let tbn = mat3x3<f32>(t, b, gn);
                let scaled = vec3<f32>(nm.xy * mat.pbr_params.w, nm.z);
                let n_cand = tbn * scaled;
                if (dot(n_cand, n_cand) > 1e-6) {
                    n = normalize(n_cand);
                }
            }
        }
    }

    let base = tex_albedo * mat.base_color_linear * in.color;
    let alpha_cutoff = mat.flags.x;
    if (alpha_cutoff >= 0.0 && base.a < alpha_cutoff) {
        discard;
    }
    if (base.a < 0.002) {
        discard;
    }

    var out_rgb = base.rgb;
    if (mat.flags.y < 0.5) {
        let wetness = clamp(mat.clay_params.z, 0.0, 1.0);
        let wet_albedo = base.rgb * mix(1.0, 0.72, wetness * (1.0 - clamp(mat.pbr_params.x * mr_sample.b, 0.0, 1.0)));
        let metallic = clamp(mat.pbr_params.x * mr_sample.b, 0.0, 1.0);
        let raw_rough_base = clamp(mat.pbr_params.y * mr_sample.g, 0.045, 1.0);
        let raw_rough = clamp(mix(raw_rough_base, 0.06, wetness * 0.85), 0.045, 1.0);
        let ao = mix(1.0, ao_sample, clamp(mat.pbr_params.z, 0.0, 1.0));

        let to_cam = cam.camera_pos.xyz - in.world_pos;
        let v = select(vec3<f32>(0.0, 0.0, 1.0), normalize(to_cam), dot(to_cam, to_cam) > 1e-8);
        let f0_dielec = mix(0.04, 0.065, wetness);
        let f0 = mix(vec3<f32>(f0_dielec), wet_albedo, metallic);
        let toon_steps = mat.stylize_params.w;
        let is_toon = toon_steps >= 1.5;
        let is_clay = !is_toon && mat.clay_params.y > 0.5;
        let clay_wrap = clamp(mat.clay_params.x, 0.0, 1.0);
        let roughness = select(raw_rough, clamp(sqrt(raw_rough * raw_rough + spec_aa_var), 0.045, 1.0), !is_toon && !is_clay);
        let clearcoat = clamp(max(mat.surface_params.x, wetness * 0.45), 0.0, 1.0);
        let cc_rough = clamp(min(mat.surface_params.y, mix(mat.surface_params.y, 0.06, wetness)), 0.045, 1.0);
        let subsurface = clamp(mat.surface_params.z, 0.0, 1.0);
        let sheen = clamp(mat.surface_params.w, 0.0, 1.0);
        let sss_color = mat.subsurface_color_linear.rgb;

        var lo = vec3<f32>(0.0);
        let sun_ok = cam.sun_dir_int.w > 0.001 && dot(cam.sun_dir_int.xyz, cam.sun_dir_int.xyz) > 1e-6;
        let sun_l = select(vec3<f32>(0.0, 1.0, 0.0), normalize(cam.sun_dir_int.xyz), sun_ok);
        let sun_rad = cam.sun_color_flags.rgb * cam.sun_dir_int.w;
        var sun_shadow = 1.0;
        if (sun_ok) {
            if (cam.sun_color_flags.w > 0.5 && in.receive_shadows > 0.5) {
                sun_shadow = sample_cascade_shadow(in.world_pos, gn, sun_l, in.view_depth, in.clip_position.xy);
                if (cam.fog_end_exposure.z > 0.5 && sun_shadow > 0.05) {
                    sun_shadow = sun_shadow * sample_contact_shadow(in.world_pos, gn, sun_l);
                }
            }
            if (is_toon) {
                sun_shadow = smoothstep(0.38, 0.56, sun_shadow);
            } else if (!is_clay) {
                lo = lo + eval_pbr_light(n, v, sun_l, sun_rad, wet_albedo, metallic, roughness, f0, 0.0, sun_shadow);
                lo = lo + eval_clearcoat_light(n, v, sun_l, sun_rad, cc_rough, clearcoat, sun_shadow);
                lo = lo + eval_subsurface_bleed(n, sun_l, sun_rad * sun_shadow, wet_albedo, sss_color, subsurface);
                if (clay_wrap > 0.01) {
                    let band_x = (dot(n, sun_l) + 0.05) * 4.0;
                    let sss_band = exp(-band_x * band_x) * sun_shadow;
                    lo = lo + wet_albedo * sun_rad * vec3<f32>(1.12, 0.58, 0.36) * (sss_band * clay_wrap * 0.22);
                }
            } else {
                lo = lo + eval_subsurface_bleed(n, sun_l, sun_rad * sun_shadow, wet_albedo, sss_color, subsurface * 0.65);
            }
        }

        let lcount = min(lights.count.x, 64u);
        for (var i = 0u; i < lcount; i = i + 1u) {
            let lgt = lights.items[i];
            let kind = u32(lgt.dir_kind.w + 0.5);
            if (kind == 0u) {
                let ld = normalize(-lgt.dir_kind.xyz);
                if (is_toon) {
                    let fill_n = max(dot(n, ld), 0.0);
                    lo = lo + base.rgb * lgt.color_int.rgb * (fill_n * 0.26);
                } else if (is_clay) {
                    let fill_w = clamp((dot(n, ld) + clay_wrap) / (1.0 + clay_wrap), 0.0, 1.0);
                    lo = lo + base.rgb * lgt.color_int.rgb * (fill_w * 0.38);
                } else {
                    lo = lo + eval_pbr_light(n, v, ld, lgt.color_int.rgb, base.rgb, metallic, roughness, f0, 0.0, 1.0);
                    lo = lo + eval_clearcoat_light(n, v, ld, lgt.color_int.rgb, cc_rough, clearcoat, 1.0);
                    lo = lo + eval_subsurface_bleed(n, ld, lgt.color_int.rgb, base.rgb, sss_color, subsurface);
                }
            } else if (kind == 3u) {
                let l_norm = normalize(lgt.dir_kind.xyz);
                let l_right = lgt.area_right_hw.xyz;
                let l_up = lgt.area_up_hh.xyz;
                let hw = max(lgt.area_right_hw.w, 0.02);
                let hh = max(lgt.area_up_hh.w, 0.02);
                let range = max(lgt.pos_range.w, 0.01);
                let rel = in.world_pos - lgt.pos_range.xyz;
                let side_dot = dot(rel, l_norm);
                let double_sided = lgt.color_int.w > 0.5;
                if (side_dot > 0.0 || double_sided) {
                    let cx = clamp(dot(rel, l_right), -hw, hw);
                    let cy = clamp(dot(rel, l_up), -hh, hh);
                    let p_diff = lgt.pos_range.xyz + l_right * cx + l_up * cy;
                    let to_diff = p_diff - in.world_pos;
                    let dist_d = length(to_diff);
                    if (dist_d < range) {
                        let ld = to_diff / max(dist_d, 0.0001);
                        let ratio = clamp(dist_d / range, 0.0, 1.0);
                        let area_scale = clamp((hw * hh) * 1.4 + 0.5, 0.5, 6.0);
                        let falloff = pow(1.0 - ratio * ratio, 2.0) / max(dist_d * dist_d + 0.75, 0.75);
                        let facing_l = select(max(dot(-ld, l_norm), 0.0), abs(dot(-ld, l_norm)), double_sided);
                        var area_shadow = 1.0;
                        if (lgt.spot_params.y >= 0.0 && in.receive_shadows > 0.5) {
                            area_shadow = sample_local_shadow_layer(
                                in.world_pos,
                                gn,
                                ld,
                                u32(lgt.spot_params.y + 0.5),
                                lgt.spot_params.z,
                                in.clip_position.xy,
                            );
                        }
                        let rad_diff = lgt.color_int.rgb * (falloff * facing_l * area_scale * 2.5 * area_shadow);

                        let r_ray = reflect(-v, n);
                        let r_den = dot(r_ray, l_norm);
                        var p_spec = p_diff;
                        if (abs(r_den) > 0.001) {
                            let t_plane = dot(lgt.pos_range.xyz - in.world_pos, l_norm) / r_den;
                            if (t_plane > 0.0) {
                                let hit_p = in.world_pos + r_ray * t_plane - lgt.pos_range.xyz;
                                let sx = clamp(dot(hit_p, l_right), -hw, hw);
                                let sy = clamp(dot(hit_p, l_up), -hh, hh);
                                p_spec = lgt.pos_range.xyz + l_right * sx + l_up * sy;
                            }
                        }
                        let to_spec = p_spec - in.world_pos;
                        let dist_s = max(length(to_spec), 0.05);
                        let l_spec = to_spec / dist_s;
                        let rad_spec = lgt.color_int.rgb * (falloff * max(facing_l, 0.25) * area_scale * 2.5);

                        if (is_toon) {
                            let p_n = quantize_toon(max(dot(n, ld), 0.0), toon_steps);
                            lo = lo + base.rgb * rad_diff * (p_n * (0.85 / PI));
                        } else if (is_clay) {
                            let p_w = clamp((dot(n, ld) + clay_wrap) / (1.0 + clay_wrap), 0.0, 1.0);
                            lo = lo + base.rgb * rad_diff * (p_w * (0.75 / PI));
                        } else {
                            let ndotl_d = max(dot(n, ld), 0.0);
                            let kd_only = (vec3<f32>(1.0) - fresnel_schlick(max(dot(n, v), 0.0), f0)) * (1.0 - metallic);
                            lo = lo + (kd_only * base.rgb / PI) * rad_diff * ndotl_d;

                            let area_r = max(hw, hh) * 0.55;
                            let alpha_eff = clamp(roughness + area_r / (2.0 * dist_s), roughness, 1.0);
                            let norm_e = (roughness / alpha_eff) * (roughness / alpha_eff);
                            let ndotl_s = max(dot(n, l_spec), 0.0);
                            if (ndotl_s > 0.0001) {
                                let v_plus_l = v + l_spec;
                                let h = select(n, normalize(v_plus_l), dot(v_plus_l, v_plus_l) > 1e-6);
                                let ndoth = max(dot(n, h), 0.0);
                                let ndotv = max(dot(n, v), 0.001);
                                let hdotv = max(dot(h, v), 0.0);
                                let ndf = distribution_ggx(ndoth, alpha_eff);
                                let g = geometry_smith(ndotv, ndotl_s, alpha_eff);
                                let f = fresnel_schlick(hdotv, f0);
                                let spec = ((ndf * g * f) / max(4.0 * ndotv * ndotl_s, 0.0001)) * norm_e;
                                lo = lo + spec * rad_spec * ndotl_s;
                            }
                            lo = lo + eval_subsurface_bleed(n, ld, rad_diff, base.rgb, sss_color, subsurface);
                        }
                    }
                }
            } else {
                let to_l = lgt.pos_range.xyz - in.world_pos;
                let dist = length(to_l);
                let range = max(lgt.pos_range.w, 0.01);
                if (dist < range) {
                    let ld = to_l / max(dist, 0.0001);
                    let ratio = clamp(dist / range, 0.0, 1.0);
                    let falloff = pow(1.0 - ratio * ratio, 2.0) / max(dist * dist + 1.0, 1.0);
                    var spot_att = 1.0;
                    if (kind == 2u) {
                        let cos_ang = dot(-ld, normalize(lgt.dir_kind.xyz));
                        let inner_c = lgt.color_int.w;
                        let outer_c = lgt.spot_params.x;
                        if (cos_ang <= outer_c) {
                            continue;
                        }
                        spot_att = clamp((cos_ang - outer_c) / max(inner_c - outer_c, 1e-6), 0.0, 1.0);
                    }
                    var l_shadow = 1.0;
                    if (lgt.spot_params.y >= 0.0 && in.receive_shadows > 0.5) {
                        let slot = u32(lgt.spot_params.y + 0.5);
                        if (kind == 2u) {
                            l_shadow = sample_local_shadow_layer(
                                in.world_pos,
                                gn,
                                ld,
                                slot,
                                lgt.spot_params.z,
                                in.clip_position.xy,
                            );
                        } else if (kind == 1u) {
                            l_shadow = sample_local_shadow_point(
                                in.world_pos,
                                lgt.pos_range.xyz,
                                gn,
                                ld,
                                slot,
                                lgt.spot_params.z,
                                in.clip_position.xy,
                            );
                        }
                    }
                    let rad = lgt.color_int.rgb * (falloff * spot_att * 4.0);
                    if (is_toon) {
                        let p_n = quantize_toon(max(dot(n, ld), 0.0) * l_shadow, toon_steps);
                        lo = lo + base.rgb * rad * (p_n * (0.85 / PI));
                    } else if (is_clay) {
                        let p_w = clamp((dot(n, ld) + clay_wrap) / (1.0 + clay_wrap), 0.0, 1.0) * mix(0.28, 1.0, l_shadow);
                        lo = lo + base.rgb * rad * (p_w * (0.75 / PI));
                    } else {
                        lo = lo + eval_pbr_light(n, v, ld, rad, base.rgb, metallic, roughness, f0, 0.0, l_shadow);
                        lo = lo + eval_clearcoat_light(n, v, ld, rad, cc_rough, clearcoat, l_shadow);
                        lo = lo + eval_subsurface_bleed(n, ld, rad * l_shadow, base.rgb, sss_color, subsurface);
                    }
                }
            }
        }

        let screen_uv = clamp(in.clip_position.xy * cam.viewport_params.zw, vec2<f32>(0.0), vec2<f32>(1.0));
        let gtao = textureSample(gtao_tex, gtao_sampler, screen_uv).r;
        let gtao_weight = select(0.75, 0.42, is_toon || is_clay);
        let indirect_ao = ao * mix(1.0, gtao, gtao_weight);
        let bounce_tint = mix(vec3<f32>(0.84, 0.76, 0.72), vec3<f32>(1.0), indirect_ao);

        let r_dir = reflect(-v, n);
        let n_dot_v = max(dot(n, v), 0.0);
        let f_ibl = fresnel_schlick(n_dot_v, f0);
        let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
        let sky_irr = sample_sky_ibl(n) * cam.ambient_ibl.w + cam.ambient_ibl.rgb;
        let sky_spec = sample_sky_ibl_spec(r_dir, n, roughness, sun_l, sun_rad, sun_ok) * cam.ambient_ibl.w;
        let p_diff = eval_reflection_probes_diffuse(in.world_pos, n);
        let p_spec = eval_reflection_probes(in.world_pos, n, r_dir, roughness);
        let irr = mix(sky_irr, p_diff.rgb + cam.ambient_ibl.rgb, p_diff.a);
        let spec_env = mix(sky_spec, p_spec.rgb, p_spec.a);
        let env_brdf = env_brdf_approx(roughness, n_dot_v, f0);
        let effective_ao = mix(0.20, 1.0, indirect_ao);
        var ambient = (kd_ibl * wet_albedo * irr * bounce_tint + env_brdf * spec_env) * effective_ao;
        if (clearcoat > 0.001 && !is_toon && !is_clay) {
            let cc_env = sample_sky_ibl_spec(r_dir, n, cc_rough, sun_l, sun_rad, sun_ok) * cam.ambient_ibl.w;
            let cc_brdf = env_brdf_approx(cc_rough, n_dot_v, vec3<f32>(0.04));
            ambient = ambient * (1.0 - clearcoat * 0.25) + cc_brdf * cc_env * clearcoat * indirect_ao;
        }
        if (sheen > 0.001) {
            let sheen_fres = pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 3.0);
            let sheen_tint = mix(vec3<f32>(1.0), base.rgb, 0.45);
            let sheen_light = irr * 0.55 + select(vec3<f32>(0.0), sun_rad * sun_shadow * clamp(dot(n, sun_l) * 0.5 + 0.5, 0.0, 1.0) * 0.35, sun_ok);
            ambient = ambient + sheen_tint * sheen_light * (sheen_fres * sheen * indirect_ao);
        }
        if (is_toon) {
            let raw_ndotl = select(1.0, max(dot(n, sun_l), 0.0), sun_ok);
            let wrapped_ndotl = clamp(raw_ndotl * 0.86 + 0.14, 0.0, 1.0);
            let toon_l = quantize_toon(wrapped_ndotl * sun_shadow, toon_steps);
            let shadow_tint = mat.shadow_tint_params.rgb;
            let cel_tint = mix(shadow_tint, vec3<f32>(1.0), toon_l);
            let sky_base = sample_sky_ibl(vec3<f32>(0.0, 0.35, 0.0)) * cam.ambient_ibl.w + cam.ambient_ibl.rgb;
            let key_energy = select(sky_base * 0.90, sun_rad * (1.42 / PI) + sky_base * 0.24, sun_ok);
            let toon_ao = mix(1.0, indirect_ao, 0.42);
            let gloss = clamp(1.0 - roughness, 0.0, 1.0);
            let v_plus_l = v + sun_l;
            let h = select(n, normalize(v_plus_l), dot(v_plus_l, v_plus_l) > 1e-6);
            let n_dot_h = max(dot(n, h), 0.0);
            let spec_thresh = mix(0.992, mix(0.95, 0.88, metallic), roughness);
            let spec_band = smoothstep(spec_thresh - 0.010, spec_thresh + 0.010, n_dot_h);
            let spec_lit_gate = smoothstep(0.15, 0.35, toon_l);
            let dielec_spec = smoothstep(0.55, 0.10, roughness) * 0.35;
            let metal_spec = gloss * gloss * 1.05;
            let spec_amp = mix(dielec_spec, metal_spec, metallic);
            let spec_col = mix(vec3<f32>(1.0), base.rgb, metallic);
            let spec_toon = select(vec3<f32>(0.0), spec_col * (spec_band * spec_amp * spec_lit_gate) * sun_rad, sun_ok);
            let spec_env_toon = env_brdf * spec_env * mix(0.10, 0.65, metallic);
            ambient = (base.rgb * cel_tint * key_energy + spec_toon + spec_env_toon) * toon_ao;
        } else if (is_clay) {
            let raw_ndotl = select(1.0, dot(n, sun_l), sun_ok);
            let raw_ndotl_pos = max(raw_ndotl, 0.0);
            let wrap_ndotl = clamp((raw_ndotl + clay_wrap) / (1.0 + clay_wrap), 0.0, 1.0);
            let clay_lit = clamp(pow(wrap_ndotl, 1.12) * mix(0.28, 1.0, sun_shadow), 0.0, 1.0);
            let shadow_tint = select(vec3<f32>(0.54, 0.57, 0.65), mat.shadow_tint_params.rgb, mat.shadow_tint_params.w > 0.5);
            let clay_tint = mix(shadow_tint, vec3<f32>(1.0), clay_lit) * mix(shadow_tint, vec3<f32>(1.0), mix(1.0, indirect_ao, 0.38));
            let sky_base = sample_sky_ibl(vec3<f32>(0.0, 0.35, 0.0)) * cam.ambient_ibl.w + cam.ambient_ibl.rgb;
            let clay_key = select(irr * 0.95, sun_rad * (1.22 / PI) + sky_base * 0.30, sun_ok);
            let clay_ao = mix(1.0, indirect_ao, 0.62);
            let clay_rough = clamp(roughness, 0.24, 0.96);
            let v_plus_l = v + sun_l;
            let h = select(n, normalize(v_plus_l), dot(v_plus_l, v_plus_l) > 1e-6);
            let n_dot_h = max(dot(n, h), 0.0);
            let h_dot_v = max(dot(h, v), 0.0);
            let ndf = distribution_ggx(n_dot_h, clay_rough);
            let g = geometry_smith(max(n_dot_v, 0.001), max(raw_ndotl_pos, 0.001), clay_rough);
            let f = fresnel_schlick(h_dot_v, f0);
            let spec_gate = smoothstep(0.05, 0.45, clay_lit) * mix(0.26, 0.72, 1.0 - clay_rough);
            let spec_clay = select(
                vec3<f32>(0.0),
                ((ndf * g * f) / max(4.0 * max(n_dot_v, 0.001) * max(raw_ndotl_pos, 0.001), 0.001)) * raw_ndotl_pos * sun_rad * spec_gate * 0.45,
                sun_ok && raw_ndotl_pos > 0.001
            );
            let terminator = exp(-pow((raw_ndotl + 0.04) * 3.8, 2.0)) * clay_wrap;
            let warm_tint = clay_tint * mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.90, 0.80), terminator * 0.45);
            let spec_env_clay = env_brdf * spec_env * mix(0.18, 0.65, metallic);
            ambient = (base.rgb * warm_tint * clay_key + spec_clay + spec_env_clay) * clay_ao;
        }

        let emissive = em_tex * mat.emissive_linear_strength.rgb * mat.emissive_linear_strength.w;
        out_rgb = ambient + lo + emissive;
        let rim_color = mat.stylize_params.rgb;
        if (dot(rim_color, vec3<f32>(1.0)) > 0.0001) {
            let fres = clamp(1.0 - n_dot_v, 0.0, 1.0);
            var rim = pow(fres, 3.0);
            if (is_toon) {
                let rim_gate = select(
                    1.0,
                    mix(0.28, 1.0, clamp(dot(n, sun_l) * 0.5 + 0.5, 0.0, 1.0)),
                    sun_ok
                );
                rim = smoothstep(0.56, 0.66, fres) * rim_gate;
            } else if (is_clay) {
                let rim_gate = select(
                    1.0,
                    mix(0.35, 1.0, clamp(dot(n, sun_l) * 0.5 + 0.5, 0.0, 1.0)),
                    sun_ok
                );
                rim = pow(fres, 2.6) * rim_gate;
            }
            out_rgb = out_rgb + rim_color * rim;
        }
    }

    if (cam.sky_horizon.w > 0.5) {
        let dist = length(cam.camera_pos.xyz - in.world_pos);
        let start = cam.fog_color_range.w;
        let end = max(cam.fog_end_exposure.x, start + 0.1);
        let lin_fog = clamp((dist - start) / (end - start), 0.0, 1.0);
        let h_falloff = max(cam.hdri_params.z, 0.0);
        let h_base = cam.hdri_params.w;
        var h_factor = 1.0;
        if (h_falloff > 0.0001) {
            let avg_h = max(0.5 * (cam.camera_pos.y + in.world_pos.y) - h_base, 0.0);
            h_factor = exp(-h_falloff * avg_h);
        }
        let exp_fog = 1.0 - exp(-max(dist - start, 0.0) * cam.sky_ground.w * h_factor);
        let fog_f = clamp(max(lin_fog * 0.6 * h_factor, exp_fog), 0.0, 1.0);
        out_rgb = mix(out_rgb, cam.fog_color_range.rgb, fog_f);
    }

    return vec4<f32>(out_rgb, base.a);
}
