use flopr_core::MaterialPattern3D;

pub(crate) struct ProceduralPbrSet {
    pub size: u32,
    pub albedo_rgba: Vec<u8>,
    pub normal_rgba: Vec<u8>,
    pub mr_rgba: Vec<u8>,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
fn hash_2d_wrapped(ix: i32, iy: i32, period: i32, seed: u32) -> f32 {
    let wx = ix.rem_euclid(period) as u32;
    let wy = iy.rem_euclid(period) as u32;
    let h = hash_u32(wx.wrapping_mul(374_761_393) ^ wy.wrapping_mul(668_265_263) ^ seed);
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn hash_2d_vec(ix: i32, iy: i32, period: i32, seed: u32) -> (f32, f32) {
    let a = hash_2d_wrapped(ix, iy, period, seed);
    let b = hash_2d_wrapped(ix, iy, period, seed ^ 0x9E37_79B9);
    (a, b)
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn tile_noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = smooth(x - ix as f32);
    let fy = smooth(y - iy as f32);
    let a = hash_2d_wrapped(ix, iy, period, seed);
    let b = hash_2d_wrapped(ix + 1, iy, period, seed);
    let c = hash_2d_wrapped(ix, iy + 1, period, seed);
    let d = hash_2d_wrapped(ix + 1, iy + 1, period, seed);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fy)
}

fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut p = base_period.max(2);
    for o in 0..octaves {
        sum += amp * tile_noise(u, v, p, seed.wrapping_add(o * 1013));
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

fn tile_voronoi(u: f32, v: f32, cells: i32, seed: u32) -> (f32, f32, f32) {
    let x = u * cells as f32;
    let y = v * cells as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let mut d1 = 8.0_f32;
    let mut d2 = 8.0_f32;
    let mut cell_id = 0.0_f32;

    for oy in -1..=1 {
        for ox in -1..=1 {
            let (jx, jy) = hash_2d_vec(ix + ox, iy + oy, cells, seed);
            let px = ox as f32 + jx * 0.78 + 0.11 - fx;
            let py = oy as f32 + jy * 0.78 + 0.11 - fy;
            let dist = (px * px + py * py).sqrt();
            if dist < d1 {
                d2 = d1;
                d1 = dist;
                cell_id = jx;
            } else if dist < d2 {
                d2 = dist;
            }
        }
    }
    (d1, d2, cell_id)
}

#[derive(Clone, Copy)]
struct SamplePx {
    albedo: [f32; 3],
    height: f32,
    rough: f32,
}

fn eval_grass(u: f32, v: f32) -> SamplePx {
    let macro_n = tile_fbm(u, v, 6, 4, 11);
    let blades = tile_fbm(u * 3.0, v * 0.75, 16, 3, 29);
    let micro = tile_noise(u, v, 64, 71);
    let mix_g = 0.65 * blades + 0.25 * macro_n + 0.10 * micro;
    let height = blades * 0.65 + macro_n * 0.25 + micro * 0.10;
    let albedo = [
        lerp(0.78, 0.94, mix_g),
        lerp(0.84, 1.00, mix_g),
        lerp(0.74, 0.89, macro_n),
    ];
    let rough = lerp(0.82, 0.96, 1.0 - blades * 0.6);
    SamplePx { albedo, height, rough }
}

fn eval_stone(u: f32, v: f32) -> SamplePx {
    let base = tile_fbm(u, v, 6, 4, 103);
    let strata = tile_fbm(u * 0.8 + base * 0.12, v * 1.4, 8, 3, 149);
    let (d1, d2, cid) = tile_voronoi(u, v, 5, 211);
    let edge = ((d2 - d1) * 5.5).clamp(0.0, 1.0);
    let crack = (1.0 - smooth((edge / 0.35).clamp(0.0, 1.0))) * 0.28;
    let height = (base * 0.55 + strata * 0.35 + cid * 0.10 - crack).clamp(0.0, 1.0);
    let shade = lerp(0.76, 0.98, height);
    let warm = (strata - 0.5) * 0.04;
    let albedo = [
        (shade + warm).clamp(0.68, 1.0),
        shade.clamp(0.68, 1.0),
        (shade - warm * 0.8).clamp(0.68, 1.0),
    ];
    let rough = lerp(0.72, 0.92, 1.0 - height * 0.6 + crack);
    SamplePx { albedo, height, rough }
}

fn eval_brick(u: f32, v: f32) -> SamplePx {
    let cols = 4.0_f32;
    let rows = 8.0_f32;
    let ry = (v * rows).floor() as i32;
    let stagger = if ry.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
    let gx = u * cols + stagger;
    let gy = v * rows;
    let bx = gx.floor() as i32;
    let fx = gx - bx as f32;
    let fy = gy - ry as f32;

    let mortar_x = 0.055_f32;
    let mortar_y = 0.095_f32;
    let dx = fx.min(1.0 - fx);
    let dy = fy.min(1.0 - fy);
    let mx = smooth((dx / mortar_x).clamp(0.0, 1.0));
    let my = smooth((dy / mortar_y).clamp(0.0, 1.0));
    let brick_mask = mx * my;

    let cell_rand = hash_2d_wrapped(bx, ry, cols as i32, 307);
    let grain = tile_fbm(u, v, 12, 3, 331);
    let height = lerp(0.12, 0.85 + grain * 0.15, brick_mask);

    let brick_tone = lerp(0.82, 0.99, cell_rand * 0.65 + grain * 0.35);
    let mortar_tone = 0.72 + grain * 0.08;
    let r = lerp(mortar_tone, brick_tone, brick_mask);
    let g = lerp(mortar_tone, brick_tone * 0.95, brick_mask);
    let b = lerp(mortar_tone, brick_tone * 0.91, brick_mask);

    let rough = lerp(0.95, 0.75 + grain * 0.12, brick_mask);
    SamplePx {
        albedo: [r, g, b],
        height,
        rough,
    }
}

fn eval_wood(u: f32, v: f32) -> SamplePx {
    let planks = 5.0_f32;
    let py = (v * planks).floor() as i32;
    let fy = v * planks - py as f32;
    let joint = (fy.min(1.0 - fy) / 0.045).clamp(0.0, 1.0);
    let plank_mask = smooth(joint);

    let plank_var = hash_2d_wrapped(0, py, planks as i32, 409);
    let grain_warp = tile_fbm(u, v, 4, 3, 433) * 0.28;
    let ring = ((v * 26.0 + grain_warp * 10.0 + plank_var * 3.1).sin() * 0.5 + 0.5).powf(1.3);
    let streak = tile_fbm(u * 0.5, v * 3.0, 8, 3, 461);

    let height = lerp(0.10, 0.65 + ring * 0.25 + streak * 0.10, plank_mask);
    let tone = lerp(0.77, 0.99, ring * 0.55 + plank_var * 0.25 + streak * 0.20);
    let seam_mul = lerp(0.74, 1.0, plank_mask);
    let albedo = [
        tone * seam_mul,
        tone * 0.95 * seam_mul,
        tone * 0.89 * seam_mul,
    ];
    let rough = lerp(0.78, 0.55 + (1.0 - ring) * 0.18, plank_mask);
    SamplePx { albedo, height, rough }
}

fn eval_metal(u: f32, v: f32) -> SamplePx {
    let brush = tile_fbm(u * 0.35, v * 4.0, 12, 3, 503);
    let micro = tile_noise(u, v, 32, 541);
    let edge_u = u.min(1.0 - u);
    let edge_v = v.min(1.0 - v);
    let seam = smooth((edge_u.min(edge_v) / 0.025).clamp(0.0, 1.0));
    let height = lerp(0.25, 0.62 + brush * 0.24 + micro * 0.08, seam);
    let tone = lerp(0.84, 1.00, brush * 0.7 + micro * 0.3) * lerp(0.78, 1.0, seam);
    let rough = lerp(0.48, 0.28 + brush * 0.16, seam);
    SamplePx {
        albedo: [tone, tone, tone * 1.01_f32.min(1.0)],
        height,
        rough,
    }
}

fn eval_sand(u: f32, v: f32) -> SamplePx {
    let warp = tile_fbm(u, v, 4, 3, 601) * 0.22;
    let ripple = (((u * 6.0 + v * 2.0 + warp * 5.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5)
        .powf(1.1);
    let grain = tile_noise(u, v, 64, 631);
    let height = (ripple * 0.78 + grain * 0.22).clamp(0.0, 1.0);
    let tone = lerp(0.83, 1.0, height * 0.75 + grain * 0.25);
    let rough = lerp(0.85, 0.96, 1.0 - grain * 0.5);
    SamplePx {
        albedo: [tone, tone * 0.97, tone * 0.91],
        height,
        rough,
    }
}

fn eval_snow(u: f32, v: f32) -> SamplePx {
    let drift = tile_fbm(u * 0.8, v * 1.2, 4, 4, 701);
    let sparkle = tile_noise(u, v, 48, 733);
    let height = (drift * 0.85 + sparkle * 0.15).clamp(0.0, 1.0);
    let tone = lerp(0.87, 1.0, height);
    let rough = lerp(0.85, 0.65, sparkle);
    SamplePx {
        albedo: [tone * 0.97, tone * 0.99, tone],
        height,
        rough,
    }
}

fn eval_cobble(u: f32, v: f32) -> SamplePx {
    let (d1, d2, cid) = tile_voronoi(u, v, 6, 809);
    let edge = ((d2 - d1) * 4.5).clamp(0.0, 1.0);
    let stone_mask = smooth((edge / 0.26).clamp(0.0, 1.0));
    let dome = (1.0 - (d1 * 1.4).clamp(0.0, 1.0)).powf(0.65);
    let grain = tile_fbm(u, v, 10, 3, 829);
    let height = lerp(0.10, 0.52 + dome * 0.35 + grain * 0.13, stone_mask);
    let stone_tone = lerp(0.76, 0.99, cid * 0.55 + dome * 0.3 + grain * 0.15);
    let mortar_tone = 0.69 + grain * 0.08;
    let tone = lerp(mortar_tone, stone_tone, stone_mask);
    let rough = lerp(0.92, 0.72 + (1.0 - dome) * 0.15, stone_mask);
    SamplePx {
        albedo: [tone, tone * 0.99, tone * 0.96],
        height,
        rough,
    }
}

fn eval_grid(u: f32, v: f32) -> SamplePx {
    let grain = tile_noise(u, v, 32, 907) * 0.05;
    let major = u.min(1.0 - u).min(v.min(1.0 - v));
    let minor_u = (u * 4.0).fract();
    let minor_v = (v * 4.0).fract();
    let minor = minor_u.min(1.0 - minor_u).min(minor_v.min(1.0 - minor_v));

    let major_line = 1.0 - smooth((major / 0.022).clamp(0.0, 1.0));
    let minor_line = (1.0 - smooth((minor / 0.028).clamp(0.0, 1.0))) * 0.55;
    let line = major_line.max(minor_line);

    let height = 0.72 - line * 0.28 + grain;
    let tone = lerp(0.95, 0.72, line) - grain * 0.5;
    let rough = lerp(0.62, 0.75, line);
    SamplePx {
        albedo: [tone, tone, tone],
        height,
        rough,
    }
}

fn eval_fabric(u: f32, v: f32) -> SamplePx {
    let threads = 28.0_f32;
    let gx = u * threads;
    let gy = v * threads;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let fx = gx - ix as f32;
    let fy = gy - iy as f32;

    let dx = (fx - 0.5).abs() * 2.0;
    let dy = (fy - 0.5).abs() * 2.0;
    let warp_crown = (1.0 - dx * dx).max(0.0);
    let weft_crown = (1.0 - dy * dy).max(0.0);
    let parity = (ix + iy).rem_euclid(2);
    let over_warp = if parity == 0 {
        lerp(weft_crown * 0.45, warp_crown, 0.72)
    } else {
        lerp(warp_crown * 0.45, weft_crown, 0.72)
    };
    let slub = tile_fbm(u * 1.5, v * 1.5, 8, 3, 977);
    let micro = tile_noise(u, v, 64, 991);
    let height = (0.30 + over_warp * 0.58 + (slub - 0.5) * 0.14 + (micro - 0.5) * 0.06).clamp(0.0, 1.0);
    let tone = lerp(0.84, 1.0, height * 0.68 + slub * 0.32);
    let rough = lerp(0.95, 0.82, over_warp * 0.65 + micro * 0.35);
    SamplePx {
        albedo: [tone, tone * 0.99, tone * 0.97],
        height,
        rough,
    }
}

fn eval_pattern(pattern: MaterialPattern3D, u: f32, v: f32) -> SamplePx {
    match pattern {
        MaterialPattern3D::Grass => eval_grass(u, v),
        MaterialPattern3D::Stone => eval_stone(u, v),
        MaterialPattern3D::Brick => eval_brick(u, v),
        MaterialPattern3D::Wood => eval_wood(u, v),
        MaterialPattern3D::Metal => eval_metal(u, v),
        MaterialPattern3D::Sand => eval_sand(u, v),
        MaterialPattern3D::Snow => eval_snow(u, v),
        MaterialPattern3D::Cobble => eval_cobble(u, v),
        MaterialPattern3D::Grid => eval_grid(u, v),
        MaterialPattern3D::Fabric => eval_fabric(u, v),
        MaterialPattern3D::None => SamplePx {
            albedo: [1.0, 1.0, 1.0],
            height: 0.5,
            rough: 1.0,
        },
    }
}

fn normal_strength_for(pattern: MaterialPattern3D) -> f32 {
    match pattern {
        MaterialPattern3D::Grass => 3.5,
        MaterialPattern3D::Stone => 6.0,
        MaterialPattern3D::Brick => 8.0,
        MaterialPattern3D::Wood => 4.8,
        MaterialPattern3D::Metal => 3.0,
        MaterialPattern3D::Sand => 3.8,
        MaterialPattern3D::Snow => 3.2,
        MaterialPattern3D::Cobble => 8.5,
        MaterialPattern3D::Grid => 4.2,
        MaterialPattern3D::Fabric => 2.8,
        MaterialPattern3D::None => 0.0,
    }
}

pub(crate) fn generate_pattern_textures(
    pattern: MaterialPattern3D,
    size: u32,
) -> ProceduralPbrSet {
    let s = size.max(16) as usize;
    let mut samples = Vec::with_capacity(s * s);
    let inv = 1.0 / s as f32;
    for y in 0..s {
        let v = (y as f32 + 0.5) * inv;
        for x in 0..s {
            let u = (x as f32 + 0.5) * inv;
            samples.push(eval_pattern(pattern, u, v));
        }
    }

    let mut albedo_rgba = vec![255u8; s * s * 4];
    let mut normal_rgba = vec![255u8; s * s * 4];
    let mut mr_rgba = vec![255u8; s * s * 4];
    let strength = normal_strength_for(pattern);

    for y in 0..s {
        let ym = (y + s - 1) % s;
        let yp = (y + 1) % s;
        for x in 0..s {
            let xm = (x + s - 1) % s;
            let xp = (x + 1) % s;
            let idx = y * s + x;
            let px = samples[idx];

            let h_l = samples[y * s + xm].height;
            let h_r = samples[y * s + xp].height;
            let h_u = samples[ym * s + x].height;
            let h_d = samples[yp * s + x].height;

            let nx_raw = (h_l - h_r) * strength;
            let ny_raw = (h_u - h_d) * strength;
            let len = (nx_raw * nx_raw + ny_raw * ny_raw + 1.0).sqrt();
            let nx = nx_raw / len;
            let ny = ny_raw / len;
            let nz = 1.0 / len;

            let o = idx * 4;
            albedo_rgba[o] = (px.albedo[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 1] = (px.albedo[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 2] = (px.albedo[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 3] = 255;

            normal_rgba[o] = ((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 1] = ((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 3] = 255;

            let rough_u8 = (px.rough.clamp(0.04, 1.0) * 255.0).round() as u8;
            mr_rgba[o] = 255;
            mr_rgba[o + 1] = rough_u8;
            mr_rgba[o + 2] = 255;
            mr_rgba[o + 3] = 255;
        }
    }

    ProceduralPbrSet {
        size: s as u32,
        albedo_rgba,
        normal_rgba,
        mr_rgba,
    }
}
