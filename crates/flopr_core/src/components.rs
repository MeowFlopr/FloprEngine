use crate::scene3d::{
    Animator3D, Billboard3D, Decal3D, Environment3D, Light3D, Material3D, ParticleEmitter3D,
    ReflectionProbe3D,
};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Scene/project schemas serialized via RON.
///
/// INVARIANT: Every newly added field on persisted structs/enums must use `#[serde(default ...)]`
/// so older `.ron` scenes and prefabs continue to deserialize without breaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewMode {
    #[default]
    Mode2D,
    Mode3D,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ScriptValue {
    Float(f64),
    Int(i64),
    Bool(bool),
    String(String),
    Array(Vec<ScriptValue>),
    Map(BTreeMap<String, ScriptValue>),
}

impl Default for ScriptValue {
    fn default() -> Self {
        Self::Float(0.0)
    }
}

impl ScriptValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Int(v) => Some(*v as f64),
            _ => None,
        }
    }
}

pub fn default_gravity() -> [f32; 2] {
    [0.0, -920.0]
}

pub fn default_gravity_3d() -> [f32; 3] {
    [0.0, -9.81, 0.0]
}

pub fn default_input_map() -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    map.insert(
        String::from("move_left"),
        vec![String::from("a"), String::from("left")],
    );
    map.insert(
        String::from("move_right"),
        vec![String::from("d"), String::from("right")],
    );
    map.insert(
        String::from("move_up"),
        vec![String::from("w"), String::from("up")],
    );
    map.insert(
        String::from("move_down"),
        vec![String::from("s"), String::from("down")],
    );
    map.insert(
        String::from("jump"),
        vec![
            String::from("space"),
            String::from("w"),
            String::from("up"),
        ],
    );
    map.insert(
        String::from("action"),
        vec![String::from("e"), String::from("enter")],
    );
    map.insert(
        String::from("fire"),
        vec![String::from("mouse_left"), String::from("j")],
    );
    map
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_vec2_one() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_pivot() -> [f32; 2] {
    [0.5, 0.5]
}

fn default_particle_rate() -> f32 {
    20.0
}

fn default_max_particles() -> u32 {
    128
}

fn default_particle_lifetime() -> [f32; 2] {
    [0.4, 0.9]
}

fn default_particle_speed() -> [f32; 2] {
    [40.0, 120.0]
}

fn default_particle_direction() -> f32 {
    90.0
}

fn default_particle_spread() -> f32 {
    360.0
}

fn default_particle_gravity() -> [f32; 2] {
    [0.0, -200.0]
}

fn default_particle_size_start() -> f32 {
    8.0
}

fn default_particle_size_end() -> f32 {
    1.0
}

fn default_particle_color_start() -> [f32; 4] {
    [1.0, 0.9, 0.5, 1.0]
}

fn default_particle_color_end() -> [f32; 4] {
    [1.0, 0.4, 0.1, 0.0]
}

fn default_sheet_grid() -> [u32; 2] {
    [1, 1]
}

fn default_anim_fps() -> f32 {
    8.0
}

fn default_collision_layer() -> u32 {
    1
}

fn default_collision_mask() -> u32 {
    u32::MAX
}

fn default_tile_size() -> [f32; 2] {
    [32.0, 32.0]
}

fn default_ui_size() -> [f32; 2] {
    [160.0, 36.0]
}

fn default_window_size() -> [u32; 2] {
    [1280, 720]
}

fn default_follow_smooth() -> f32 {
    8.0
}

fn default_light_radius() -> f32 {
    180.0
}

fn default_grid_cols() -> u32 {
    2
}

fn default_ui_font_size() -> f32 {
    16.0
}

fn default_slider_track() -> [f32; 4] {
    [0.22, 0.25, 0.30, 0.95]
}

fn default_slider_fill() -> [f32; 4] {
    [0.35, 0.65, 0.95, 1.0]
}

fn default_white() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

fn default_keycap_bg() -> [f32; 4] {
    [0.16, 0.17, 0.20, 0.96]
}

fn default_keycap_border() -> [f32; 4] {
    [0.62, 0.64, 0.68, 1.0]
}

fn default_keycap_font_size() -> f32 {
    15.0
}

fn default_trail_color() -> [f32; 4] {
    [0.95, 0.90, 0.78, 0.85]
}

fn default_text_shadow_offset() -> [f32; 2] {
    [0.0, 2.0]
}

fn default_text_shadow_color() -> [f32; 4] {
    [0.0, 0.0, 0.0, 0.65]
}

fn default_text_outline_width() -> f32 {
    1.5
}

fn default_text_outline_color() -> [f32; 4] {
    [0.0, 0.0, 0.0, 0.9]
}

fn is_zero_f32(v: &f32) -> bool {
    v.abs() < 1e-6
}

fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_zero_vec3(v: &[f32; 3]) -> bool {
    v[0].abs() < 1e-6 && v[1].abs() < 1e-6 && v[2].abs() < 1e-6
}

fn default_input_bg() -> [f32; 4] {
    [0.14, 0.16, 0.20, 0.95]
}

fn default_max_input_len() -> u32 {
    128
}

fn default_android_package() -> String {
    String::from("com.flopr.game")
}

fn default_android_version_code() -> u32 {
    1
}

fn default_android_version_name() -> String {
    String::from("1.0.0")
}

fn default_android_min_sdk() -> u32 {
    26
}

fn default_android_target_sdk() -> u32 {
    35
}

fn default_android_orientation() -> String {
    String::from("landscape")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AndroidConfig {
    #[serde(default = "default_android_package")]
    pub package_id: String,
    #[serde(default = "default_android_version_code")]
    pub version_code: u32,
    #[serde(default = "default_android_version_name")]
    pub version_name: String,
    #[serde(default = "default_android_min_sdk")]
    pub min_sdk: u32,
    #[serde(default = "default_android_target_sdk")]
    pub target_sdk: u32,
    #[serde(default = "default_android_orientation")]
    pub orientation: String,
    #[serde(default)]
    pub icon_path: Option<String>,
}

impl Default for AndroidConfig {
    fn default() -> Self {
        Self {
            package_id: default_android_package(),
            version_code: default_android_version_code(),
            version_name: default_android_version_name(),
            min_sdk: default_android_min_sdk(),
            target_sdk: default_android_target_sdk(),
            orientation: default_android_orientation(),
            icon_path: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StartupLogoMode {
    #[default]
    EngineLogo,
    CustomImage,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StartupAnimationStyle {
    #[default]
    MorphingEmblem,
    MinimalSweep,
    CinematicFade,
    None,
}

fn default_startup_bg() -> [f32; 4] {
    [0.055, 0.067, 0.094, 1.0]
}

fn default_startup_accent() -> [f32; 4] {
    [0.616, 0.510, 1.0, 1.0]
}

fn default_fade_out_secs() -> f32 {
    0.25
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartupConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub logo_mode: StartupLogoMode,
    #[serde(default)]
    pub animation_style: StartupAnimationStyle,
    #[serde(default)]
    pub custom_logo_path: Option<String>,
    #[serde(default = "default_startup_bg")]
    pub background_color: [f32; 4],
    #[serde(default = "default_startup_accent")]
    pub accent_color: [f32; 4],
    #[serde(default = "default_true")]
    pub show_progress_bar: bool,
    #[serde(default = "default_true")]
    pub show_title: bool,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default = "default_true")]
    pub skippable: bool,
    #[serde(default)]
    pub min_duration: f32,
    #[serde(default = "default_fade_out_secs")]
    pub fade_out_secs: f32,
    #[serde(default = "default_true")]
    pub scene_transition_overlay: bool,
}

impl Default for StartupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            logo_mode: StartupLogoMode::EngineLogo,
            animation_style: StartupAnimationStyle::MorphingEmblem,
            custom_logo_path: None,
            background_color: default_startup_bg(),
            accent_color: default_startup_accent(),
            show_progress_bar: true,
            show_title: true,
            subtitle: None,
            skippable: true,
            min_duration: 0.0,
            fade_out_secs: default_fade_out_secs(),
            scene_transition_overlay: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub name: String,
    pub start_scene: String,
    pub default_view: ViewMode,
    pub fixed_dt: f32,
    #[serde(default = "default_gravity")]
    pub gravity: [f32; 2],
    #[serde(default = "default_gravity_3d")]
    pub gravity_3d: [f32; 3],
    #[serde(default = "default_input_map")]
    pub input_map: BTreeMap<String, Vec<String>>,
    #[serde(default = "default_window_size")]
    pub window_size: [u32; 2],
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default = "default_true")]
    pub vsync: bool,
    #[serde(default)]
    pub ui_reference_size: [f32; 2],
    #[serde(default)]
    pub default_font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
    #[serde(default)]
    pub android: AndroidConfig,
    #[serde(default)]
    pub startup: StartupConfig,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: String::from("FloprGame"),
            start_scene: String::from("scenes/main.ron"),
            default_view: ViewMode::Mode2D,
            fixed_dt: 1.0 / 60.0,
            gravity: default_gravity(),
            gravity_3d: default_gravity_3d(),
            input_map: default_input_map(),
            window_size: default_window_size(),
            fullscreen: false,
            vsync: true,
            ui_reference_size: [0.0, 0.0],
            default_font: None,
            icon_path: None,
            android: AndroidConfig::default(),
            startup: StartupConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityMeta {
    pub id: u64,
    pub name: String,
    pub tag: String,
    pub active: bool,
    #[serde(default)]
    pub parent: Option<u64>,
    #[serde(default)]
    pub persistent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab_source: Option<String>,
}

/// Local TRS transform; rotations are Euler XYZ in degrees (`glam::EulerRot::XYZ`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl Transform {
    pub fn matrix(&self) -> Mat4 {
        let rot = Quat::from_euler(
            glam::EulerRot::XYZ,
            self.rotation_deg[0].to_radians(),
            self.rotation_deg[1].to_radians(),
            self.rotation_deg[2].to_radians(),
        );
        Mat4::from_scale_rotation_translation(
            Vec3::from_array(self.scale),
            rot,
            Vec3::from_array(self.position),
        )
    }

    pub fn from_matrix(m: Mat4) -> Self {
        let (scale, rot, pos) = m.to_scale_rotation_translation();
        let (rx, ry, rz) = rot.to_euler(glam::EulerRot::XYZ);
        Self {
            position: pos.to_array(),
            rotation_deg: [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()],
            scale: scale.to_array(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BlendMode2D {
    #[default]
    Alpha,
    Additive,
}

/// 2D sprite component (`color` is sRGB `[0.0..1.0]`; `pivot` `[0..1]` is shared across render and 2D picking).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sprite2D {
    pub size: [f32; 2],
    pub color: [f32; 4],
    pub layer: i32,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    #[serde(default = "default_true")]
    pub pixel_art: bool,
    #[serde(default = "default_sheet_grid")]
    pub sheet_grid: [u32; 2],
    #[serde(default)]
    pub frame: u32,
    #[serde(default)]
    pub blend_mode: BlendMode2D,
    #[serde(default = "default_vec2_one")]
    pub parallax_factor: [f32; 2],
    #[serde(default = "default_vec2_one")]
    pub uv_scale: [f32; 2],
    #[serde(default)]
    pub uv_offset: [f32; 2],
    #[serde(default)]
    pub y_sort: bool,
    #[serde(default = "default_pivot")]
    pub pivot: [f32; 2],
    #[serde(default)]
    pub y_sort_offset: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nine_slice: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_rect: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<String>,
    #[serde(default)]
    pub shader_params: [f32; 4],
}

impl Default for Sprite2D {
    fn default() -> Self {
        Self {
            size: [64.0, 64.0],
            color: [1.0, 1.0, 1.0, 1.0],
            layer: 0,
            texture: None,
            flip_x: false,
            flip_y: false,
            pixel_art: true,
            sheet_grid: [1, 1],
            frame: 0,
            blend_mode: BlendMode2D::Alpha,
            parallax_factor: [1.0, 1.0],
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
            y_sort: false,
            pivot: [0.5, 0.5],
            y_sort_offset: 0.0,
            nine_slice: None,
            clip_rect: None,
            shader: None,
            shader_params: [0.0, 0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle2D {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub age: f32,
    pub lifetime: f32,
    pub size_start: f32,
    pub size_end: f32,
    pub rotation: f32,
    pub angular_vel: f32,
    pub color_start: [f32; 4],
    pub color_end: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticleEmitter2D {
    #[serde(default = "default_true")]
    pub emitting: bool,
    #[serde(default)]
    pub one_shot: bool,
    #[serde(default = "default_particle_rate")]
    pub rate: f32,
    #[serde(default = "default_max_particles")]
    pub max_particles: u32,
    #[serde(default = "default_particle_lifetime")]
    pub lifetime: [f32; 2],
    #[serde(default = "default_particle_speed")]
    pub speed: [f32; 2],
    #[serde(default = "default_particle_direction")]
    pub direction_deg: f32,
    #[serde(default = "default_particle_spread")]
    pub spread_deg: f32,
    #[serde(default = "default_particle_gravity")]
    pub gravity: [f32; 2],
    #[serde(default = "default_particle_size_start")]
    pub size_start: f32,
    #[serde(default = "default_particle_size_end")]
    pub size_end: f32,
    #[serde(default = "default_particle_color_start")]
    pub color_start: [f32; 4],
    #[serde(default = "default_particle_color_end")]
    pub color_end: [f32; 4],
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub blend_mode: BlendMode2D,
    #[serde(default)]
    pub texture: Option<String>,
    #[serde(default = "default_true")]
    pub pixel_art: bool,
    #[serde(default)]
    pub local_space: bool,
    #[serde(default)]
    pub auto_despawn: bool,
    #[serde(skip)]
    pub spawn_accum: f32,
    #[serde(skip)]
    pub burst_queue: u32,
    #[serde(skip)]
    pub particles: Vec<Particle2D>,
}

impl Default for ParticleEmitter2D {
    fn default() -> Self {
        Self {
            emitting: true,
            one_shot: false,
            rate: default_particle_rate(),
            max_particles: default_max_particles(),
            lifetime: default_particle_lifetime(),
            speed: default_particle_speed(),
            direction_deg: default_particle_direction(),
            spread_deg: default_particle_spread(),
            gravity: default_particle_gravity(),
            size_start: default_particle_size_start(),
            size_end: default_particle_size_end(),
            color_start: default_particle_color_start(),
            color_end: default_particle_color_end(),
            layer: 1,
            blend_mode: BlendMode2D::Additive,
            texture: None,
            pixel_art: true,
            local_space: false,
            auto_despawn: false,
            spawn_accum: 0.0,
            burst_queue: 0,
            particles: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EasingKind {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    BounceOut,
    BackOut,
}

impl EasingKind {
    pub fn from_name(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ease_in" | "easein" | "in" => Self::EaseIn,
            "ease_out" | "easeout" | "out" => Self::EaseOut,
            "ease_in_out" | "easeinout" | "in_out" => Self::EaseInOut,
            "bounce_out" | "bounceout" | "bounce" => Self::BounceOut,
            "back_out" | "backout" | "back" => Self::BackOut,
            _ => Self::Linear,
        }
    }

    pub fn eval(self, raw_t: f32) -> f32 {
        let t = raw_t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::BounceOut => {
                let n1 = 7.5625;
                let d1 = 2.75;
                if t < 1.0 / d1 {
                    n1 * t * t
                } else if t < 2.0 / d1 {
                    let u = t - 1.5 / d1;
                    n1 * u * u + 0.75
                } else if t < 2.5 / d1 {
                    let u = t - 2.25 / d1;
                    n1 * u * u + 0.9375
                } else {
                    let u = t - 2.625 / d1;
                    n1 * u * u + 0.984375
                }
            }
            Self::BackOut => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweenProperty {
    PosX,
    PosY,
    PosZ,
    RotX,
    RotY,
    RotZ,
    ScaleX,
    ScaleY,
    ScaleZ,
    Alpha,
    ColorR,
    ColorG,
    ColorB,
    UiOffsetX,
    UiOffsetY,
    UiWidth,
    UiHeight,
    UiScale,
    CameraFov,
    CameraTargetX,
    CameraTargetY,
    CameraTargetZ,
    LightIntensity,
}

impl TweenProperty {
    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "x" | "pos_x" | "position_x" => Some(Self::PosX),
            "y" | "pos_y" | "position_y" => Some(Self::PosY),
            "z" | "pos_z" | "position_z" => Some(Self::PosZ),
            "rot_x" | "rotation_x" => Some(Self::RotX),
            "rot_y" | "rotation_y" => Some(Self::RotY),
            "rot" | "rot_z" | "rotation" | "rotation_z" => Some(Self::RotZ),
            "scale_x" | "sx" => Some(Self::ScaleX),
            "scale_y" | "sy" => Some(Self::ScaleY),
            "scale_z" | "sz" => Some(Self::ScaleZ),
            "alpha" | "a" => Some(Self::Alpha),
            "r" | "color_r" => Some(Self::ColorR),
            "g" | "color_g" => Some(Self::ColorG),
            "b" | "color_b" => Some(Self::ColorB),
            "offset_x" | "ui_x" | "ui_offset_x" => Some(Self::UiOffsetX),
            "offset_y" | "ui_y" | "ui_offset_y" => Some(Self::UiOffsetY),
            "width" | "size_x" | "ui_w" | "ui_width" => Some(Self::UiWidth),
            "height" | "size_y" | "ui_h" | "ui_height" => Some(Self::UiHeight),
            "ui_scale" => Some(Self::UiScale),
            "fov" | "camera_fov" => Some(Self::CameraFov),
            "target_x" | "camera_target_x" => Some(Self::CameraTargetX),
            "target_y" | "camera_target_y" => Some(Self::CameraTargetY),
            "target_z" | "camera_target_z" => Some(Self::CameraTargetZ),
            "light_intensity" | "intensity" => Some(Self::LightIntensity),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScriptTween {
    pub id: u64,
    pub entity_id: u64,
    pub property: TweenProperty,
    pub from: f32,
    pub to: f32,
    pub elapsed: f32,
    pub duration: f32,
    pub easing: EasingKind,
}

#[derive(Debug, Clone)]
pub struct ScriptTimer {
    pub id: u64,
    pub owner_id: u64,
    pub name: String,
    pub remaining: f32,
    pub duration: f32,
    pub repeating: bool,
    pub event_name: String,
    pub event_data: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpriteAnimClip {
    #[serde(default)]
    pub start_frame: u32,
    #[serde(default)]
    pub end_frame: u32,
    #[serde(default = "default_anim_fps")]
    pub fps: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
}

impl Default for SpriteAnimClip {
    fn default() -> Self {
        Self {
            start_frame: 0,
            end_frame: 1,
            fps: 8.0,
            looping: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpriteAnimation {
    #[serde(default = "default_anim_fps")]
    pub fps: f32,
    #[serde(default)]
    pub start_frame: u32,
    #[serde(default)]
    pub end_frame: u32,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default = "default_true")]
    pub playing: bool,
    #[serde(default)]
    pub clips: BTreeMap<String, SpriteAnimClip>,
    #[serde(default)]
    pub current_clip: Option<String>,
    #[serde(skip)]
    pub timer: f32,
}

impl Default for SpriteAnimation {
    fn default() -> Self {
        Self {
            fps: 8.0,
            start_frame: 0,
            end_frame: 1,
            looping: true,
            playing: true,
            clips: BTreeMap::new(),
            current_clip: None,
            timer: 0.0,
        }
    }
}

impl SpriteAnimation {
    pub fn active_params(&self) -> (u32, u32, f32, bool) {
        if !self.clips.is_empty()
            && let Some(name) = &self.current_clip
            && let Some(clip) = self.clips.get(name)
        {
            return (clip.start_frame, clip.end_frame, clip.fps, clip.looping);
        }
        (self.start_frame, self.end_frame, self.fps, self.looping)
    }

    pub fn play_clip(&mut self, name: &str) -> bool {
        let Some(clip) = self.clips.get(name).copied() else {
            return false;
        };
        if self.current_clip.as_deref() == Some(name) && self.playing {
            return true;
        }
        self.current_clip = Some(name.to_string());
        self.start_frame = clip.start_frame;
        self.end_frame = clip.end_frame;
        self.fps = clip.fps;
        self.looping = clip.looping;
        self.playing = true;
        self.timer = 0.0;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TileMap2D {
    #[serde(default = "default_tile_size")]
    pub tile_size: [f32; 2],
    #[serde(default)]
    pub tileset: Option<String>,
    #[serde(default = "default_sheet_grid")]
    pub sheet_grid: [u32; 2],
    #[serde(default = "default_true")]
    pub pixel_art: bool,
    #[serde(default)]
    pub layer: i32,
    #[serde(default = "default_true")]
    pub solid: bool,
    #[serde(default)]
    pub solid_tiles: BTreeSet<u32>,
    #[serde(default)]
    pub tiles: BTreeMap<(i32, i32), u32>,
}

impl Default for TileMap2D {
    fn default() -> Self {
        Self {
            tile_size: default_tile_size(),
            tileset: None,
            sheet_grid: [1, 1],
            pixel_art: true,
            layer: 0,
            solid: true,
            solid_tiles: BTreeSet::new(),
            tiles: BTreeMap::new(),
        }
    }
}

impl TileMap2D {
    pub fn is_tile_solid(&self, tile_id: u32) -> bool {
        self.solid && (self.solid_tiles.is_empty() || self.solid_tiles.contains(&tile_id))
    }

    pub fn fill_rect(&mut self, a: (i32, i32), b: (i32, i32), tile_id: Option<u32>) -> usize {
        let min_c = a.0.min(b.0);
        let max_c = a.0.max(b.0);
        let min_r = a.1.min(b.1);
        let max_r = a.1.max(b.1);
        let mut changed = 0usize;
        for col in min_c..=max_c {
            for row in min_r..=max_r {
                match tile_id {
                    Some(tid) => {
                        if self.tiles.get(&(col, row)) != Some(&tid) {
                            self.tiles.insert((col, row), tid);
                            changed += 1;
                        }
                    }
                    None => {
                        if self.tiles.remove(&(col, row)).is_some() {
                            changed += 1;
                        }
                    }
                }
            }
        }
        changed
    }

    pub fn flood_fill(
        &mut self,
        start: (i32, i32),
        replacement: Option<u32>,
        max_cells: usize,
    ) -> usize {
        let target = self.tiles.get(&start).copied();
        if target == replacement {
            return 0;
        }
        let (min_c, max_c, min_r, max_r) = if target.is_none() {
            if self.tiles.is_empty() {
                (start.0 - 32, start.0 + 32, start.1 - 32, start.1 + 32)
            } else {
                let mut min_c = start.0;
                let mut max_c = start.0;
                let mut min_r = start.1;
                let mut max_r = start.1;
                for &(c, r) in self.tiles.keys() {
                    min_c = min_c.min(c);
                    max_c = max_c.max(c);
                    min_r = min_r.min(r);
                    max_r = max_r.max(r);
                }
                (min_c - 2, max_c + 2, min_r - 2, max_r + 2)
            }
        } else {
            (i32::MIN, i32::MAX, i32::MIN, i32::MAX)
        };

        let mut queue = std::collections::VecDeque::from([start]);
        let mut visited = BTreeSet::from([start]);
        let mut changed = 0usize;
        let limit = max_cells.max(1);
        while let Some((c, r)) = queue.pop_front() {
            if changed >= limit {
                break;
            }
            if c < min_c || c > max_c || r < min_r || r > max_r {
                continue;
            }
            if self.tiles.get(&(c, r)).copied() != target {
                continue;
            }
            match replacement {
                Some(tid) => {
                    self.tiles.insert((c, r), tid);
                }
                None => {
                    self.tiles.remove(&(c, r));
                }
            }
            changed += 1;
            for next in [(c + 1, r), (c - 1, r), (c, r + 1), (c, r - 1)] {
                if next.0 >= min_c
                    && next.0 <= max_c
                    && next.1 >= min_r
                    && next.1 <= max_r
                    && visited.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiAnchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiAlign {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

impl UiAlign {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "start" | "left" | "top" => Some(Self::Start),
            "center" | "middle" => Some(Self::Center),
            "end" | "right" | "bottom" => Some(Self::End),
            "stretch" | "fill" => Some(Self::Stretch),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiKind {
    Panel {
        color: [f32; 4],
        border_color: [f32; 4],
        border_width: f32,
        #[serde(default)]
        corner_radius: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture: Option<String>,
        #[serde(default = "default_true")]
        pixel_art: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nine_slice: Option<[f32; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_color: Option<[f32; 4]>,
        #[serde(default)]
        shadow_offset: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gradient_bottom_color: Option<[f32; 4]>,
        #[serde(default)]
        chamfer: f32,
    },
    Label {
        text: String,
        font_size: f32,
        color: [f32; 4],
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        align: UiTextAlign,
        #[serde(default)]
        wrap: bool,
        #[serde(default)]
        visible_chars: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_color: Option<[f32; 4]>,
        #[serde(default)]
        shadow_offset: [f32; 2],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outline_color: Option<[f32; 4]>,
        #[serde(default)]
        outline_width: f32,
    },
    ProgressBar {
        value: f32,
        max: f32,
        fill_color: [f32; 4],
        bg_color: [f32; 4],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trail_value: Option<f32>,
        #[serde(default = "default_trail_color")]
        trail_color: [f32; 4],
        #[serde(default, skip_serializing_if = "is_zero_u16")]
        segments: u16,
        #[serde(default, skip_serializing_if = "is_zero_f32")]
        slant_deg: f32,
    },
    Keycap {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default = "default_keycap_bg")]
        bg_color: [f32; 4],
        #[serde(default = "default_keycap_border")]
        border_color: [f32; 4],
        #[serde(default = "default_white")]
        text_color: [f32; 4],
        #[serde(default = "default_keycap_font_size")]
        font_size: f32,
    },
    Button {
        text: String,
        font_size: f32,
        color: [f32; 4],
        hover_color: [f32; 4],
        text_color: [f32; 4],
        event: String,
        #[serde(default)]
        font: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        texture: Option<String>,
        #[serde(default = "default_true")]
        pixel_art: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nine_slice: Option<[f32; 4]>,
        #[serde(default)]
        corner_radius: f32,
        #[serde(default)]
        border_color: [f32; 4],
        #[serde(default)]
        border_width: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pressed_color: Option<[f32; 4]>,
    },
    Image {
        texture: String,
        color: [f32; 4],
        #[serde(default = "default_true")]
        pixel_art: bool,
        #[serde(default = "default_sheet_grid")]
        sheet_grid: [u32; 2],
        #[serde(default)]
        frame: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nine_slice: Option<[f32; 4]>,
    },
    HBox {
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        padding: [f32; 4],
        #[serde(default)]
        bg_color: [f32; 4],
        #[serde(default)]
        align: UiAlign,
        #[serde(default)]
        justify: UiAlign,
    },
    VBox {
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        padding: [f32; 4],
        #[serde(default)]
        bg_color: [f32; 4],
        #[serde(default)]
        align: UiAlign,
        #[serde(default)]
        justify: UiAlign,
    },
    Margin {
        #[serde(default)]
        padding: [f32; 4],
        #[serde(default)]
        bg_color: [f32; 4],
    },
    ScrollContainer {
        #[serde(default)]
        scroll_y: f32,
        #[serde(default)]
        content_height: f32,
        #[serde(default)]
        spacing: f32,
        #[serde(default)]
        padding: [f32; 4],
        #[serde(default)]
        bg_color: [f32; 4],
    },
    GridContainer {
        #[serde(default = "default_grid_cols")]
        columns: u32,
        #[serde(default)]
        spacing: [f32; 2],
        #[serde(default)]
        padding: [f32; 4],
        #[serde(default)]
        bg_color: [f32; 4],
    },
    Slider {
        #[serde(default)]
        value: f32,
        #[serde(default)]
        min: f32,
        #[serde(default = "default_one")]
        max: f32,
        #[serde(default = "default_slider_track")]
        track_color: [f32; 4],
        #[serde(default = "default_slider_fill")]
        fill_color: [f32; 4],
        #[serde(default = "default_white")]
        knob_color: [f32; 4],
        #[serde(default)]
        event: String,
    },
    Toggle {
        #[serde(default)]
        checked: bool,
        #[serde(default)]
        label: String,
        #[serde(default = "default_ui_font_size")]
        font_size: f32,
        #[serde(default = "default_slider_track")]
        box_color: [f32; 4],
        #[serde(default = "default_slider_fill")]
        check_color: [f32; 4],
        #[serde(default = "default_white")]
        text_color: [f32; 4],
        #[serde(default)]
        event: String,
        #[serde(default)]
        font: Option<String>,
    },
    TextInput {
        #[serde(default)]
        text: String,
        #[serde(default)]
        placeholder: String,
        #[serde(default = "default_ui_font_size")]
        font_size: f32,
        #[serde(default = "default_input_bg")]
        bg_color: [f32; 4],
        #[serde(default = "default_slider_fill")]
        border_color: [f32; 4],
        #[serde(default = "default_white")]
        text_color: [f32; 4],
        #[serde(default)]
        event: String,
        #[serde(default)]
        font: Option<String>,
        #[serde(default = "default_max_input_len")]
        max_len: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RichTextSpan {
    pub text: String,
    pub color: [f32; 4],
}

pub fn parse_rich_text(input: &str, default_color: [f32; 4]) -> Vec<RichTextSpan> {
    let mut spans: Vec<RichTextSpan> = Vec::new();
    let mut stack = vec![default_color];
    let mut buf = String::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after_open) = rest.strip_prefix("[color=") {
            if let Some(close_idx) = after_open.find(']') {
                let raw_color = &after_open[..close_idx];
                if let Some(parsed) = parse_rich_color(raw_color, default_color[3]) {
                    if !buf.is_empty() {
                        spans.push(RichTextSpan {
                            text: std::mem::take(&mut buf),
                            color: *stack.last().unwrap_or(&default_color),
                        });
                    }
                    stack.push(parsed);
                    rest = &after_open[close_idx + 1..];
                    continue;
                }
            }
        } else if let Some(after_close) = rest.strip_prefix("[/color]") {
            if !buf.is_empty() {
                spans.push(RichTextSpan {
                    text: std::mem::take(&mut buf),
                    color: *stack.last().unwrap_or(&default_color),
                });
            }
            if stack.len() > 1 {
                stack.pop();
            }
            rest = after_close;
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            buf.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    if !buf.is_empty() {
        spans.push(RichTextSpan {
            text: buf,
            color: *stack.last().unwrap_or(&default_color),
        });
    }
    spans
}

fn parse_rich_color(raw: &str, default_alpha: f32) -> Option<[f32; 4]> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
            return Some([r, g, b, default_alpha]);
        }
        if hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0;
            return Some([r, g, b, a * default_alpha]);
        }
        return None;
    }
    let rgb = match t.to_ascii_lowercase().as_str() {
        "red" => [1.0, 0.25, 0.25],
        "green" => [0.25, 0.95, 0.40],
        "blue" => [0.30, 0.55, 1.0],
        "yellow" => [1.0, 0.92, 0.25],
        "cyan" => [0.25, 0.95, 1.0],
        "white" => [1.0, 1.0, 1.0],
        "gold" => [1.0, 0.80, 0.20],
        "gray" | "grey" => [0.65, 0.68, 0.72],
        "orange" => [1.0, 0.55, 0.15],
        "purple" => [0.75, 0.35, 1.0],
        "black" => [0.05, 0.05, 0.05],
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], default_alpha])
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiTextShadow {
    #[serde(default = "default_text_shadow_offset")]
    pub offset: [f32; 2],
    #[serde(default = "default_text_shadow_color")]
    pub color: [f32; 4],
}

impl Default for UiTextShadow {
    fn default() -> Self {
        Self {
            offset: default_text_shadow_offset(),
            color: default_text_shadow_color(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiTextOutline {
    #[serde(default = "default_text_outline_width")]
    pub width: f32,
    #[serde(default = "default_text_outline_color")]
    pub color: [f32; 4],
}

impl Default for UiTextOutline {
    fn default() -> Self {
        Self {
            width: default_text_outline_width(),
            color: default_text_outline_color(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiElement {
    #[serde(default)]
    pub anchor: UiAnchor,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_ui_size")]
    pub size: [f32; 2],
    pub kind: UiKind,
    #[serde(default)]
    pub layer: i32,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_true")]
    pub show_focus_ring: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_color: Option<[f32; 4]>,
    #[serde(default = "default_one")]
    pub ui_scale: f32,
    #[serde(default, skip_serializing_if = "is_instant_ui")]
    pub transition_ms: u16,
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub letter_spacing: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_shadow: Option<UiTextShadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_outline: Option<UiTextOutline>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub tabular_nums: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_anchor_3d: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_anchor_entity: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_vec3")]
    pub world_anchor_offset: [f32; 3],
}

fn is_instant_ui(ms: &u16) -> bool {
    *ms == 0
}

impl Default for UiElement {
    fn default() -> Self {
        Self {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 16.0],
            size: [180.0, 32.0],
            kind: UiKind::Label {
                text: String::from("Label"),
                font_size: 16.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 0,
            visible: true,
            show_focus_ring: true,
            focus_color: None,
            ui_scale: 1.0,
            transition_ms: 0,
            letter_spacing: 0.0,
            text_shadow: None,
            text_outline: None,
            tabular_nums: false,
            world_anchor_3d: None,
            world_anchor_entity: None,
            world_anchor_offset: [0.0, 0.0, 0.0],
        }
    }
}

impl UiElement {
    pub fn alpha(&self) -> f32 {
        match &self.kind {
            UiKind::Panel { color, .. }
            | UiKind::Label { color, .. }
            | UiKind::Image { color, .. }
            | UiKind::Button { color, .. } => color[3],
            UiKind::ProgressBar { fill_color, .. } => fill_color[3],
            UiKind::Keycap { bg_color, .. } => bg_color[3],
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. }
            | UiKind::TextInput { bg_color, .. } => bg_color[3],
            UiKind::Slider { fill_color, .. } => fill_color[3],
            UiKind::Toggle { check_color, .. } => check_color[3],
        }
    }

    pub fn set_alpha(&mut self, alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        match &mut self.kind {
            UiKind::Panel {
                color,
                border_color,
                shadow_color,
                ..
            } => {
                color[3] = a;
                border_color[3] = a;
                if let Some(sc) = shadow_color {
                    sc[3] = a;
                }
            }
            UiKind::Label {
                color,
                shadow_color,
                outline_color,
                ..
            } => {
                color[3] = a;
                if let Some(sc) = shadow_color {
                    sc[3] = a;
                }
                if let Some(oc) = outline_color {
                    oc[3] = a;
                }
            }
            UiKind::Image { color, .. } => {
                color[3] = a;
            }
            UiKind::Button {
                color,
                hover_color,
                text_color,
                border_color,
                pressed_color,
                ..
            } => {
                color[3] = a;
                hover_color[3] = a;
                text_color[3] = a;
                border_color[3] = a;
                if let Some(pc) = pressed_color {
                    pc[3] = a;
                }
            }
            UiKind::ProgressBar {
                fill_color,
                bg_color,
                trail_color,
                ..
            } => {
                fill_color[3] = a;
                bg_color[3] = a;
                trail_color[3] = a;
            }
            UiKind::Keycap {
                bg_color,
                border_color,
                text_color,
                ..
            } => {
                bg_color[3] = a;
                border_color[3] = a;
                text_color[3] = a;
            }
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. } => {
                bg_color[3] = a;
            }
            UiKind::Slider {
                track_color,
                fill_color,
                knob_color,
                ..
            } => {
                track_color[3] = a;
                fill_color[3] = a;
                knob_color[3] = a;
            }
            UiKind::Toggle {
                box_color,
                check_color,
                text_color,
                ..
            } => {
                box_color[3] = a;
                check_color[3] = a;
                text_color[3] = a;
            }
            UiKind::TextInput {
                bg_color,
                border_color,
                text_color,
                ..
            } => {
                bg_color[3] = a;
                border_color[3] = a;
                text_color[3] = a;
            }
        }
    }

    pub fn set_color(&mut self, c: [f32; 4]) {
        match &mut self.kind {
            UiKind::Panel { color, .. }
            | UiKind::Label { color, .. }
            | UiKind::Image { color, .. }
            | UiKind::Button { color, .. } => {
                *color = c;
            }
            UiKind::ProgressBar { fill_color, .. } => {
                *fill_color = c;
            }
            UiKind::Keycap { bg_color, .. } => {
                *bg_color = c;
            }
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. }
            | UiKind::TextInput { bg_color, .. } => {
                *bg_color = c;
            }
            UiKind::Slider { fill_color, .. } => {
                *fill_color = c;
            }
            UiKind::Toggle { check_color, .. } => {
                *check_color = c;
            }
        }
    }

    pub fn color_rgba(&self) -> [f32; 4] {
        match &self.kind {
            UiKind::Panel { color, .. }
            | UiKind::Label { color, .. }
            | UiKind::Image { color, .. }
            | UiKind::Button { color, .. } => *color,
            UiKind::ProgressBar { fill_color, .. } => *fill_color,
            UiKind::Keycap { bg_color, .. } => *bg_color,
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. }
            | UiKind::TextInput { bg_color, .. } => *bg_color,
            UiKind::Slider { fill_color, .. } => *fill_color,
            UiKind::Toggle { check_color, .. } => *check_color,
        }
    }

    pub fn set_color_channel(&mut self, idx: usize, val: f32) {
        if idx >= 4 {
            return;
        }
        let v = val.clamp(0.0, 1.0);
        match &mut self.kind {
            UiKind::Panel { color, .. }
            | UiKind::Label { color, .. }
            | UiKind::Image { color, .. }
            | UiKind::Button { color, .. } => {
                color[idx] = v;
            }
            UiKind::ProgressBar { fill_color, .. } => {
                fill_color[idx] = v;
            }
            UiKind::Keycap { bg_color, .. } => {
                bg_color[idx] = v;
            }
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. }
            | UiKind::TextInput { bg_color, .. } => {
                bg_color[idx] = v;
            }
            UiKind::Slider { fill_color, .. } => {
                fill_color[idx] = v;
            }
            UiKind::Toggle { check_color, .. } => {
                check_color[idx] = v;
            }
        }
    }

    pub fn resolve_rect(&self, viewport_w: f32, viewport_h: f32) -> [f32; 4] {
        self.resolve_rect_scaled(viewport_w, viewport_h, [0.0, 0.0]).0
    }

    pub fn resolve_rect_scaled(
        &self,
        viewport_w: f32,
        viewport_h: f32,
        ref_size: [f32; 2],
    ) -> ([f32; 4], f32) {
        let scale = if ref_size[0] > 0.0 && ref_size[1] > 0.0 {
            (viewport_w / ref_size[0])
                .min(viewport_h / ref_size[1])
                .max(0.1)
        } else {
            1.0
        };
        (
            self.resolve_rect_in_bounds([0.0, 0.0, viewport_w, viewport_h], scale),
            scale,
        )
    }

    pub fn resolve_rect_in_bounds(&self, bounds: [f32; 4], scale: f32) -> [f32; 4] {
        let w = (self.size[0] * scale).max(1.0);
        let h = (self.size[1] * scale).max(1.0);
        let base_x = match self.anchor {
            UiAnchor::TopLeft | UiAnchor::CenterLeft | UiAnchor::BottomLeft => bounds[0],
            UiAnchor::TopCenter | UiAnchor::Center | UiAnchor::BottomCenter => {
                bounds[0] + (bounds[2] - w) * 0.5
            }
            UiAnchor::TopRight | UiAnchor::CenterRight | UiAnchor::BottomRight => {
                bounds[0] + bounds[2] - w
            }
        };
        let base_y = match self.anchor {
            UiAnchor::TopLeft | UiAnchor::TopCenter | UiAnchor::TopRight => bounds[1],
            UiAnchor::CenterLeft | UiAnchor::Center | UiAnchor::CenterRight => {
                bounds[1] + (bounds[3] - h) * 0.5
            }
            UiAnchor::BottomLeft | UiAnchor::BottomCenter | UiAnchor::BottomRight => {
                bounds[1] + bounds[3] - h
            }
        };
        [
            base_x + self.offset[0] * scale,
            base_y + self.offset[1] * scale,
            w,
            h,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WindowCommand {
    SetFullscreen(bool),
    SetWindowSize(u32, u32),
    SetVsync(bool),
    SetCursorVisible(bool),
    SetCursorLocked(bool),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AudioCommand {
    PlaySfx {
        path: String,
        volume: f32,
        #[serde(default = "default_one")]
        pitch: f32,
    },
    PlayMusic {
        path: String,
        volume: f32,
        looping: bool,
    },
    PauseMusic,
    ResumeMusic,
    StopMusic,
    SetMasterVolume(f32),
    SetSfxVolume(f32),
    SetMusicVolume(f32),
    CrossfadeMusic {
        path: String,
        volume: f32,
        looping: bool,
        duration: f32,
    },
    PlayAmbient {
        channel: String,
        path: String,
        volume: f32,
        looping: bool,
    },
    StopAmbient {
        channel: String,
    },
    PlaySfxSpatial {
        path: String,
        volume: f32,
        pitch: f32,
        pos: [f32; 2],
        max_distance: f32,
    },
    SetListenerPos([f32; 2]),
    PlaySfxSpatial3D {
        path: String,
        volume: f32,
        pitch: f32,
        pos: [f32; 3],
        max_distance: f32,
    },
    SetListener3D {
        pos: [f32; 3],
        forward: [f32; 3],
        up: [f32; 3],
    },
    PlayLoop3D {
        channel: String,
        path: String,
        pos: [f32; 3],
        volume: f32,
        max_distance: f32,
    },
    SetLoop3D {
        channel: String,
        pos: [f32; 3],
        volume: f32,
        #[serde(default)]
        occlusion: f32,
    },
    StopLoop3D(String),
    ResetSpatial3D,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum KeyframeValue {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Color([f32; 4]),
    Int(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimTrackTarget {
    Position,
    RotationZ,
    Scale,
    SpriteColor,
    SpriteFrame,
    LightIntensity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimKeyframe {
    pub time: f32,
    pub value: KeyframeValue,
    #[serde(default)]
    pub easing: EasingKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimTrack {
    pub target: AnimTrackTarget,
    pub keyframes: Vec<AnimKeyframe>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimEvent {
    pub time: f32,
    pub name: String,
    #[serde(default)]
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimClip {
    pub duration: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default)]
    pub tracks: Vec<AnimTrack>,
    #[serde(default)]
    pub events: Vec<AnimEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationPlayer {
    #[serde(default)]
    pub clips: BTreeMap<String, AnimClip>,
    #[serde(default)]
    pub current_clip: String,
    #[serde(default = "default_true")]
    pub playing: bool,
    #[serde(default = "default_one")]
    pub speed: f32,
    #[serde(skip)]
    pub time: f32,
    #[serde(skip)]
    pub blend_from_clip: Option<String>,
    #[serde(skip)]
    pub blend_from_time: f32,
    #[serde(skip)]
    pub blend_elapsed: f32,
    #[serde(skip)]
    pub blend_duration: f32,
}

impl Default for AnimationPlayer {
    fn default() -> Self {
        Self {
            clips: BTreeMap::new(),
            current_clip: String::new(),
            playing: true,
            speed: 1.0,
            time: 0.0,
            blend_from_clip: None,
            blend_from_time: 0.0,
            blend_elapsed: 0.0,
            blend_duration: 0.0,
        }
    }
}

impl AnimationPlayer {
    pub fn play(&mut self, clip: &str) {
        if self.clips.contains_key(clip) {
            if self.current_clip != clip {
                self.current_clip = clip.to_string();
                self.time = 0.0;
            }
            self.blend_from_clip = None;
            self.blend_elapsed = 0.0;
            self.blend_duration = 0.0;
            self.playing = true;
        }
    }

    pub fn crossfade(&mut self, clip: &str, duration: f32) {
        if !self.clips.contains_key(clip) {
            return;
        }
        if duration <= 0.001
            || self.current_clip.is_empty()
            || self.current_clip == clip
            || !self.clips.contains_key(&self.current_clip)
        {
            self.play(clip);
            return;
        }
        self.blend_from_clip = Some(self.current_clip.clone());
        self.blend_from_time = self.time;
        self.blend_elapsed = 0.0;
        self.blend_duration = duration;
        self.current_clip = clip.to_string();
        self.time = 0.0;
        self.playing = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.time = 0.0;
        self.blend_from_clip = None;
        self.blend_elapsed = 0.0;
        self.blend_duration = 0.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MeshKind {
    #[default]
    Cube,
    Plane,
    Pyramid,
    Sphere,
    Capsule,
    Cylinder,
    Cone,
    Torus,
    Asset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh3D {
    pub kind: MeshKind,
    pub color: [f32; 4],
    pub unlit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    #[serde(default)]
    pub submesh: u32,
    #[serde(default = "default_true")]
    pub cast_shadows: bool,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
}

impl Default for Mesh3D {
    fn default() -> Self {
        Self {
            kind: MeshKind::Cube,
            color: [0.95, 0.55, 0.25, 1.0],
            unlit: false,
            asset_path: None,
            submesh: 0,
            cast_shadows: true,
            receive_shadows: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Velocity {
    pub linear: [f32; 3],
    pub angular_deg: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ColliderShape2D {
    #[default]
    Box,
    Circle {
        radius: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Collider2D {
    #[serde(default)]
    pub shape: ColliderShape2D,
    pub half_extents: [f32; 2],
    #[serde(default)]
    pub offset: [f32; 2],
    pub is_static: bool,
    #[serde(default)]
    pub is_kinematic: bool,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub is_one_way: bool,
    #[serde(default)]
    pub ccd: bool,
    pub restitution: f32,
    #[serde(default = "default_collision_layer")]
    pub layer: u32,
    #[serde(default = "default_collision_mask")]
    pub mask: u32,
}

impl Default for Collider2D {
    fn default() -> Self {
        Self {
            shape: ColliderShape2D::Box,
            half_extents: [32.0, 32.0],
            offset: [0.0, 0.0],
            is_static: false,
            is_kinematic: false,
            is_trigger: false,
            is_one_way: false,
            ccd: false,
            restitution: 0.0,
            layer: 1,
            mask: u32::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigidBody2D {
    #[serde(default = "default_one")]
    pub gravity_scale: f32,
    #[serde(default)]
    pub drag: f32,
    #[serde(default)]
    pub max_speed: f32,
    #[serde(default = "default_one")]
    pub mass: f32,
    #[serde(default)]
    pub friction: f32,
    #[serde(skip)]
    pub is_grounded: bool,
}

impl Default for RigidBody2D {
    fn default() -> Self {
        Self {
            gravity_scale: 1.0,
            drag: 0.0,
            max_speed: 0.0,
            mass: 1.0,
            friction: 0.0,
            is_grounded: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CameraMode {
    Ortho2D { zoom: f32 },
    Perspective3D { fov_deg: f32, target: [f32; 3] },
    Ortho3D { ortho_height: f32, target: [f32; 3] },
}

impl Default for CameraMode {
    fn default() -> Self {
        Self::Ortho2D { zoom: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CameraAspectMode {
    #[default]
    Expand,
    Fit,
    Cover,
}

fn default_cam_near() -> f32 {
    0.1
}

fn default_cam_far() -> f32 {
    500.0
}

fn default_render_target_size() -> [u32; 2] {
    [256, 256]
}

/// Active scene camera (`clear_color` is sRGB `[0.0..1.0]`; `aspect_mode` and virtual bounds govern viewport & UI rect).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub mode: CameraMode,
    pub active: bool,
    pub clear_color: [f32; 4],
    #[serde(default)]
    pub follow_target: Option<String>,
    #[serde(default = "default_follow_smooth")]
    pub follow_smooth: f32,
    #[serde(default)]
    pub bounds_min: Option<[f32; 2]>,
    #[serde(default)]
    pub bounds_max: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub virtual_width: Option<f32>,
    #[serde(default)]
    pub aspect_mode: CameraAspectMode,
    #[serde(default = "default_cam_near")]
    pub near: f32,
    #[serde(default = "default_cam_far")]
    pub far: f32,
    #[serde(default)]
    pub use_transform_rotation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_target: Option<String>,
    #[serde(default = "default_render_target_size")]
    pub render_target_size: [u32; 2],
}

impl Camera {
    pub fn normalized_render_target(&self) -> Option<String> {
        let raw = self.render_target.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        let stripped = raw.strip_prefix("rt:").unwrap_or(raw).trim();
        if stripped.is_empty() {
            return None;
        }
        Some(format!("rt:{stripped}"))
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            mode: CameraMode::default(),
            active: true,
            clear_color: [0.08, 0.09, 0.12, 1.0],
            follow_target: None,
            follow_smooth: default_follow_smooth(),
            bounds_min: None,
            bounds_max: None,
            virtual_height: None,
            virtual_width: None,
            aspect_mode: CameraAspectMode::default(),
            near: default_cam_near(),
            far: default_cam_far(),
            use_transform_rotation: false,
            render_target: None,
            render_target_size: default_render_target_size(),
        }
    }
}

fn default_cone_softness() -> f32 {
    0.25
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointLight2D {
    pub color: [f32; 3],
    #[serde(default = "default_one")]
    pub intensity: f32,
    #[serde(default = "default_light_radius")]
    pub radius: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub cone_angle_deg: f32,
    #[serde(default)]
    pub direction_deg: f32,
    #[serde(default = "default_cone_softness")]
    pub cone_softness: f32,
}

impl Default for PointLight2D {
    fn default() -> Self {
        Self {
            color: [1.0, 0.9, 0.7],
            intensity: 1.0,
            radius: default_light_radius(),
            enabled: true,
            cone_angle_deg: 0.0,
            direction_deg: 0.0,
            cone_softness: default_cone_softness(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct PostProcessSettings {
    #[serde(default)]
    pub bloom_intensity: f32,
    #[serde(default)]
    pub bloom_threshold: f32,
    #[serde(default)]
    pub vignette: f32,
    #[serde(default)]
    pub chromatic_aberration: f32,
    #[serde(default)]
    pub tint: [f32; 4],
}

impl PostProcessSettings {
    pub fn is_active(&self) -> bool {
        self.bloom_intensity > 0.001
            || self.vignette > 0.001
            || self.chromatic_aberration.abs() > 1e-5
            || self.tint[3] > 0.001
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub path: String,
    #[serde(default)]
    pub params: BTreeMap<String, ScriptValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtraScripts(pub Vec<Script>);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityData {
    pub id: u64,
    pub name: String,
    pub tag: String,
    pub active: bool,
    #[serde(default)]
    pub parent: Option<u64>,
    #[serde(default)]
    pub persistent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefab_source: Option<String>,
    pub transform: Transform,
    pub sprite: Option<Sprite2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape2d: Option<crate::shape2d::Shape2D>,
    #[serde(default)]
    pub animation: Option<SpriteAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim_player: Option<AnimationPlayer>,
    #[serde(default)]
    pub tilemap: Option<TileMap2D>,
    #[serde(default)]
    pub particles: Option<ParticleEmitter2D>,
    #[serde(default)]
    pub ui: Option<UiElement>,
    pub mesh: Option<Mesh3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terrain3d: Option<crate::scene3d::Terrain3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material3d: Option<Material3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light3d: Option<Light3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billboard3d: Option<Billboard3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub particles3d: Option<ParticleEmitter3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animator3d: Option<Animator3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection_probe3d: Option<ReflectionProbe3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decal3d: Option<Decal3D>,
    pub velocity: Option<Velocity>,
    pub collider2d: Option<Collider2D>,
    #[serde(default)]
    pub rigidbody2d: Option<RigidBody2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider3d: Option<flopr_physics3d::Collider3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rigidbody3d: Option<flopr_physics3d::RigidBody3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character3d: Option<flopr_physics3d::CharacterController3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint3d: Option<flopr_physics3d::Joint3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platformer2d: Option<crate::controllers::PlatformerController2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topdown2d: Option<crate::controllers::TopDownController2D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub third_person3d: Option<crate::controllers::ThirdPersonController3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactable: Option<crate::narrative::Interactable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue: Option<crate::narrative::Dialogue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest_tracker: Option<crate::narrative::QuestTracker>,
    pub camera: Option<Camera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light2d: Option<PointLight2D>,
    pub script: Option<Script>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_scripts: Vec<Script>,
}

impl EntityData {
    pub fn new_empty(id: u64, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            tag: String::from("default"),
            active: true,
            parent: None,
            persistent: false,
            prefab_source: None,
            transform: Transform::default(),
            sprite: None,
            shape2d: None,
            animation: None,
            anim_player: None,
            tilemap: None,
            particles: None,
            ui: None,
            mesh: None,
            terrain3d: None,
            material3d: None,
            light3d: None,
            billboard3d: None,
            particles3d: None,
            animator3d: None,
            reflection_probe3d: None,
            decal3d: None,
            velocity: None,
            collider2d: None,
            rigidbody2d: None,
            collider3d: None,
            rigidbody3d: None,
            character3d: None,
            joint3d: None,
            platformer2d: None,
            topdown2d: None,
            third_person3d: None,
            interactable: None,
            dialogue: None,
            quest_tracker: None,
            camera: None,
            light2d: None,
            script: None,
            extra_scripts: Vec::new(),
        }
    }

    pub fn all_scripts(&self) -> Vec<&Script> {
        let mut out = Vec::with_capacity(self.extra_scripts.len() + 1);
        if let Some(ref sc) = self.script {
            out.push(sc);
        }
        for sc in &self.extra_scripts {
            out.push(sc);
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefabData {
    pub root: EntityData,
    #[serde(default)]
    pub children: Vec<EntityData>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneData {
    pub name: String,
    pub view_mode: ViewMode,
    pub ambient_color: [f32; 3],
    pub light_dir: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light2d_ambient: Option<[f32; 4]>,
    #[serde(default)]
    pub post_process: PostProcessSettings,
    #[serde(default)]
    pub env3d: Environment3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue_ui: Option<crate::DialogueUiBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interact_prompt_ui: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nav_grid_3d: Option<crate::NavGrid3D>,
    pub entities: Vec<EntityData>,
}

impl Default for SceneData {
    fn default() -> Self {
        Self {
            name: String::from("Main"),
            view_mode: ViewMode::Mode2D,
            ambient_color: [0.22, 0.24, 0.30],
            light_dir: [-0.4, -0.8, -0.5],
            light2d_ambient: None,
            post_process: PostProcessSettings::default(),
            env3d: Environment3D::default(),
            dialogue_ui: None,
            interact_prompt_ui: None,
            nav_grid_3d: None,
            entities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneTransitionPhase {
    FadeOut,
    FadeIn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneTransitionState {
    pub target_scene: String,
    pub phase: SceneTransitionPhase,
    pub elapsed: f32,
    pub half_duration: f32,
    pub color: [f32; 4],
}

impl SceneTransitionState {
    pub fn alpha(&self) -> f32 {
        let half = self.half_duration.max(0.001);
        let t = (self.elapsed / half).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        match self.phase {
            SceneTransitionPhase::FadeOut => smooth,
            SceneTransitionPhase::FadeIn => 1.0 - smooth,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub tick: u64,
    pub level: LogLevel,
    pub source: String,
    pub message: String,
}

#[cfg(test)]
mod entity_data_legacy_tests {
    use super::EntityData;

    #[test]
    fn legacy_entity_data_ron_defaults_probe_and_decal_none() {
        let legacy = r#"(
            id: 7,
            name: "OldCrate",
            tag: "default",
            active: true,
            transform: (position: (0.0, 1.0, 0.0), rotation_deg: (0.0, 0.0, 0.0), scale: (1.0, 1.0, 1.0)),
            sprite: None,
            mesh: None,
            velocity: None,
            collider2d: None,
            camera: None,
            script: None,
        )"#;
        let data: EntityData = ron::from_str(legacy).unwrap();
        assert_eq!(data.id, 7);
        assert!(data.reflection_probe3d.is_none());
        assert!(data.decal3d.is_none());
        assert!(data.joint3d.is_none());
    }
}
