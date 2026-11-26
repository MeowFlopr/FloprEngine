use crate::ArtError;
use crate::color::{
    ArtPalette, RgbaF, derive_highlight_tint, derive_shadow_tint, lerp_rgba,
};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorStop {
    pub offset: f32,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FillStyle {
    Solid {
        color: String,
    },
    LinearGradient {
        from: [f32; 2],
        to: [f32; 2],
        stops: Vec<ColorStop>,
    },
    RadialGradient {
        center: [f32; 2],
        radius: f32,
        stops: Vec<ColorStop>,
    },
}

impl Default for FillStyle {
    fn default() -> Self {
        Self::Solid {
            color: String::from("#ffffff"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ResolvedFill {
    Solid(RgbaF),
    Linear {
        from: Vec2,
        dir: Vec2,
        len2: f32,
        stops: Vec<(f32, RgbaF)>,
    },
    Radial {
        center: Vec2,
        radius: f32,
        stops: Vec<(f32, RgbaF)>,
    },
}

impl FillStyle {
    pub fn resolve(&self, palette: &ArtPalette) -> Result<ResolvedFill, ArtError> {
        match self {
            Self::Solid { color } => Ok(ResolvedFill::Solid(palette.resolve(color)?)),
            Self::LinearGradient { from, to, stops } => {
                let mut resolved = resolve_stops(stops, palette)?;
                resolved.sort_by(|a, b| a.0.total_cmp(&b.0));
                let a = Vec2::from_array(*from);
                let b = Vec2::from_array(*to);
                let dir = b - a;
                let len2 = dir.length_squared().max(1e-4);
                Ok(ResolvedFill::Linear {
                    from: a,
                    dir,
                    len2,
                    stops: resolved,
                })
            }
            Self::RadialGradient {
                center,
                radius,
                stops,
            } => {
                let mut resolved = resolve_stops(stops, palette)?;
                resolved.sort_by(|a, b| a.0.total_cmp(&b.0));
                Ok(ResolvedFill::Radial {
                    center: Vec2::from_array(*center),
                    radius: radius.max(1e-3),
                    stops: resolved,
                })
            }
        }
    }
}

fn resolve_stops(stops: &[ColorStop], palette: &ArtPalette) -> Result<Vec<(f32, RgbaF)>, ArtError> {
    if stops.is_empty() {
        return Ok(vec![(0.0, [1.0, 1.0, 1.0, 1.0])]);
    }
    let mut out = Vec::with_capacity(stops.len());
    for s in stops {
        out.push((s.offset.clamp(0.0, 1.0), palette.resolve(&s.color)?));
    }
    Ok(out)
}

fn eval_stops(stops: &[(f32, RgbaF)], t: f32) -> RgbaF {
    let u = t.clamp(0.0, 1.0);
    if stops.len() == 1 || u <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if u <= t1 {
            let span = (t1 - t0).max(1e-6);
            return lerp_rgba(c0, c1, (u - t0) / span);
        }
    }
    stops.last().map(|s| s.1).unwrap_or([1.0, 1.0, 1.0, 1.0])
}

impl ResolvedFill {
    pub fn sample(&self, p: Vec2) -> RgbaF {
        match self {
            Self::Solid(c) => *c,
            Self::Linear {
                from,
                dir,
                len2,
                stops,
            } => {
                let t = (p - *from).dot(*dir) / *len2;
                eval_stops(stops, t)
            }
            Self::Radial {
                center,
                radius,
                stops,
            } => {
                let t = (p - *center).length() / *radius;
                eval_stops(stops, t)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ShadingMode {
    #[default]
    Flat,
    SoftBevel {
        #[serde(default = "default_bevel")]
        bevel_px: f32,
        #[serde(default = "default_ambient")]
        ambient: f32,
        #[serde(default = "default_diffuse")]
        diffuse: f32,
        #[serde(default = "default_specular")]
        specular: f32,
        #[serde(default = "default_shininess")]
        shininess: f32,
        #[serde(default = "default_rim")]
        rim_strength: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rim_color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_tint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        light_dir: Option<[f32; 2]>,
    },
    Cel {
        #[serde(default = "default_cel_steps")]
        steps: u32,
        #[serde(default = "default_cel_bevel")]
        bevel_px: f32,
        #[serde(default = "default_cel_softness")]
        softness: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_tint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        highlight_tint: Option<String>,
        #[serde(default = "default_rim")]
        rim_strength: f32,
        #[serde(default = "default_cel_specular")]
        specular: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        light_dir: Option<[f32; 2]>,
    },
    Metallic {
        #[serde(default = "default_bevel")]
        bevel_px: f32,
        #[serde(default = "default_roughness")]
        roughness: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        light_dir: Option<[f32; 2]>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SurfaceTexture {
    #[default]
    None,
    Grain {
        #[serde(default = "default_tex_amount")]
        amount: f32,
        #[serde(default = "default_tex_scale")]
        scale: f32,
    },
    Paper {
        #[serde(default = "default_tex_amount")]
        amount: f32,
        #[serde(default = "default_tex_scale")]
        scale: f32,
    },
    Stone {
        #[serde(default = "default_tex_amount")]
        amount: f32,
        #[serde(default = "default_tex_scale")]
        scale: f32,
    },
    Wood {
        #[serde(default = "default_tex_amount")]
        amount: f32,
        #[serde(default = "default_tex_scale")]
        scale: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    BrushedMetal {
        #[serde(default = "default_tex_amount")]
        amount: f32,
        #[serde(default = "default_tex_scale")]
        scale: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    Halftone {
        #[serde(default = "default_halftone_spacing")]
        spacing: f32,
        #[serde(default = "default_tex_amount")]
        strength: f32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineSpec {
    #[serde(default = "default_outline_width")]
    pub width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default = "default_outline_darken")]
    pub darken: f32,
    #[serde(default)]
    pub inner: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DropShadowSpec {
    #[serde(default = "default_shadow_offset")]
    pub offset: [f32; 2],
    #[serde(default = "default_shadow_blur")]
    pub blur_px: f32,
    #[serde(default = "default_shadow_color")]
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InnerAoSpec {
    #[serde(default = "default_ao_radius")]
    pub radius_px: f32,
    #[serde(default = "default_ao_strength")]
    pub strength: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

pub fn normalize_light_dir(dir: [f32; 2]) -> Vec3 {
    Vec3::new(dir[0], dir[1], 0.68).normalize_or(Vec3::new(-0.5, -0.5, 0.7))
}

pub fn compute_bevel_normal(dist: f32, grad: Vec2, bevel_px: f32) -> Vec3 {
    let b = bevel_px.max(1.0);
    let depth = (-dist / b).clamp(0.0, 1.0);
    let theta = (1.0 - depth) * FRAC_PI_2;
    let g_len = grad.length();
    let ridge_fade = g_len.clamp(0.0, 1.0);
    let g = if g_len > 1e-4 { grad / g_len } else { Vec2::ZERO };
    let s = theta.sin() * ridge_fade;
    let c = (1.0 - s * s).max(0.0).sqrt();
    Vec3::new(g.x * s, g.y * s, c).normalize_or(Vec3::Z)
}

pub fn shade_pixel(
    base: RgbaF,
    dist: f32,
    grad: Vec2,
    shading: &ShadingMode,
    global_light: [f32; 2],
    palette: &ArtPalette,
) -> RgbaF {
    match shading {
        ShadingMode::Flat => base,
        ShadingMode::SoftBevel {
            bevel_px,
            ambient,
            diffuse,
            specular,
            shininess,
            rim_strength,
            rim_color,
            shadow_tint,
            light_dir,
        } => {
            let l = normalize_light_dir(light_dir.unwrap_or(global_light));
            let n = compute_bevel_normal(dist, grad, *bevel_px);
            let ndotl = n.dot(l).clamp(0.0, 1.0);
            let h = (l + Vec3::Z).normalize();
            let spec = n.dot(h).max(0.0).powf(shininess.max(2.0)) * specular;
            let rim = (1.0 - n.z).powf(2.2) * rim_strength.max(0.0);
            let shadow_col = shadow_tint
                .as_deref()
                .and_then(|s| palette.resolve(s).ok())
                .unwrap_or_else(|| derive_shadow_tint(base, 0.55));
            let lit_factor = (ambient + diffuse * ndotl).clamp(0.0, 1.35);
            let mut rgb = [
                lerp_rgba(shadow_col, base, (ndotl * 1.15).clamp(0.0, 1.0))[0] * lit_factor.max(0.45),
                lerp_rgba(shadow_col, base, (ndotl * 1.15).clamp(0.0, 1.0))[1] * lit_factor.max(0.45),
                lerp_rgba(shadow_col, base, (ndotl * 1.15).clamp(0.0, 1.0))[2] * lit_factor.max(0.45),
            ];
            let rim_c = rim_color
                .as_deref()
                .and_then(|s| palette.resolve(s).ok())
                .unwrap_or_else(|| derive_highlight_tint(base, 0.55));
            for i in 0..3 {
                rgb[i] = (rgb[i] + spec + rim * rim_c[i]).clamp(0.0, 1.0);
            }
            [rgb[0], rgb[1], rgb[2], base[3]]
        }
        ShadingMode::Cel {
            steps,
            bevel_px,
            softness,
            shadow_tint,
            highlight_tint,
            rim_strength,
            specular,
            light_dir,
        } => {
            let l = normalize_light_dir(light_dir.unwrap_or(global_light));
            let n = compute_bevel_normal(dist, grad, *bevel_px);
            let raw = ((n.dot(l) + 0.32) / 1.32).clamp(0.0, 1.0);
            let st = (*steps).max(2) as f32;
            let scaled = raw * (st - 0.001);
            let band = scaled.floor();
            let frac = scaled - band;
            let soft = softness.clamp(0.01, 0.45);
            let step_blend = smoothstep(0.5 - soft, 0.5 + soft, frac);
            let q_t = ((band + step_blend) / (st - 1.0)).clamp(0.0, 1.0);

            let shadow_col = shadow_tint
                .as_deref()
                .and_then(|s| palette.resolve(s).ok())
                .unwrap_or_else(|| derive_shadow_tint(base, 0.52));
            let hi_col = highlight_tint
                .as_deref()
                .and_then(|s| palette.resolve(s).ok())
                .unwrap_or_else(|| derive_highlight_tint(base, 0.35));

            let mut out = if q_t < 0.5 {
                lerp_rgba(shadow_col, base, q_t * 2.0)
            } else {
                lerp_rgba(base, hi_col, (q_t - 0.5) * 2.0)
            };

            let h = (l + Vec3::Z).normalize();
            let spec_val = n.dot(h).max(0.0);
            let spec_mask = smoothstep(0.92, 0.96, spec_val) * specular.max(0.0);
            let rim = smoothstep(0.68, 0.85, 1.0 - n.z) * rim_strength.max(0.0);

            for i in 0..3 {
                out[i] = (out[i] + spec_mask + rim * hi_col[i]).clamp(0.0, 1.0);
            }
            out[3] = base[3];
            out
        }
        ShadingMode::Metallic {
            bevel_px,
            roughness,
            light_dir,
        } => {
            let l = normalize_light_dir(light_dir.unwrap_or(global_light));
            let n = compute_bevel_normal(dist, grad, *bevel_px);
            let ndotl = n.dot(l).clamp(0.0, 1.0);
            let h = (l + Vec3::Z).normalize();
            let ndoth = n.dot(h).clamp(0.0, 1.0);
            let rough = roughness.clamp(0.08, 0.95);
            let shin = (1.0 - rough) * 64.0 + 6.0;
            let spec_sharp = ndoth.powf(shin) * 0.85;
            let spec_broad = ndoth.powf(shin * 0.25) * 0.35;
            let rim = (1.0 - n.z).powf(1.8) * 0.45;
            let dark = derive_shadow_tint(base, 0.72);
            let bright = derive_highlight_tint(base, 0.55);
            let env_band = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let band_col = lerp_rgba(dark, bright, (ndotl * 0.65 + env_band * 0.35).clamp(0.0, 1.0));
            let mut out = band_col;
            for i in 0..3 {
                out[i] = (out[i] + spec_sharp * bright[i] + spec_broad + rim * bright[i]).clamp(0.0, 1.0);
            }
            out[3] = base[3];
            out
        }
    }
}

pub fn apply_surface_texture(col: RgbaF, p: Vec2, tex: &SurfaceTexture) -> RgbaF {
    match tex {
        SurfaceTexture::None => col,
        SurfaceTexture::Grain { amount, scale } => {
            let n = value_noise(p.x / scale.max(0.4), p.y / scale.max(0.4), 101) - 0.5;
            shift_lum(col, n * amount * 0.35)
        }
        SurfaceTexture::Paper { amount, scale } => {
            let s = scale.max(0.5);
            let f1 = value_noise(p.x / (3.0 * s), p.y / (3.0 * s), 202);
            let f2 = value_noise(p.x / s, p.y / s, 303);
            let n = (f1 * 0.6 + f2 * 0.4) - 0.5;
            shift_lum(col, n * amount * 0.32)
        }
        SurfaceTexture::Stone { amount, scale } => {
            let s = scale.max(0.5);
            let f = fbm(p.x / (8.0 * s), p.y / (8.0 * s), 404) - 0.5;
            shift_lum(col, f * amount * 0.5)
        }
        SurfaceTexture::Wood {
            amount,
            scale,
            angle_deg,
        } => {
            let rp = rotate_vec(p, angle_deg.to_radians());
            let s = scale.max(0.5);
            let warp = fbm(rp.x / (24.0 * s), rp.y / (6.0 * s), 505);
            let rings = ((rp.y / (4.5 * s) + warp * 2.4).sin() * 0.5 + 0.5) - 0.5;
            shift_lum(col, rings * amount * 0.42)
        }
        SurfaceTexture::BrushedMetal {
            amount,
            scale,
            angle_deg,
        } => {
            let rp = rotate_vec(p, angle_deg.to_radians());
            let s = scale.max(0.5);
            let streak = value_noise(rp.x / (22.0 * s), rp.y / (1.2 * s), 606) - 0.5;
            shift_lum(col, streak * amount * 0.35)
        }
        SurfaceTexture::Halftone { spacing, strength } => {
            let sp = spacing.max(3.0);
            let gx = (p.x / sp).rem_euclid(1.0) - 0.5;
            let gy = (p.y / sp).rem_euclid(1.0) - 0.5;
            let r = (gx * gx + gy * gy).sqrt();
            let lum = col[0] * 0.299 + col[1] * 0.587 + col[2] * 0.114;
            let dot_r = (1.0 - lum) * 0.42;
            let mask = if r < dot_r { -strength * 0.3 } else { 0.0 };
            shift_lum(col, mask)
        }
    }
}

fn shift_lum(col: RgbaF, delta: f32) -> RgbaF {
    [
        (col[0] + delta).clamp(0.0, 1.0),
        (col[1] + delta).clamp(0.0, 1.0),
        (col[2] + delta).clamp(0.0, 1.0),
        col[3],
    ]
}

fn rotate_vec(p: Vec2, rad: f32) -> Vec2 {
    let (s, c) = rad.sin_cos();
    Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash2(x: i32, y: i32, seed: u64) -> f32 {
    let mut z = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

pub fn value_noise(x: f32, y: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

fn fbm(x: f32, y: f32, seed: u64) -> f32 {
    let n1 = value_noise(x, y, seed);
    let n2 = value_noise(x * 2.03, y * 2.03, seed ^ 0x1357_9BDF);
    let n3 = value_noise(x * 4.07, y * 4.07, seed ^ 0x2468_ACE0);
    n1 * 0.55 + n2 * 0.30 + n3 * 0.15
}

fn default_bevel() -> f32 {
    18.0
}
fn default_ambient() -> f32 {
    0.42
}
fn default_diffuse() -> f32 {
    0.65
}
fn default_specular() -> f32 {
    0.25
}
fn default_shininess() -> f32 {
    24.0
}
fn default_rim() -> f32 {
    0.28
}
fn default_cel_steps() -> u32 {
    3
}
fn default_cel_bevel() -> f32 {
    45.0
}
fn default_cel_softness() -> f32 {
    0.08
}
fn default_cel_specular() -> f32 {
    0.22
}
fn default_roughness() -> f32 {
    0.3
}
fn default_tex_amount() -> f32 {
    0.35
}
fn default_tex_scale() -> f32 {
    1.0
}
fn default_halftone_spacing() -> f32 {
    8.0
}
fn default_outline_width() -> f32 {
    3.5
}
fn default_outline_darken() -> f32 {
    0.64
}
fn default_shadow_offset() -> [f32; 2] {
    [0.0, 10.0]
}
fn default_shadow_blur() -> f32 {
    12.0
}
fn default_shadow_color() -> String {
    String::from("#0d0f1855")
}
fn default_ao_radius() -> f32 {
    14.0
}
fn default_ao_strength() -> f32 {
    0.35
}
