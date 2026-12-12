use crate::components::Transform;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_roughness() -> f32 {
    0.5
}

fn default_white() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_vec2_one() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_light_color() -> [f32; 3] {
    [1.0, 0.98, 0.94]
}

fn default_outline_color() -> [f32; 3] {
    [0.12, 0.10, 0.12]
}

fn default_sun_dir() -> [f32; 3] {
    [-0.45, -0.82, -0.35]
}

fn default_sky_top() -> [f32; 3] {
    [0.16, 0.38, 0.78]
}

fn default_sky_horizon() -> [f32; 3] {
    [0.64, 0.78, 0.92]
}

fn default_sky_ground() -> [f32; 3] {
    [0.18, 0.16, 0.14]
}

fn default_fog_color() -> [f32; 3] {
    [0.62, 0.72, 0.84]
}

fn default_fog_density() -> f32 {
    0.012
}

fn default_fog_start() -> f32 {
    25.0
}

fn default_fog_end() -> f32 {
    180.0
}

fn default_shadow_distance() -> f32 {
    90.0
}

fn default_shadow_bias() -> f32 {
    0.0012
}

fn default_billboard_size() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_p3d_rate() -> f32 {
    24.0
}

fn default_p3d_max() -> u32 {
    128
}

fn default_p3d_lifetime() -> [f32; 2] {
    [0.5, 1.2]
}

fn default_p3d_speed() -> [f32; 2] {
    [1.5, 4.0]
}

fn default_p3d_spread() -> f32 {
    35.0
}

fn default_p3d_dir() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn default_p3d_gravity() -> [f32; 3] {
    [0.0, -4.0, 0.0]
}

fn default_p3d_size_start() -> f32 {
    0.25
}

fn default_p3d_size_end() -> f32 {
    0.02
}

fn default_p3d_color_start() -> [f32; 4] {
    [1.0, 0.85, 0.4, 1.0]
}

fn default_p3d_color_end() -> [f32; 4] {
    [1.0, 0.35, 0.05, 0.0]
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum AlphaMode3D {
    #[default]
    Opaque,
    Mask {
        #[serde(default = "default_mask_cutoff")]
        cutoff: f32,
    },
    Blend,
}

fn default_mask_cutoff() -> f32 {
    0.5
}

fn default_pattern_strength() -> f32 {
    0.65
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MaterialPattern3D {
    #[default]
    None,
    Grass,
    Stone,
    Brick,
    Wood,
    Metal,
    Sand,
    Snow,
    Cobble,
    Grid,
}

impl MaterialPattern3D {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "" => Some(Self::None),
            "grass" => Some(Self::Grass),
            "stone" | "rock" => Some(Self::Stone),
            "brick" | "bricks" => Some(Self::Brick),
            "wood" | "plank" | "planks" => Some(Self::Wood),
            "metal" | "brushed_metal" | "steel" => Some(Self::Metal),
            "sand" => Some(Self::Sand),
            "snow" => Some(Self::Snow),
            "cobble" | "cobblestone" => Some(Self::Cobble),
            "grid" | "checker" => Some(Self::Grid),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Grass => "grass",
            Self::Stone => "stone",
            Self::Brick => "brick",
            Self::Wood => "wood",
            Self::Metal => "metal",
            Self::Sand => "sand",
            Self::Snow => "snow",
            Self::Cobble => "cobble",
            Self::Grid => "grid",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material3D {
    #[serde(default = "default_white")]
    pub base_color: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub albedo_texture: Option<String>,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_texture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_texture: Option<String>,
    #[serde(default = "default_one")]
    pub normal_scale: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_texture: Option<String>,
    #[serde(default = "default_one")]
    pub ao_strength: f32,
    #[serde(default)]
    pub emissive: [f32; 3],
    #[serde(default = "default_one")]
    pub emissive_strength: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_texture: Option<String>,
    #[serde(default)]
    pub alpha_mode: AlphaMode3D,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub unlit: bool,
    #[serde(default = "default_vec2_one")]
    pub uv_scale: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
    #[serde(default)]
    pub toon_steps: u8,
    #[serde(default)]
    pub diffuse_wrap: f32,
    #[serde(default)]
    pub rim_strength: f32,
    #[serde(default = "default_light_color")]
    pub rim_color: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<[f32; 3]>,
    #[serde(default)]
    pub outline_width: f32,
    #[serde(default = "default_outline_color")]
    pub outline_color: [f32; 3],
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default = "default_clearcoat_roughness")]
    pub clearcoat_roughness: f32,
    #[serde(default)]
    pub subsurface: f32,
    #[serde(default = "default_subsurface_color")]
    pub subsurface_color: [f32; 3],
    #[serde(default)]
    pub sheen: f32,
    #[serde(default)]
    pub pixel_art: bool,
    #[serde(default)]
    pub pattern: MaterialPattern3D,
    #[serde(default = "default_one")]
    pub pattern_scale: f32,
    #[serde(default = "default_pattern_strength")]
    pub pattern_strength: f32,
}

fn default_clearcoat_roughness() -> f32 {
    0.15
}

fn default_subsurface_color() -> [f32; 3] {
    [1.0, 0.35, 0.25]
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            base_color: default_white(),
            albedo_texture: None,
            metallic: 0.0,
            roughness: default_roughness(),
            metallic_roughness_texture: None,
            normal_texture: None,
            normal_scale: 1.0,
            ao_texture: None,
            ao_strength: 1.0,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            emissive_texture: None,
            alpha_mode: AlphaMode3D::Opaque,
            double_sided: false,
            unlit: false,
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
            toon_steps: 0,
            diffuse_wrap: 0.0,
            rim_strength: 0.0,
            rim_color: default_light_color(),
            shadow_color: None,
            outline_width: 0.0,
            outline_color: default_outline_color(),
            clearcoat: 0.0,
            clearcoat_roughness: default_clearcoat_roughness(),
            subsurface: 0.0,
            subsurface_color: default_subsurface_color(),
            sheen: 0.0,
            pixel_art: false,
            pattern: MaterialPattern3D::None,
            pattern_scale: 1.0,
            pattern_strength: default_pattern_strength(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LightKind3D {
    Directional,
    Point {
        #[serde(default = "default_point_range")]
        range: f32,
    },
    Spot {
        #[serde(default = "default_point_range")]
        range: f32,
        #[serde(default = "default_spot_inner")]
        inner_cone_deg: f32,
        #[serde(default = "default_spot_outer")]
        outer_cone_deg: f32,
    },
    Area {
        #[serde(default = "default_area_width")]
        width: f32,
        #[serde(default = "default_area_height")]
        height: f32,
        #[serde(default = "default_point_range")]
        range: f32,
        #[serde(default)]
        double_sided: bool,
    },
}

fn default_point_range() -> f32 {
    12.0
}

fn default_spot_inner() -> f32 {
    20.0
}

fn default_spot_outer() -> f32 {
    38.0
}

fn default_area_width() -> f32 {
    2.0
}

fn default_area_height() -> f32 {
    1.0
}

fn default_local_shadow_bias() -> f32 {
    0.0015
}

impl Default for LightKind3D {
    fn default() -> Self {
        Self::Point {
            range: default_point_range(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Light3D {
    #[serde(default)]
    pub kind: LightKind3D,
    #[serde(default = "default_light_color")]
    pub color: [f32; 3],
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default)]
    pub cast_shadows: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub volumetric: f32,
    #[serde(default = "default_local_shadow_bias")]
    pub shadow_bias: f32,
}

impl Default for Light3D {
    fn default() -> Self {
        Self {
            kind: LightKind3D::Point {
                range: default_point_range(),
            },
            color: default_light_color(),
            intensity: 2.0,
            cast_shadows: false,
            enabled: true,
            volumetric: 0.0,
            shadow_bias: default_local_shadow_bias(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SkyMode3D {
    #[default]
    Procedural,
    Gradient,
    SolidColor,
    Hdri,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TonemapMode3D {
    #[default]
    Aces,
    Reinhard,
    None,
    AgX,
    Neutral,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Environment3D {
    #[serde(default)]
    pub sky_mode: SkyMode3D,
    #[serde(default = "default_sky_top")]
    pub sky_top_color: [f32; 3],
    #[serde(default = "default_sky_horizon")]
    pub sky_horizon_color: [f32; 3],
    #[serde(default = "default_sky_ground")]
    pub sky_ground_color: [f32; 3],
    #[serde(default = "default_sun_dir")]
    pub sun_direction: [f32; 3],
    #[serde(default = "default_light_color")]
    pub sun_color: [f32; 3],
    #[serde(default = "default_sun_intensity")]
    pub sun_intensity: f32,
    #[serde(default = "default_ambient_intensity")]
    pub ambient_intensity: f32,
    #[serde(default = "default_ibl_intensity")]
    pub ibl_intensity: f32,
    #[serde(default)]
    pub fog_enabled: bool,
    #[serde(default = "default_fog_color")]
    pub fog_color: [f32; 3],
    #[serde(default = "default_fog_density")]
    pub fog_density: f32,
    #[serde(default = "default_fog_start")]
    pub fog_start: f32,
    #[serde(default = "default_fog_end")]
    pub fog_end: f32,
    #[serde(default = "default_one")]
    pub exposure: f32,
    #[serde(default)]
    pub tonemap: TonemapMode3D,
    #[serde(default = "default_true")]
    pub shadows_enabled: bool,
    #[serde(default = "default_shadow_distance")]
    pub shadow_distance: f32,
    #[serde(default = "default_shadow_bias")]
    pub shadow_bias: f32,
    #[serde(default = "default_cloud_coverage")]
    pub cloud_coverage: f32,
    #[serde(default = "default_cloud_speed")]
    pub cloud_speed: f32,
    #[serde(default = "default_horizon_haze")]
    pub horizon_haze: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdri_path: Option<String>,
    #[serde(default)]
    pub hdri_rotation_deg: f32,
    #[serde(default)]
    pub fog_height_falloff: f32,
    #[serde(default)]
    pub fog_base_height: f32,
    #[serde(default)]
    pub volumetric_intensity: f32,
    #[serde(default = "default_volumetric_anisotropy")]
    pub volumetric_anisotropy: f32,
    #[serde(default = "default_volumetric_steps")]
    pub volumetric_steps: u32,
    #[serde(default)]
    pub dof_enabled: bool,
    #[serde(default = "default_dof_focus_distance")]
    pub dof_focus_distance: f32,
    #[serde(default = "default_dof_focus_range")]
    pub dof_focus_range: f32,
    #[serde(default = "default_dof_bokeh_radius")]
    pub dof_bokeh_radius: f32,
    #[serde(default)]
    pub grade_temperature: f32,
    #[serde(default)]
    pub grade_tint: f32,
    #[serde(default = "default_one")]
    pub grade_saturation: f32,
    #[serde(default = "default_one")]
    pub grade_contrast: f32,
    #[serde(default)]
    pub grade_lift: [f32; 3],
    #[serde(default = "default_rgb_one")]
    pub grade_gamma: [f32; 3],
    #[serde(default = "default_rgb_one")]
    pub grade_gain: [f32; 3],
    #[serde(default)]
    pub film_grain: f32,
}

fn default_sun_intensity() -> f32 {
    2.2
}

fn default_ambient_intensity() -> f32 {
    0.35
}

fn default_ibl_intensity() -> f32 {
    0.65
}

fn default_cloud_coverage() -> f32 {
    0.42
}

fn default_cloud_speed() -> f32 {
    0.015
}

fn default_horizon_haze() -> f32 {
    0.35
}

fn default_volumetric_anisotropy() -> f32 {
    0.62
}

fn default_volumetric_steps() -> u32 {
    24
}

fn default_dof_focus_distance() -> f32 {
    8.0
}

fn default_dof_focus_range() -> f32 {
    4.0
}

fn default_dof_bokeh_radius() -> f32 {
    6.0
}

fn default_rgb_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

impl Default for Environment3D {
    fn default() -> Self {
        Self {
            sky_mode: SkyMode3D::Procedural,
            sky_top_color: default_sky_top(),
            sky_horizon_color: default_sky_horizon(),
            sky_ground_color: default_sky_ground(),
            sun_direction: default_sun_dir(),
            sun_color: default_light_color(),
            sun_intensity: default_sun_intensity(),
            ambient_intensity: default_ambient_intensity(),
            ibl_intensity: default_ibl_intensity(),
            fog_enabled: false,
            fog_color: default_fog_color(),
            fog_density: default_fog_density(),
            fog_start: default_fog_start(),
            fog_end: default_fog_end(),
            exposure: 1.0,
            tonemap: TonemapMode3D::Aces,
            shadows_enabled: true,
            shadow_distance: default_shadow_distance(),
            shadow_bias: default_shadow_bias(),
            cloud_coverage: default_cloud_coverage(),
            cloud_speed: default_cloud_speed(),
            horizon_haze: default_horizon_haze(),
            hdri_path: None,
            hdri_rotation_deg: 0.0,
            fog_height_falloff: 0.0,
            fog_base_height: 0.0,
            volumetric_intensity: 0.0,
            volumetric_anisotropy: default_volumetric_anisotropy(),
            volumetric_steps: default_volumetric_steps(),
            dof_enabled: false,
            dof_focus_distance: default_dof_focus_distance(),
            dof_focus_range: default_dof_focus_range(),
            dof_bokeh_radius: default_dof_bokeh_radius(),
            grade_temperature: 0.0,
            grade_tint: 0.0,
            grade_saturation: 1.0,
            grade_contrast: 1.0,
            grade_lift: [0.0, 0.0, 0.0],
            grade_gamma: [1.0, 1.0, 1.0],
            grade_gain: [1.0, 1.0, 1.0],
            film_grain: 0.0,
        }
    }
}

impl Environment3D {
    pub fn from_preset(name: &str) -> Option<Self> {
        let mut env = Self::default();
        match name.trim().to_ascii_lowercase().as_str() {
            "studio" => {
                env.sky_mode = SkyMode3D::Gradient;
                env.sky_top_color = [0.30, 0.34, 0.42];
                env.sky_horizon_color = [0.58, 0.62, 0.69];
                env.sky_ground_color = [0.22, 0.24, 0.28];
                env.sun_direction = [-0.42, -0.78, -0.46];
                env.sun_color = [1.0, 0.97, 0.93];
                env.sun_intensity = 2.3;
                env.ambient_intensity = 0.50;
                env.ibl_intensity = 0.85;
                env.tonemap = TonemapMode3D::AgX;
                env.exposure = 1.0;
                env.shadows_enabled = true;
                env.cloud_coverage = 0.0;
                env.horizon_haze = 0.15;
                Some(env)
            }
            "daylight" => {
                env.sky_mode = SkyMode3D::Procedural;
                env.sun_direction = [-0.45, -0.75, -0.48];
                env.sun_color = [1.0, 0.96, 0.88];
                env.sun_intensity = 2.6;
                env.ambient_intensity = 0.40;
                env.ibl_intensity = 0.72;
                env.tonemap = TonemapMode3D::AgX;
                env.exposure = 1.0;
                env.cloud_coverage = 0.45;
                env.horizon_haze = 0.38;
                Some(env)
            }
            "stylized" => {
                env.sky_mode = SkyMode3D::Gradient;
                env.sky_top_color = [0.36, 0.56, 0.88];
                env.sky_horizon_color = [0.76, 0.86, 0.98];
                env.sky_ground_color = [0.28, 0.32, 0.40];
                env.sun_direction = [-0.38, -0.76, -0.52];
                env.sun_color = [1.0, 0.98, 0.92];
                env.sun_intensity = 2.2;
                env.ambient_intensity = 0.58;
                env.ibl_intensity = 0.82;
                env.tonemap = TonemapMode3D::Neutral;
                env.exposure = 1.05;
                env.cloud_coverage = 0.50;
                env.horizon_haze = 0.35;
                Some(env)
            }
            "scifi" | "sci_fi" | "sci-fi" => {
                env.sky_mode = SkyMode3D::Gradient;
                env.sky_top_color = [0.06, 0.08, 0.14];
                env.sky_horizon_color = [0.16, 0.22, 0.32];
                env.sky_ground_color = [0.05, 0.06, 0.09];
                env.sun_direction = [-0.35, -0.68, -0.64];
                env.sun_color = [0.82, 0.92, 1.0];
                env.sun_intensity = 2.8;
                env.ambient_intensity = 0.32;
                env.ibl_intensity = 0.90;
                env.tonemap = TonemapMode3D::AgX;
                env.exposure = 1.05;
                env.cloud_coverage = 0.0;
                env.horizon_haze = 0.15;
                Some(env)
            }
            "golden_hour" | "goldenhour" => {
                env.sky_mode = SkyMode3D::Procedural;
                env.sky_top_color = [0.22, 0.36, 0.64];
                env.sky_horizon_color = [0.96, 0.68, 0.42];
                env.sky_ground_color = [0.20, 0.14, 0.10];
                env.sun_direction = [-0.62, -0.24, -0.74];
                env.sun_color = [1.0, 0.78, 0.48];
                env.sun_intensity = 3.1;
                env.ambient_intensity = 0.42;
                env.ibl_intensity = 0.80;
                env.fog_enabled = true;
                env.fog_color = [0.92, 0.68, 0.45];
                env.fog_density = 0.015;
                env.fog_start = 16.0;
                env.fog_end = 160.0;
                env.fog_height_falloff = 0.08;
                env.volumetric_intensity = 0.35;
                env.grade_temperature = 0.14;
                env.tonemap = TonemapMode3D::AgX;
                env.cloud_coverage = 0.35;
                env.horizon_haze = 0.65;
                Some(env)
            }
            "noir" => {
                env.sky_mode = SkyMode3D::Gradient;
                env.sky_top_color = [0.05, 0.06, 0.09];
                env.sky_horizon_color = [0.14, 0.16, 0.21];
                env.sky_ground_color = [0.03, 0.04, 0.06];
                env.sun_direction = [-0.55, -0.62, -0.56];
                env.sun_color = [0.88, 0.92, 1.0];
                env.sun_intensity = 2.0;
                env.ambient_intensity = 0.14;
                env.ibl_intensity = 0.35;
                env.fog_enabled = true;
                env.fog_color = [0.10, 0.12, 0.16];
                env.fog_density = 0.022;
                env.volumetric_intensity = 0.30;
                env.grade_saturation = 0.18;
                env.grade_contrast = 1.22;
                env.film_grain = 0.06;
                env.tonemap = TonemapMode3D::AgX;
                Some(env)
            }
            "neon_club" | "neonclub" => {
                env.sky_mode = SkyMode3D::Gradient;
                env.sky_top_color = [0.03, 0.02, 0.08];
                env.sky_horizon_color = [0.10, 0.04, 0.18];
                env.sky_ground_color = [0.02, 0.02, 0.05];
                env.sun_direction = [-0.30, -0.80, -0.52];
                env.sun_color = [0.65, 0.72, 1.0];
                env.sun_intensity = 0.4;
                env.ambient_intensity = 0.16;
                env.ibl_intensity = 0.55;
                env.fog_enabled = true;
                env.fog_color = [0.08, 0.05, 0.14];
                env.fog_density = 0.02;
                env.volumetric_intensity = 0.45;
                env.grade_contrast = 1.12;
                env.grade_saturation = 1.18;
                env.tonemap = TonemapMode3D::AgX;
                Some(env)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Billboard3D {
    #[serde(default = "default_billboard_size")]
    pub size: [f32; 2],
    #[serde(default = "default_white")]
    pub color: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    #[serde(default = "default_true")]
    pub pixel_art: bool,
    #[serde(default)]
    pub cylindrical: bool,
    #[serde(default = "default_true")]
    pub unlit: bool,
}

impl Default for Billboard3D {
    fn default() -> Self {
        Self {
            size: default_billboard_size(),
            color: default_white(),
            texture: None,
            pixel_art: true,
            cylindrical: false,
            unlit: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle3D {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub age: f32,
    pub lifetime: f32,
    pub size_start: f32,
    pub size_end: f32,
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEmitter3D {
    #[serde(default = "default_true")]
    pub emitting: bool,
    #[serde(default)]
    pub one_shot: bool,
    #[serde(default = "default_p3d_rate")]
    pub rate: f32,
    #[serde(default = "default_p3d_max")]
    pub max_particles: u32,
    #[serde(default = "default_p3d_lifetime")]
    pub lifetime: [f32; 2],
    #[serde(default = "default_p3d_speed")]
    pub speed: [f32; 2],
    #[serde(default = "default_p3d_spread")]
    pub spread_deg: f32,
    #[serde(default = "default_p3d_dir")]
    pub direction: [f32; 3],
    #[serde(default = "default_p3d_gravity")]
    pub gravity: [f32; 3],
    #[serde(default = "default_p3d_size_start")]
    pub size_start: f32,
    #[serde(default = "default_p3d_size_end")]
    pub size_end: f32,
    #[serde(default = "default_p3d_color_start")]
    pub color_start: [f32; 4],
    #[serde(default = "default_p3d_color_end")]
    pub color_end: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    #[serde(default = "default_true")]
    pub additive: bool,
    #[serde(default)]
    pub local_space: bool,
    #[serde(default)]
    pub auto_despawn: bool,
    #[serde(skip)]
    pub spawn_accum: f32,
    #[serde(skip)]
    pub burst_queue: u32,
    #[serde(skip)]
    pub particles: Vec<Particle3D>,
}

impl Default for ParticleEmitter3D {
    fn default() -> Self {
        Self {
            emitting: true,
            one_shot: false,
            rate: default_p3d_rate(),
            max_particles: default_p3d_max(),
            lifetime: default_p3d_lifetime(),
            speed: default_p3d_speed(),
            spread_deg: default_p3d_spread(),
            direction: default_p3d_dir(),
            gravity: default_p3d_gravity(),
            size_start: default_p3d_size_start(),
            size_end: default_p3d_size_end(),
            color_start: default_p3d_color_start(),
            color_end: default_p3d_color_end(),
            texture: None,
            additive: true,
            local_space: false,
            auto_despawn: false,
            spawn_accum: 0.0,
            burst_queue: 0,
            particles: Vec::new(),
        }
    }
}

fn next_rand_unit(rng: &mut u64) -> f32 {
    let mut x = *rng;
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *rng = x;
    ((x >> 40) as f32) / 16777215.0
}

impl ParticleEmitter3D {
    pub fn step(&mut self, dt: f32, origin: [f32; 3], rng: &mut u64) {
        for p in &mut self.particles {
            p.age += dt;
            p.vel[0] += self.gravity[0] * dt;
            p.vel[1] += self.gravity[1] * dt;
            p.vel[2] += self.gravity[2] * dt;
            p.pos[0] += p.vel[0] * dt;
            p.pos[1] += p.vel[1] * dt;
            p.pos[2] += p.vel[2] * dt;
        }
        self.particles.retain(|p| p.age < p.lifetime);

        let mut to_spawn = self.burst_queue;
        self.burst_queue = 0;
        if self.emitting && self.rate > 0.0 {
            self.spawn_accum += self.rate * dt;
            let count = self.spawn_accum.floor() as u32;
            self.spawn_accum -= count as f32;
            to_spawn = to_spawn.saturating_add(count);
            if self.one_shot && to_spawn > 0 {
                self.emitting = false;
            }
        }

        let max_count = self.max_particles as usize;
        let base_dir = Vec3::from_array(self.direction).normalize_or_zero();
        let dir = if base_dir.length_squared() < 1e-5 {
            Vec3::Y
        } else {
            base_dir
        };
        let up_ref = if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
        let tangent = dir.cross(up_ref).normalize_or_zero();
        let bitangent = dir.cross(tangent).normalize_or_zero();
        let spread_rad = self.spread_deg.clamp(0.0, 180.0).to_radians();

        for _ in 0..to_spawn {
            if self.particles.len() >= max_count {
                break;
            }
            let r1 = next_rand_unit(rng);
            let r2 = next_rand_unit(rng);
            let r3 = next_rand_unit(rng);
            let r4 = next_rand_unit(rng);

            let cos_max = spread_rad.cos();
            let cos_theta = 1.0 - r1 * (1.0 - cos_max);
            let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
            let phi = r2 * std::f32::consts::TAU;
            let sample_dir =
                (dir * cos_theta + (tangent * phi.cos() + bitangent * phi.sin()) * sin_theta)
                    .normalize_or_zero();
            let spd = self.speed[0] + (self.speed[1] - self.speed[0]) * r3;
            let life = (self.lifetime[0] + (self.lifetime[1] - self.lifetime[0]) * r4).max(0.05);
            let spawn_pos = if self.local_space {
                [0.0, 0.0, 0.0]
            } else {
                origin
            };
            self.particles.push(Particle3D {
                pos: spawn_pos,
                vel: (sample_dir * spd).to_array(),
                age: 0.0,
                lifetime: life,
                size_start: self.size_start,
                size_end: self.size_end,
                color_start: self.color_start,
                color_end: self.color_end,
            });
        }
    }
}

pub fn transform_quat(tr: &Transform) -> Quat {
    Quat::from_euler(
        glam::EulerRot::XYZ,
        tr.rotation_deg[0].to_radians(),
        tr.rotation_deg[1].to_radians(),
        tr.rotation_deg[2].to_radians(),
    )
}

pub fn transform_forward(tr: &Transform) -> [f32; 3] {
    (transform_quat(tr) * Vec3::NEG_Z)
        .normalize_or_zero()
        .to_array()
}

pub fn transform_right(tr: &Transform) -> [f32; 3] {
    (transform_quat(tr) * Vec3::X)
        .normalize_or_zero()
        .to_array()
}

pub fn transform_up(tr: &Transform) -> [f32; 3] {
    (transform_quat(tr) * Vec3::Y)
        .normalize_or_zero()
        .to_array()
}

pub fn rotation_deg_looking_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [f32; 3] {
    let e = Vec3::from_array(eye);
    let t = Vec3::from_array(target);
    let forward = (t - e).normalize_or_zero();
    if forward.length_squared() < 1e-6 {
        return [0.0, 0.0, 0.0];
    }
    let up_v = Vec3::from_array(up).normalize_or_zero();
    let fallback_up = if forward.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let u = if up_v.length_squared() < 1e-6 || up_v.dot(forward).abs() > 0.999 {
        fallback_up
    } else {
        up_v
    };
    let right = forward.cross(u).normalize_or_zero();
    let true_up = right.cross(forward).normalize_or_zero();
    let rot = Quat::from_mat3(&glam::Mat3::from_cols(right, true_up, -forward));
    let (rx, ry, rz) = rot.to_euler(glam::EulerRot::XYZ);
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

#[cfg(test)]
mod tests {
    use super::{Environment3D, Light3D, LightKind3D, Material3D, SkyMode3D, TonemapMode3D};

    #[test]
    fn legacy_material3d_ron_defaults_pixel_art_false() {
        let legacy = "(base_color: (1.0, 0.8, 0.6, 1.0), roughness: 0.7)";
        let mat: Material3D = ron::from_str(legacy).unwrap();
        assert!(!mat.pixel_art);
        assert!((mat.roughness - 0.7).abs() < 1e-5);
    }

    #[test]
    fn legacy_env3d_and_light3d_ron_deserialize_with_defaults() {
        let legacy_env = r#"(
            sky_mode: Gradient,
            sun_intensity: 1.8,
            fog_enabled: true,
        )"#;
        let env: Environment3D = ron::from_str(legacy_env).unwrap();
        assert_eq!(env.sky_mode, SkyMode3D::Gradient);
        assert!((env.sun_intensity - 1.8).abs() < 1e-5);
        assert!(env.fog_enabled);
        assert!(env.hdri_path.is_none());
        assert!((env.grade_saturation - 1.0).abs() < 1e-5);
        assert!((env.grade_contrast - 1.0).abs() < 1e-5);
        assert_eq!(env.volumetric_steps, 24);
        assert!(!env.dof_enabled);

        let legacy_light = r#"(
            kind: Spot(range: 18.0, inner_cone_deg: 15.0, outer_cone_deg: 30.0),
            intensity: 4.5,
        )"#;
        let lgt: Light3D = ron::from_str(legacy_light).unwrap();
        assert!((lgt.intensity - 4.5).abs() < 1e-5);
        assert!((lgt.volumetric - 0.0).abs() < 1e-5);
        assert!((lgt.shadow_bias - 0.0015).abs() < 1e-5);

        let area = Light3D {
            kind: LightKind3D::Area {
                width: 3.0,
                height: 1.5,
                range: 14.0,
                double_sided: true,
            },
            ..Default::default()
        };
        let area_ron = ron::to_string(&area).unwrap();
        let area_back: Light3D = ron::from_str(&area_ron).unwrap();
        assert_eq!(area, area_back);
    }

    #[test]
    fn cinematic_env3d_presets_load_cleanly() {
        let gh = Environment3D::from_preset("golden_hour").unwrap();
        assert!(gh.fog_enabled);
        assert!(gh.fog_height_falloff > 0.0);
        assert!(gh.volumetric_intensity > 0.0);
        assert_eq!(gh.tonemap, TonemapMode3D::AgX);

        let noir = Environment3D::from_preset("noir").unwrap();
        assert!(noir.grade_saturation < 0.3);
        assert!(noir.grade_contrast > 1.1);
        assert!(noir.film_grain > 0.0);

        let club = Environment3D::from_preset("neon_club").unwrap();
        assert!(club.volumetric_intensity > 0.3);
    }
}
