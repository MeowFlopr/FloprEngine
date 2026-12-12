use crate::curve::{Keyframe, TrackModifier, TrackValue};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraCutClip {
    pub camera: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkeletalClipSpan {
    pub clip_name: String,
    pub start: f32,
    pub end: f32,
    #[serde(default = "default_one")]
    pub speed: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioClipSpan {
    pub path: String,
    pub start: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f32>,
    #[serde(default)]
    pub trim_start: f32,
    #[serde(default = "default_one")]
    pub volume: f32,
    #[serde(default)]
    pub fade_in: f32,
    #[serde(default)]
    pub fade_out: f32,
    #[serde(default)]
    pub looping: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntityProperty {
    Position,
    PositionX,
    PositionY,
    PositionZ,
    RotationDeg,
    RotationX,
    RotationY,
    RotationZ,
    Scale,
    ScaleUniform,
    CameraFov,
    CameraZoom,
    CameraTarget,
    LightIntensity,
    LightColor,
    LightVolumetric,
    LightEnabled,
    MaterialBaseColor,
    MaterialRoughness,
    MaterialMetallic,
    MaterialEmissiveStrength,
    MaterialUvOffset,
    SpriteColor,
    SpriteAlpha,
    SpriteFrame,
    UiOffset,
    UiScale,
    UiAlpha,
    UiVisible,
    UiText,
    UiVisibleChars,
    ShapeFillColor,
    ShapeStrokeColor,
    ShapeStrokeWidth,
    ShapeTrimStart,
    ShapeTrimEnd,
    ShapeTrimOffset,
    ShapeCornerRadius,
    ShapeVisible,
}

impl EntityProperty {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "position" | "pos" => Some(Self::Position),
            "position_x" | "pos_x" | "x" => Some(Self::PositionX),
            "position_y" | "pos_y" | "y" => Some(Self::PositionY),
            "position_z" | "pos_z" | "z" => Some(Self::PositionZ),
            "rotation" | "rotation_deg" | "rot" => Some(Self::RotationDeg),
            "rotation_x" | "rot_x" => Some(Self::RotationX),
            "rotation_y" | "rot_y" => Some(Self::RotationY),
            "rotation_z" | "rot_z" => Some(Self::RotationZ),
            "scale" => Some(Self::Scale),
            "scale_uniform" | "uniform_scale" => Some(Self::ScaleUniform),
            "camera_fov" | "fov" | "fov_deg" => Some(Self::CameraFov),
            "camera_zoom" | "zoom" => Some(Self::CameraZoom),
            "camera_target" | "target" => Some(Self::CameraTarget),
            "light_intensity" | "intensity" => Some(Self::LightIntensity),
            "light_color" => Some(Self::LightColor),
            "light_volumetric" | "volumetric" => Some(Self::LightVolumetric),
            "light_enabled" => Some(Self::LightEnabled),
            "material_base_color" | "base_color" => Some(Self::MaterialBaseColor),
            "material_roughness" | "roughness" => Some(Self::MaterialRoughness),
            "material_metallic" | "metallic" => Some(Self::MaterialMetallic),
            "material_emissive_strength" | "emissive_strength" => Some(Self::MaterialEmissiveStrength),
            "material_uv_offset" | "uv_offset" => Some(Self::MaterialUvOffset),
            "sprite_color" => Some(Self::SpriteColor),
            "sprite_alpha" => Some(Self::SpriteAlpha),
            "sprite_frame" | "frame" => Some(Self::SpriteFrame),
            "ui_offset" => Some(Self::UiOffset),
            "ui_scale" => Some(Self::UiScale),
            "ui_alpha" => Some(Self::UiAlpha),
            "ui_visible" => Some(Self::UiVisible),
            "ui_text" | "text" => Some(Self::UiText),
            "ui_visible_chars" | "visible_chars" => Some(Self::UiVisibleChars),
            "shape_fill_color" | "fill_color" => Some(Self::ShapeFillColor),
            "shape_stroke_color" | "stroke_color" => Some(Self::ShapeStrokeColor),
            "shape_stroke_width" | "stroke_width" => Some(Self::ShapeStrokeWidth),
            "shape_trim_start" | "trim_start" => Some(Self::ShapeTrimStart),
            "shape_trim_end" | "trim_end" => Some(Self::ShapeTrimEnd),
            "shape_trim_offset" | "trim_offset" => Some(Self::ShapeTrimOffset),
            "shape_corner_radius" | "corner_radius" => Some(Self::ShapeCornerRadius),
            "shape_visible" => Some(Self::ShapeVisible),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SceneProperty {
    EnvSunDirection,
    EnvSunIntensity,
    EnvSunColor,
    EnvExposure,
    EnvAmbientIntensity,
    EnvIblIntensity,
    EnvHdriRotationDeg,
    EnvFogDensity,
    EnvFogHeightFalloff,
    EnvVolumetricIntensity,
    EnvDofEnabled,
    EnvDofFocusDistance,
    EnvDofFocusRange,
    EnvDofBokehRadius,
    EnvGradeTemperature,
    EnvGradeTint,
    EnvGradeSaturation,
    EnvGradeContrast,
    EnvFilmGrain,
    PostBloomIntensity,
    PostVignette,
    PostChromaticAberration,
    OverlayFadeAlpha,
    OverlayFadeColor,
    OverlayLetterboxHeight,
    OverlayWipeProgress,
}

impl SceneProperty {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "sun_direction" | "env_sun_direction" => Some(Self::EnvSunDirection),
            "sun_intensity" | "env_sun_intensity" => Some(Self::EnvSunIntensity),
            "sun_color" | "env_sun_color" => Some(Self::EnvSunColor),
            "exposure" | "env_exposure" => Some(Self::EnvExposure),
            "ambient_intensity" | "env_ambient_intensity" => Some(Self::EnvAmbientIntensity),
            "ibl_intensity" | "env_ibl_intensity" => Some(Self::EnvIblIntensity),
            "hdri_rotation_deg" | "env_hdri_rotation_deg" => Some(Self::EnvHdriRotationDeg),
            "fog_density" | "env_fog_density" => Some(Self::EnvFogDensity),
            "fog_height_falloff" | "env_fog_height_falloff" => Some(Self::EnvFogHeightFalloff),
            "volumetric_intensity" | "env_volumetric_intensity" => {
                Some(Self::EnvVolumetricIntensity)
            }
            "dof_enabled" | "env_dof_enabled" => Some(Self::EnvDofEnabled),
            "dof_focus_distance" | "env_dof_focus_distance" => Some(Self::EnvDofFocusDistance),
            "dof_focus_range" | "env_dof_focus_range" => Some(Self::EnvDofFocusRange),
            "dof_bokeh_radius" | "env_dof_bokeh_radius" => Some(Self::EnvDofBokehRadius),
            "grade_temperature" | "env_grade_temperature" => Some(Self::EnvGradeTemperature),
            "grade_tint" | "env_grade_tint" => Some(Self::EnvGradeTint),
            "grade_saturation" | "env_grade_saturation" => Some(Self::EnvGradeSaturation),
            "grade_contrast" | "env_grade_contrast" => Some(Self::EnvGradeContrast),
            "film_grain" | "env_film_grain" => Some(Self::EnvFilmGrain),
            "bloom_intensity" | "post_bloom_intensity" => Some(Self::PostBloomIntensity),
            "vignette" | "post_vignette" => Some(Self::PostVignette),
            "chromatic_aberration" | "post_chromatic_aberration" => {
                Some(Self::PostChromaticAberration)
            }
            "fade_alpha" | "overlay_fade_alpha" => Some(Self::OverlayFadeAlpha),
            "fade_color" | "overlay_fade_color" => Some(Self::OverlayFadeColor),
            "letterbox_height" | "overlay_letterbox_height" => Some(Self::OverlayLetterboxHeight),
            "wipe_progress" | "overlay_wipe_progress" => Some(Self::OverlayWipeProgress),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PropertyTarget {
    Entity {
        entity: String,
        property: EntityProperty,
    },
    Scene {
        property: SceneProperty,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrackKind {
    Property {
        target: PropertyTarget,
        keyframes: Vec<Keyframe<TrackValue>>,
        #[serde(default)]
        modifiers: Vec<TrackModifier>,
    },
    CameraCut {
        clips: Vec<CameraCutClip>,
    },
    SplineCamera {
        camera: String,
        pos_keys: Vec<Keyframe<[f32; 3]>>,
        target_keys: Vec<Keyframe<[f32; 3]>>,
        #[serde(default)]
        fov_keys: Vec<Keyframe<f32>>,
        #[serde(default)]
        roll_keys: Vec<Keyframe<f32>>,
    },
    SkeletalClip {
        entity: String,
        clips: Vec<SkeletalClipSpan>,
    },
    Audio {
        clips: Vec<AudioClipSpan>,
    },
    SubSequence {
        path: String,
        start: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration: Option<f32>,
        #[serde(default = "default_one")]
        time_scale: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub muted: bool,
    pub kind: TrackKind,
}
