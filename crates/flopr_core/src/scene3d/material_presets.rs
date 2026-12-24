use crate::scene3d::components3d::{Material3D, MaterialField3D, MaterialPattern3D};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SurfacePresetSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub normal_scale: f32,
    pub ao_strength: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub sheen: f32,
    pub default_tile_size_m: [f32; 2],
    pub default_wetness: f32,
    pub roughness_range: [f32; 2],
    pub tags: &'static [&'static str],
}

pub struct SurfacePbrMaps {
    pub size: u32,
    pub albedo_rgba: Vec<u8>,
    pub normal_rgba: Vec<u8>,
    pub mr_rgba: Vec<u8>,
    pub ao_rgba: Vec<u8>,
}

static PRESETS: &[SurfacePresetSpec] = &[
    SurfacePresetSpec {
        id: "ceramic_tile_dry",
        name: "Ceramic Tile (Dry)",
        category: "ceramic",
        description: "Glazed institutional bathroom wall/floor tile with crisp recessed cement grout lines.",
        base_color: [0.80, 0.83, 0.80, 1.0],
        metallic: 0.0,
        roughness: 0.88,
        normal_scale: 1.0,
        ao_strength: 1.0,
        clearcoat: 0.16,
        clearcoat_roughness: 0.22,
        sheen: 0.0,
        default_tile_size_m: [0.8, 0.8],
        default_wetness: 0.0,
        roughness_range: [0.28, 0.86],
        tags: &["tile", "ceramic", "bathhouse", "interior", "dry"],
    },
    SurfacePresetSpec {
        id: "ceramic_tile_wet",
        name: "Ceramic Tile (Wet)",
        category: "ceramic",
        description: "Damp bathhouse tile with moisture-darkened grout seams and glossy condensate puddles.",
        base_color: [0.76, 0.80, 0.77, 1.0],
        metallic: 0.0,
        roughness: 0.82,
        normal_scale: 1.05,
        ao_strength: 1.0,
        clearcoat: 0.42,
        clearcoat_roughness: 0.08,
        sheen: 0.0,
        default_tile_size_m: [0.8, 0.8],
        default_wetness: 0.72,
        roughness_range: [0.06, 0.82],
        tags: &["tile", "ceramic", "wet", "bathhouse", "floor"],
    },
    SurfacePresetSpec {
        id: "grout",
        name: "Cement Grout",
        category: "masonry",
        description: "Coarse porous tile joint grout with mineral grit and high diffuse roughness.",
        base_color: [0.50, 0.49, 0.46, 1.0],
        metallic: 0.0,
        roughness: 0.96,
        normal_scale: 0.95,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.2,
        sheen: 0.0,
        default_tile_size_m: [0.6, 0.6],
        default_wetness: 0.0,
        roughness_range: [0.78, 0.96],
        tags: &["grout", "mortar", "cement", "matte"],
    },
    SurfacePresetSpec {
        id: "concrete",
        name: "Poured Concrete",
        category: "masonry",
        description: "Architectural slab concrete with aggregate pitting, trowel marks, and hairline pores.",
        base_color: [0.55, 0.56, 0.54, 1.0],
        metallic: 0.0,
        roughness: 0.94,
        normal_scale: 0.9,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.25,
        sheen: 0.0,
        default_tile_size_m: [1.5, 1.5],
        default_wetness: 0.0,
        roughness_range: [0.70, 0.94],
        tags: &["concrete", "floor", "wall", "industrial", "brutalist"],
    },
    SurfacePresetSpec {
        id: "plaster",
        name: "Aged Plaster",
        category: "masonry",
        description: "Matte limewall plaster with subtle damp patches and fine surface crazing.",
        base_color: [0.78, 0.75, 0.69, 1.0],
        metallic: 0.0,
        roughness: 0.96,
        normal_scale: 0.8,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.3,
        sheen: 0.0,
        default_tile_size_m: [1.4, 1.4],
        default_wetness: 0.1,
        roughness_range: [0.72, 0.96],
        tags: &["plaster", "stucco", "wall", "aged", "bathhouse"],
    },
    SurfacePresetSpec {
        id: "painted_steel",
        name: "Painted Steel",
        category: "metal",
        description: "Industrial painted steel panels with satin enamel coat, rivets, and worn scuffs.",
        base_color: [0.36, 0.44, 0.48, 1.0],
        metallic: 0.22,
        roughness: 0.78,
        normal_scale: 0.85,
        ao_strength: 1.0,
        clearcoat: 0.14,
        clearcoat_roughness: 0.28,
        sheen: 0.0,
        default_tile_size_m: [1.0, 1.0],
        default_wetness: 0.0,
        roughness_range: [0.32, 0.76],
        tags: &["metal", "steel", "painted", "door", "electrical", "panel"],
    },
    SurfacePresetSpec {
        id: "rusted_metal",
        name: "Rusted Iron",
        category: "metal",
        description: "Corroded oxidized iron flakes blended with exposed dark steel patches.",
        base_color: [0.58, 0.35, 0.24, 1.0],
        metallic: 0.38,
        roughness: 0.92,
        normal_scale: 1.15,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.35,
        sheen: 0.0,
        default_tile_size_m: [0.8, 0.8],
        default_wetness: 0.0,
        roughness_range: [0.46, 0.94],
        tags: &["rust", "corroded", "iron", "pipe", "industrial"],
    },
    SurfacePresetSpec {
        id: "brushed_metal",
        name: "Brushed Metal",
        category: "metal",
        description: "Anodized brushed aluminum/steel trim with fine linear machining grain.",
        base_color: [0.76, 0.78, 0.81, 1.0],
        metallic: 0.92,
        roughness: 0.68,
        normal_scale: 0.75,
        ao_strength: 0.95,
        clearcoat: 0.0,
        clearcoat_roughness: 0.2,
        sheen: 0.0,
        default_tile_size_m: [0.6, 0.6],
        default_wetness: 0.0,
        roughness_range: [0.22, 0.48],
        tags: &["metal", "steel", "brushed", "chrome", "grate"],
    },
    SurfacePresetSpec {
        id: "wood_oak",
        name: "Oak Planks",
        category: "wood",
        description: "Kiln-dried architectural oak floorboards with tight growth rings and board joints.",
        base_color: [0.60, 0.43, 0.29, 1.0],
        metallic: 0.0,
        roughness: 0.86,
        normal_scale: 0.95,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.25,
        sheen: 0.0,
        default_tile_size_m: [1.2, 1.2],
        default_wetness: 0.0,
        roughness_range: [0.48, 0.82],
        tags: &["wood", "oak", "planks", "bench", "deck", "door"],
    },
    SurfacePresetSpec {
        id: "wood_damp",
        name: "Weathered Damp Wood",
        category: "wood",
        description: "Darkened waterlogged timber slats with swollen fibers and slick damp streaks.",
        base_color: [0.42, 0.31, 0.22, 1.0],
        metallic: 0.0,
        roughness: 0.76,
        normal_scale: 1.05,
        ao_strength: 1.0,
        clearcoat: 0.18,
        clearcoat_roughness: 0.14,
        sheen: 0.0,
        default_tile_size_m: [1.2, 1.2],
        default_wetness: 0.58,
        roughness_range: [0.14, 0.76],
        tags: &["wood", "damp", "wet", "bench", "bathhouse"],
    },
    SurfacePresetSpec {
        id: "brick_aged",
        name: "Aged Masonry Brick",
        category: "masonry",
        description: "Weathered fired clay brickwork with recessed sandy mortar joints and soot mottling.",
        base_color: [0.68, 0.38, 0.30, 1.0],
        metallic: 0.0,
        roughness: 0.94,
        normal_scale: 1.15,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.3,
        sheen: 0.0,
        default_tile_size_m: [1.0, 1.0],
        default_wetness: 0.0,
        roughness_range: [0.66, 0.94],
        tags: &["brick", "masonry", "wall", "courtyard", "facade"],
    },
    SurfacePresetSpec {
        id: "fabric_linen",
        name: "Woven Linen Fabric",
        category: "fabric",
        description: "Coarse basket-weave canvas/linen textile with warm sheen and zero specular glare.",
        base_color: [0.64, 0.60, 0.52, 1.0],
        metallic: 0.0,
        roughness: 0.96,
        normal_scale: 0.9,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.4,
        sheen: 0.48,
        default_tile_size_m: [0.5, 0.5],
        default_wetness: 0.0,
        roughness_range: [0.76, 0.96],
        tags: &["fabric", "linen", "cloth", "curtain", "towel"],
    },
    SurfacePresetSpec {
        id: "asphalt",
        name: "Damp Asphalt",
        category: "ground",
        description: "Dark exterior crushed-aggregate courtyard paving with specular gravel flecks.",
        base_color: [0.30, 0.31, 0.33, 1.0],
        metallic: 0.0,
        roughness: 0.92,
        normal_scale: 1.0,
        ao_strength: 1.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.2,
        sheen: 0.0,
        default_tile_size_m: [1.6, 1.6],
        default_wetness: 0.15,
        roughness_range: [0.50, 0.92],
        tags: &["asphalt", "courtyard", "exterior", "road", "ground"],
    },
    SurfacePresetSpec {
        id: "terrazzo",
        name: "Terrazzo Stone",
        category: "ceramic",
        description: "Polished speckled marble-aggregate cement floor common in civic vestibules.",
        base_color: [0.72, 0.70, 0.66, 1.0],
        metallic: 0.0,
        roughness: 0.62,
        normal_scale: 0.55,
        ao_strength: 0.9,
        clearcoat: 0.22,
        clearcoat_roughness: 0.16,
        sheen: 0.0,
        default_tile_size_m: [1.2, 1.2],
        default_wetness: 0.0,
        roughness_range: [0.20, 0.62],
        tags: &["terrazzo", "stone", "floor", "lobby", "polished"],
    },
];

pub fn surface_presets() -> &'static [SurfacePresetSpec] {
    PRESETS
}

pub fn find_surface_preset(query: &str) -> Option<&'static SurfacePresetSpec> {
    let key = query.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let canonical = match key.as_str() {
        "tile" | "ceramic_tile" | "dry_tile" => "ceramic_tile_dry",
        "wet_tile" | "ceramic_wet" => "ceramic_tile_wet",
        "mortar" | "joint" => "grout",
        "cement" | "poured_concrete" => "concrete",
        "stucco" | "aged_plaster" => "plaster",
        "painted_metal" | "enamel_steel" => "painted_steel",
        "rust" | "rusty_metal" => "rusted_metal",
        "metal" | "steel" | "aluminum" => "brushed_metal",
        "wood" | "oak" | "planks" => "wood_oak",
        "damp_wood" | "wet_wood" => "wood_damp",
        "brick" | "masonry" => "brick_aged",
        "fabric" | "cloth" | "linen" | "canvas" => "fabric_linen",
        other => other,
    };
    PRESETS
        .iter()
        .find(|p| p.id == canonical || p.name.eq_ignore_ascii_case(query.trim()))
}

pub fn search_surface_presets(
    query: Option<&str>,
    category: Option<&str>,
) -> Vec<&'static SurfacePresetSpec> {
    let q = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let c = category
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    PRESETS
        .iter()
        .filter(|p| {
            let cat_ok = c.as_ref().is_none_or(|cat| p.category.eq_ignore_ascii_case(cat));
            let q_ok = q.as_ref().is_none_or(|needle| {
                p.id.contains(needle)
                    || p.name.to_ascii_lowercase().contains(needle)
                    || p.description.to_ascii_lowercase().contains(needle)
                    || p.tags.iter().any(|t| t.contains(needle))
            });
            cat_ok && q_ok
        })
        .collect()
}

pub fn apply_surface_preset(
    mat: &mut Material3D,
    preset_id: &str,
    wetness: Option<f32>,
    variation_seed: Option<u32>,
    override_tile_size: Option<[f32; 2]>,
) -> Result<&'static SurfacePresetSpec, String> {
    let spec = find_surface_preset(preset_id)
        .ok_or_else(|| format!("Unknown surface_preset '{preset_id}'"))?;
    mat.surface_preset = Some(spec.id.to_string());
    mat.base_color = spec.base_color;
    mat.metallic = spec.metallic;
    mat.roughness = spec.roughness;
    mat.normal_scale = spec.normal_scale;
    mat.ao_strength = spec.ao_strength;
    mat.clearcoat = spec.clearcoat;
    mat.clearcoat_roughness = spec.clearcoat_roughness;
    mat.sheen = spec.sheen;
    if !mat.is_field_set(MaterialField3D::Pattern) {
        mat.pattern = MaterialPattern3D::None;
    }
    mat.tile_size_m = Some(override_tile_size.unwrap_or(spec.default_tile_size_m));
    mat.wetness = wetness.unwrap_or(spec.default_wetness).clamp(0.0, 1.0);
    mat.set_fields.extend([
        MaterialField3D::SurfacePreset,
        MaterialField3D::BaseColor,
        MaterialField3D::Metallic,
        MaterialField3D::Roughness,
        MaterialField3D::NormalScale,
        MaterialField3D::AoStrength,
        MaterialField3D::Clearcoat,
        MaterialField3D::ClearcoatRoughness,
        MaterialField3D::Sheen,
        MaterialField3D::TileSizeM,
        MaterialField3D::Wetness,
    ]);
    if let Some(seed) = variation_seed {
        mat.variation_seed = seed;
        mat.mark_field_set(MaterialField3D::VariationSeed);
    }
    Ok(spec)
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
fn hash_2d(ix: i32, iy: i32, period: i32, seed: u32) -> f32 {
    let wx = ix.rem_euclid(period) as u32;
    let wy = iy.rem_euclid(period) as u32;
    let h = hash_u32(wx.wrapping_mul(374_761_393) ^ wy.wrapping_mul(668_265_263) ^ seed);
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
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
    let a = hash_2d(ix, iy, period, seed);
    let b = hash_2d(ix + 1, iy, period, seed);
    let c = hash_2d(ix, iy + 1, period, seed);
    let d = hash_2d(ix + 1, iy + 1, period, seed);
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
    let (mut d1, mut d2, mut cid) = (8.0_f32, 8.0_f32, 0.0_f32);
    for oy in -1..=1 {
        for ox in -1..=1 {
            let jx = hash_2d(ix + ox, iy + oy, cells, seed);
            let jy = hash_2d(ix + ox, iy + oy, cells, seed ^ 0x9E37_79B9);
            let px = ox as f32 + jx * 0.78 + 0.11 - fx;
            let py = oy as f32 + jy * 0.78 + 0.11 - fy;
            let d = (px * px + py * py).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
                cid = jx;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, cid)
}

#[derive(Clone, Copy)]
struct EvalOut {
    albedo: [f32; 3],
    height: f32,
    rough: f32,
    ao: f32,
    porosity: f32,
    extra_crevice_wet: f32,
}

fn eval_preset_pixel(id: &str, u: f32, v: f32, seed: u32) -> EvalOut {
    let s = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    match id {
        "ceramic_tile_dry" | "ceramic_tile_wet" => {
            let cells = 4.0_f32;
            let gx = u * cells;
            let gy = v * cells;
            let ix = gx.floor() as i32;
            let iy = gy.floor() as i32;
            let fx = gx - ix as f32;
            let fy = gy - iy as f32;
            let edge = fx.min(1.0 - fx).min(fy.min(1.0 - fy));
            let tile_mask = smooth((edge / 0.052).clamp(0.0, 1.0));
            let bevel = smooth(((edge - 0.03) / 0.08).clamp(0.0, 1.0));
            let cell_tint = hash_2d(ix, iy, cells as i32, s ^ 0x1111) * 0.08 - 0.04;
            let grime = tile_fbm(u, v, 6, 3, s ^ 0x2222);
            let glaze_micro = tile_noise(u, v, 32, s ^ 0x3333);
            let stain = ((grime - 0.62) * 2.2).clamp(0.0, 1.0) * 0.18;
            let tile_v = (0.94 + cell_tint - stain * 0.45 + (glaze_micro - 0.5) * 0.03).clamp(0.60, 1.0);
            let grout_v = (0.48 + (grime - 0.5) * 0.12).clamp(0.32, 0.64);
            let val = lerp(grout_v, tile_v, tile_mask);
            let height = lerp(0.14 + glaze_micro * 0.06, 0.72 + bevel * 0.24 + (glaze_micro - 0.5) * 0.02, tile_mask);
            let base_r = if id == "ceramic_tile_wet" { 0.30 } else { 0.40 };
            let rough = lerp(0.92, base_r + stain * 0.22 + (1.0 - glaze_micro) * 0.08, tile_mask);
            let ao = lerp(0.62, 0.94 + bevel * 0.06, tile_mask);
            EvalOut {
                albedo: [val, val * 1.005_f32.min(1.0), val * 0.985],
                height,
                rough,
                ao,
                porosity: lerp(0.45, 0.10, tile_mask),
                extra_crevice_wet: 1.0 - tile_mask,
            }
        }
        "grout" => {
            let coarse = tile_fbm(u, v, 10, 4, s ^ 0x4101);
            let grit = tile_noise(u, v, 64, s ^ 0x4102);
            let tone = lerp(0.70, 0.98, coarse * 0.7 + grit * 0.3);
            EvalOut {
                albedo: [tone, tone * 0.99, tone * 0.95],
                height: (coarse * 0.65 + grit * 0.35).clamp(0.0, 1.0),
                rough: lerp(0.84, 0.96, 1.0 - coarse * 0.4),
                ao: 0.75 + coarse * 0.25,
                porosity: 0.48,
                extra_crevice_wet: 0.25,
            }
        }
        "concrete" => {
            let macro_patch = tile_fbm(u, v, 4, 4, s ^ 0x5101);
            let pores = tile_noise(u, v, 48, s ^ 0x5102);
            let pit = if pores < 0.16 { (0.16 - pores) * 2.5 } else { 0.0 };
            let height = (0.48 + macro_patch * 0.36 - pit * 0.45).clamp(0.0, 1.0);
            let shade = (0.80 + (macro_patch - 0.5) * 0.20 - pit * 0.22).clamp(0.50, 1.0);
            EvalOut {
                albedo: [shade, shade * 1.005_f32.min(1.0), shade * 0.99],
                height,
                rough: lerp(0.76, 0.94, 0.5 * (1.0 - macro_patch) + pit * 0.6),
                ao: (0.82 + height * 0.18 - pit * 0.2).clamp(0.5, 1.0),
                porosity: 0.42,
                extra_crevice_wet: pit * 0.6,
            }
        }
        "plaster" => {
            let trowel_broad = tile_fbm(u, v, 3, 4, s ^ 0x6101);
            let trowel_fine = tile_fbm(u + 0.37, v + 0.61, 8, 3, s ^ 0x6102);
            let damp = smooth(((tile_fbm(u * 0.7, v * 0.7, 2, 3, s ^ 0x6103) - 0.56) * 2.5).clamp(0.0, 1.0));
            let micro = tile_noise(u, v, 72, s ^ 0x6104);
            let sand = tile_noise(u, v, 144, s ^ 0x6105);
            let height = (0.52 + (trowel_broad - 0.5) * 0.11 + (trowel_fine - 0.5) * 0.06 + (micro - 0.5) * 0.04).clamp(0.0, 1.0);
            let tone = (0.87 + (trowel_broad - 0.5) * 0.09 + (trowel_fine - 0.5) * 0.05 + (sand - 0.5) * 0.04 - damp * 0.11).clamp(0.58, 1.0);
            EvalOut {
                albedo: [tone, tone * 0.985, tone * 0.945],
                height,
                rough: lerp(0.84, 0.97, 0.45 + micro * 0.25 - damp * 0.12),
                ao: (0.91 + (height - 0.5) * 0.14 - damp * 0.06).clamp(0.55, 1.0),
                porosity: 0.48,
                extra_crevice_wet: damp * 0.44,
            }
        }
        "painted_steel" => {
            let px = tile_noise(u, v, 24, s ^ 0x7101);
            let edge_u = u.min(1.0 - u);
            let edge_v = v.min(1.0 - v);
            let seam = smooth((edge_u.min(edge_v) / 0.025).clamp(0.0, 1.0));
            let scuff = tile_fbm(u * 2.0, v * 0.8, 8, 3, s ^ 0x7102);
            let worn = ((scuff - 0.64) * 3.5).clamp(0.0, 1.0);
            let height = lerp(0.20, 0.70 + px * 0.06 - worn * 0.15, seam);
            let tone = lerp(0.70, 0.98 - worn * 0.14, seam);
            EvalOut {
                albedo: [tone, tone, tone * 1.01_f32.min(1.0)],
                height,
                rough: lerp(0.36, 0.66, (1.0 - seam) * 0.6 + worn * 0.5 + px * 0.25),
                ao: lerp(0.55, 0.98, seam),
                porosity: 0.15,
                extra_crevice_wet: 1.0 - seam,
            }
        }
        "rusted_metal" => {
            let rust = tile_fbm(u, v, 5, 4, s ^ 0x8101);
            let flake = tile_fbm(u * 2.0, v * 2.0, 12, 3, s ^ 0x8102);
            let exposed = smooth(((0.46 - rust) * 4.0).clamp(0.0, 1.0));
            let tone_r = lerp(0.95, 0.68, exposed);
            let tone_g = lerp(0.62, 0.72, exposed);
            let tone_b = lerp(0.46, 0.76, exposed);
            let mod_v = 0.82 + flake * 0.24;
            EvalOut {
                albedo: [
                    (tone_r * mod_v).clamp(0.0, 1.0),
                    (tone_g * mod_v).clamp(0.0, 1.0),
                    (tone_b * mod_v).clamp(0.0, 1.0),
                ],
                height: (0.35 + flake * 0.55 - exposed * 0.2).clamp(0.0, 1.0),
                rough: lerp(0.94, 0.48, exposed * 0.85 + flake * 0.15),
                ao: 0.74 + flake * 0.26,
                porosity: lerp(0.36, 0.08, exposed),
                extra_crevice_wet: 0.0,
            }
        }
        "brushed_metal" => {
            let brush = tile_fbm(u * 0.25, v * 5.0, 16, 3, s ^ 0x9101);
            let micro = tile_noise(u, v, 48, s ^ 0x9102);
            let edge = u.min(1.0 - u).min(v.min(1.0 - v));
            let seam = smooth((edge / 0.022).clamp(0.0, 1.0));
            EvalOut {
                albedo: [
                    lerp(0.76, 0.98, brush * 0.7 + micro * 0.3) * lerp(0.80, 1.0, seam),
                    lerp(0.76, 0.98, brush * 0.7 + micro * 0.3) * lerp(0.80, 1.0, seam),
                    lerp(0.78, 1.00, brush * 0.7 + micro * 0.3) * lerp(0.80, 1.0, seam),
                ],
                height: lerp(0.25, 0.62 + brush * 0.25, seam),
                rough: lerp(0.48, 0.24 + brush * 0.18, seam),
                ao: lerp(0.60, 1.0, seam),
                porosity: 0.08,
                extra_crevice_wet: 1.0 - seam,
            }
        }
        "wood_oak" | "wood_damp" => {
            let planks = 5.0_f32;
            let py = (v * planks).floor() as i32;
            let fy = v * planks - py as f32;
            let plank_mask = smooth((fy.min(1.0 - fy) / 0.045).clamp(0.0, 1.0));
            let plank_var = hash_2d(0, py, planks as i32, s ^ 0xA101);
            let warp = tile_fbm(u, v, 4, 3, s ^ 0xA102) * 0.32;
            let ring = ((v * 26.0 + warp * 10.0 + plank_var * 3.1).sin() * 0.5 + 0.5).powf(1.3);
            let streak = tile_fbm(u * 0.5, v * 3.0, 8, 3, s ^ 0xA103);
            let height = lerp(0.10, 0.62 + ring * 0.28 + streak * 0.10, plank_mask);
            let tone = lerp(0.74, 0.99, ring * 0.55 + plank_var * 0.25 + streak * 0.20) * lerp(0.72, 1.0, plank_mask);
            EvalOut {
                albedo: [tone, tone * 0.96, tone * 0.91],
                height,
                rough: lerp(0.82, 0.54 + (1.0 - ring) * 0.18, plank_mask),
                ao: lerp(0.55, 0.96, plank_mask),
                porosity: lerp(0.45, 0.30, plank_mask),
                extra_crevice_wet: 1.0 - plank_mask,
            }
        }
        "brick_aged" => {
            let (cols, rows) = (4.0_f32, 8.0_f32);
            let ry = (v * rows).floor() as i32;
            let stagger = if ry.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            let gx = u * cols + stagger;
            let bx = gx.floor() as i32;
            let fx = gx - bx as f32;
            let fy = v * rows - ry as f32;
            let mx = smooth((fx.min(1.0 - fx) / 0.055).clamp(0.0, 1.0));
            let my = smooth((fy.min(1.0 - fy) / 0.095).clamp(0.0, 1.0));
            let bmask = mx * my;
            let crand = hash_2d(bx, ry, cols as i32, s ^ 0xB101);
            let grain = tile_fbm(u, v, 10, 3, s ^ 0xB102);
            let btone = lerp(0.78, 0.99, crand * 0.65 + grain * 0.35);
            let mtone = 0.68 + grain * 0.08;
            let r = lerp(mtone, btone, bmask);
            EvalOut {
                albedo: [r, lerp(mtone, btone * 0.94, bmask), lerp(mtone, btone * 0.89, bmask)],
                height: lerp(0.12, 0.84 + grain * 0.16, bmask),
                rough: lerp(0.94, 0.72 + grain * 0.15, bmask),
                ao: lerp(0.60, 0.96, bmask),
                porosity: lerp(0.46, 0.34, bmask),
                extra_crevice_wet: 1.0 - bmask,
            }
        }
        "fabric_linen" => {
            let threads = 28.0_f32;
            let gx = u * threads;
            let gy = v * threads;
            let ix = gx.floor() as i32;
            let iy = gy.floor() as i32;
            let dx = ((gx - ix as f32) - 0.5).abs() * 2.0;
            let dy = ((gy - iy as f32) - 0.5).abs() * 2.0;
            let wc = (1.0 - dx * dx).max(0.0);
            let tc = (1.0 - dy * dy).max(0.0);
            let over = if (ix + iy).rem_euclid(2) == 0 { lerp(tc * 0.45, wc, 0.72) } else { lerp(wc * 0.45, tc, 0.72) };
            let slub = tile_fbm(u * 1.5, v * 1.5, 8, 3, s ^ 0xC101);
            let height = (0.30 + over * 0.58 + (slub - 0.5) * 0.14).clamp(0.0, 1.0);
            let tone = lerp(0.84, 1.0, height * 0.68 + slub * 0.32);
            EvalOut {
                albedo: [tone, tone * 0.99, tone * 0.97],
                height,
                rough: lerp(0.95, 0.80, over),
                ao: 0.78 + over * 0.22,
                porosity: 0.40,
                extra_crevice_wet: 0.0,
            }
        }
        "asphalt" => {
            let coarse = tile_fbm(u, v, 8, 4, s ^ 0xD101);
            let grit = tile_noise(u, v, 56, s ^ 0xD102);
            let speck = if grit > 0.86 { 0.18 } else { 0.0 };
            let tone = (0.76 + (coarse - 0.5) * 0.22 + speck).clamp(0.55, 1.0);
            EvalOut {
                albedo: [tone, tone, tone * 1.02_f32.min(1.0)],
                height: (0.40 + coarse * 0.42 + grit * 0.18).clamp(0.0, 1.0),
                rough: lerp(0.92, 0.62, speck * 2.5 + coarse * 0.2),
                ao: 0.80 + coarse * 0.20,
                porosity: 0.38,
                extra_crevice_wet: 1.0 - coarse,
            }
        }
        "terrazzo" | _ => {
            let (d1a, d2a, cida) = tile_voronoi(u, v, 14, s ^ 0xE101);
            let (d1b, d2b, cidb) = tile_voronoi((u + 0.37).fract(), (v + 0.61).fract(), 22, s ^ 0xE103);
            let m_a = if cida > 0.46 { 1.0 } else { 0.0 };
            let m_b = if cidb > 0.38 { 1.0 } else { 0.0 };
            let edge_a = smooth(((0.18 - d1a) * 28.0).clamp(0.0, 1.0)) * smooth(((d2a - d1a) * 16.0).clamp(0.0, 1.0)) * m_a;
            let edge_b = smooth(((0.16 - d1b) * 30.0).clamp(0.0, 1.0)) * smooth(((d2b - d1b) * 18.0).clamp(0.0, 1.0)) * m_b;
            let speck = edge_a.max(edge_b);
            let cid = if edge_a >= edge_b { cida } else { cidb };
            let base = tile_fbm(u, v, 5, 3, s ^ 0xE102);
            let micro = tile_noise(u, v, 64, s ^ 0xE104);
            let chip_r = lerp(0.32, 0.88, cid);
            let chip_g = lerp(0.30, 0.83, (cid * 1.73).fract());
            let chip_b = lerp(0.28, 0.78, (cid * 2.41).fract());
            let bg = 0.79 + (base - 0.5) * 0.07 + (micro - 0.5) * 0.03;
            EvalOut {
                albedo: [lerp(bg, chip_r, speck), lerp(bg, chip_g, speck), lerp(bg, chip_b, speck)],
                height: 0.56 + speck * 0.04 + (base - 0.5) * 0.03,
                rough: lerp(0.56, 0.30, speck * 0.68),
                ao: 0.93 + base * 0.07,
                porosity: 0.16,
                extra_crevice_wet: 0.0,
            }
        }
    }
}

pub fn generate_surface_preset_maps(
    preset_id: &str,
    wetness: f32,
    variation_seed: u32,
    size: u32,
) -> Option<SurfacePbrMaps> {
    let spec = find_surface_preset(preset_id)?;
    let s = size.clamp(32, 512) as usize;
    let w_clamped = wetness.clamp(0.0, 1.0);
    let puddle_seed = variation_seed.wrapping_mul(2_246_822_519) ^ 0x5A17_992B;
    let mut samples = Vec::with_capacity(s * s);
    let inv = 1.0 / s as f32;

    for y in 0..s {
        let v = (y as f32 + 0.5) * inv;
        for x in 0..s {
            let u = (x as f32 + 0.5) * inv;
            let mut px = eval_preset_pixel(spec.id, u, v, variation_seed);
            if w_clamped > 0.001 {
                let damp_noise = tile_fbm(u, v, 3, 3, puddle_seed);
                let damp_local = (w_clamped * 0.72
                    + damp_noise * 0.55 * w_clamped
                    + px.extra_crevice_wet * 0.35 * w_clamped - 0.12)
                    .clamp(0.0, 1.0);
                let darken = 1.0 - damp_local * px.porosity * 0.75;
                px.albedo[0] *= darken;
                px.albedo[1] *= darken;
                px.albedo[2] *= darken;
                px.rough = lerp(px.rough, 0.07, (damp_local * 0.95).clamp(0.0, 0.94));
            }
            samples.push(px);
        }
    }

    let n_strength = spec.normal_scale.max(0.1) * 5.2;
    let mut albedo_rgba = vec![255u8; s * s * 4];
    let mut normal_rgba = vec![255u8; s * s * 4];
    let mut mr_rgba = vec![255u8; s * s * 4];
    let mut ao_rgba = vec![255u8; s * s * 4];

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
            let nx_raw = (h_l - h_r) * n_strength;
            let ny_raw = (h_u - h_d) * n_strength;
            let len = (nx_raw * nx_raw + ny_raw * ny_raw + 1.0).sqrt();
            let o = idx * 4;
            albedo_rgba[o] = (px.albedo[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 1] = (px.albedo[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 2] = (px.albedo[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            albedo_rgba[o + 3] = 255;

            normal_rgba[o] = (((nx_raw / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 1] = (((ny_raw / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 2] = (((1.0 / len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_rgba[o + 3] = 255;

            let r_u8 = (px.rough.clamp(0.04, 1.0) * 255.0).round() as u8;
            mr_rgba[o] = 255;
            mr_rgba[o + 1] = r_u8;
            mr_rgba[o + 2] = 255;
            mr_rgba[o + 3] = 255;

            let ao_u8 = (px.ao.clamp(0.0, 1.0) * 255.0).round() as u8;
            ao_rgba[o] = ao_u8;
            ao_rgba[o + 1] = ao_u8;
            ao_rgba[o + 2] = ao_u8;
            ao_rgba[o + 3] = 255;
        }
    }

    Some(SurfacePbrMaps {
        size: s as u32,
        albedo_rgba,
        normal_rgba,
        mr_rgba,
        ao_rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_preset_wetness_and_seed_variation_are_deterministic() {
        let dry = generate_surface_preset_maps("ceramic_tile_dry", 0.0, 1, 64).unwrap();
        let wet = generate_surface_preset_maps("ceramic_tile_dry", 0.85, 1, 64).unwrap();
        let avg_r_dry = dry.mr_rgba.chunks_exact(4).map(|p| p[1] as u32).sum::<u32>() as f32 / (64.0 * 64.0);
        let avg_r_wet = wet.mr_rgba.chunks_exact(4).map(|p| p[1] as u32).sum::<u32>() as f32 / (64.0 * 64.0);
        assert!(avg_r_wet + 20.0 < avg_r_dry, "wet tile must be smoother: wet={avg_r_wet} dry={avg_r_dry}");

        let seed_a = generate_surface_preset_maps("concrete", 0.2, 10, 64).unwrap();
        let seed_a2 = generate_surface_preset_maps("concrete", 0.2, 10, 64).unwrap();
        let seed_b = generate_surface_preset_maps("concrete", 0.2, 99, 64).unwrap();
        assert_eq!(seed_a.albedo_rgba, seed_a2.albedo_rgba);
        assert_ne!(seed_a.albedo_rgba, seed_b.albedo_rgba);
    }
}
