struct PrefilterUniform {
    roughness_mip: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> pre_u: PrefilterUniform;

@group(0) @binding(1)
var src_cube: texture_2d_array<f32>;

@group(0) @binding(2)
var src_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

const PI: f32 = 3.14159265359;

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var out: VsOut;
    let x = f32(i32(vid & 1u) * 4 - 1);
    let y = f32(i32(vid & 2u) * 2 - 1);
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn equirect_uv_to_dir(uv: vec2<f32>) -> vec3<f32> {
    let phi = (uv.x - 0.5) * 2.0 * PI;
    let theta = clamp(uv.y, 0.001, 0.999) * PI;
    let st = sin(theta);
    return vec3<f32>(cos(phi) * st, cos(theta), sin(phi) * st);
}

fn sample_cube_array(dir: vec3<f32>) -> vec3<f32> {
    let ad = abs(dir);
    var layer = 0;
    var uv = vec2<f32>(0.5);
    if (ad.x >= ad.y && ad.x >= ad.z) {
        let ma = max(ad.x, 1e-6);
        if (dir.x >= 0.0) {
            layer = 0;
            uv = vec2<f32>(-dir.z / ma, -dir.y / ma);
        } else {
            layer = 1;
            uv = vec2<f32>(dir.z / ma, -dir.y / ma);
        }
    } else if (ad.y >= ad.x && ad.y >= ad.z) {
        let ma = max(ad.y, 1e-6);
        if (dir.y >= 0.0) {
            layer = 2;
            uv = vec2<f32>(dir.x / ma, dir.z / ma);
        } else {
            layer = 3;
            uv = vec2<f32>(dir.x / ma, -dir.z / ma);
        }
    } else {
        let ma = max(ad.z, 1e-6);
        if (dir.z >= 0.0) {
            layer = 4;
            uv = vec2<f32>(dir.x / ma, -dir.y / ma);
        } else {
            layer = 5;
            uv = vec2<f32>(-dir.x / ma, -dir.y / ma);
        }
    }
    let tex_uv = clamp(uv * 0.5 + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
    return max(textureSampleLevel(src_cube, src_sampler, tex_uv, layer, 0.0).rgb, vec3<f32>(0.0));
}

fn radical_inverse_vdc(bits_in: u32) -> f32 {
    var bits = bits_in;
    bits = (bits << 16u) | (bits >> 16u);
    bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
    bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
    bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
    bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
    return f32(bits) * 2.3283064365386963e-10;
}

fn importance_sample_ggx(xi: vec2<f32>, n: vec3<f32>, roughness: f32) -> vec3<f32> {
    let a = max(roughness * roughness, 0.0025);
    let phi = 2.0 * PI * xi.x;
    let cos_theta = sqrt((1.0 - xi.y) / max(1.0 + (a * a - 1.0) * xi.y, 1e-6));
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    let h = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tangent = normalize(cross(up, n));
    let bitangent = cross(n, tangent);
    return normalize(tangent * h.x + bitangent * h.y + n * h.z);
}

@fragment
fn fs_prefilter(in: VsOut) -> @location(0) vec4<f32> {
    let n = equirect_uv_to_dir(in.uv);
    let roughness = clamp(pre_u.roughness_mip.x, 0.0, 1.0);
    if (roughness < 0.02) {
        return vec4<f32>(min(sample_cube_array(n), vec3<f32>(16.0)), 1.0);
    }

    let sample_count = 32u;
    var prefiltered = vec3<f32>(0.0);
    var total_weight = 0.0;
    for (var i = 0u; i < sample_count; i = i + 1u) {
        let xi = vec2<f32>(f32(i) / f32(sample_count), radical_inverse_vdc(i));
        let h = importance_sample_ggx(xi, n, roughness);
        let l = normalize(2.0 * dot(n, h) * h - n);
        let ndotl = max(dot(n, l), 0.0);
        if (ndotl > 0.0) {
            let c = min(sample_cube_array(l), vec3<f32>(16.0));
            prefiltered = prefiltered + c * ndotl;
            total_weight = total_weight + ndotl;
        }
    }
    return vec4<f32>(prefiltered / max(total_weight, 1e-4), 1.0);
}
