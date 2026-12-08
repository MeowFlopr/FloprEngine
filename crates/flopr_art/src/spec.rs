use crate::ArtError;
use crate::material::{
    DropShadowSpec, FillStyle, InnerAoSpec, OutlineSpec, ShadingMode, SurfaceTexture,
};
use crate::sdf::{SdfShape, Transform2D};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EasingKind {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    SmoothStep,
    Bounce,
    Step,
}

impl EasingKind {
    pub fn apply(self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EaseIn => x * x,
            Self::EaseOut => 1.0 - (1.0 - x) * (1.0 - x),
            Self::EaseInOut => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(2) * 0.5
                }
            }
            Self::SmoothStep => x * x * (3.0 - 2.0 * x),
            Self::Bounce => {
                let n1 = 7.5625;
                let d1 = 2.75;
                if x < 1.0 / d1 {
                    n1 * x * x
                } else if x < 2.0 / d1 {
                    let u = x - 1.5 / d1;
                    n1 * u * u + 0.75
                } else if x < 2.5 / d1 {
                    let u = x - 2.25 / d1;
                    n1 * u * u + 0.9375
                } else {
                    let u = x - 2.625 / d1;
                    n1 * u * u + 0.984375
                }
            }
            Self::Step => {
                if x >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtLayer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub clip_to_previous: bool,
    pub shape: SdfShape,
    #[serde(default)]
    pub fill: FillStyle,
    #[serde(default)]
    pub shading: ShadingMode,
    #[serde(default)]
    pub texture: SurfaceTexture,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<OutlineSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<DropShadowSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner_ao: Option<InnerAoSpec>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtFrameSpec {
    #[serde(default)]
    pub layer_transforms: HashMap<String, Transform2D>,
    #[serde(default)]
    pub layer_opacities: HashMap<String, f32>,
    #[serde(default)]
    pub hide_layers: Vec<String>,
    #[serde(default)]
    pub show_layers: Vec<String>,
    #[serde(default)]
    pub extra_layers: Vec<ArtLayer>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtKeyframe {
    pub t: f32,
    #[serde(default)]
    pub easing: EasingKind,
    #[serde(default)]
    pub layer_transforms: HashMap<String, Transform2D>,
    #[serde(default)]
    pub layer_opacities: HashMap<String, f32>,
    #[serde(default)]
    pub hide_layers: Vec<String>,
    #[serde(default)]
    pub show_layers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtAnimationSpec {
    #[serde(default = "default_anim_frames")]
    pub frame_count: u32,
    #[serde(default = "default_true")]
    pub loop_cycle: bool,
    #[serde(default)]
    pub keyframes: Vec<ArtKeyframe>,
}

impl Default for ArtAnimationSpec {
    fn default() -> Self {
        Self {
            frame_count: default_anim_frames(),
            loop_cycle: true,
            keyframes: Vec::new(),
        }
    }
}

impl ArtAnimationSpec {
    pub fn expand_frames(&self) -> Vec<ArtFrameSpec> {
        let count = self.frame_count.clamp(1, 64) as usize;
        if self.keyframes.is_empty() {
            return vec![ArtFrameSpec::default(); count];
        }
        let mut kfs = self.keyframes.clone();
        for kf in &mut kfs {
            kf.t = kf.t.clamp(0.0, 1.0);
        }
        kfs.sort_by(|a, b| a.t.total_cmp(&b.t));

        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let u = if count == 1 {
                0.0
            } else if self.loop_cycle {
                i as f32 / count as f32
            } else {
                i as f32 / (count - 1) as f32
            };

            let (kf_a, kf_b, local_t) = if kfs.len() == 1 {
                (&kfs[0], &kfs[0], 0.0)
            } else {
                let first = &kfs[0];
                let last = &kfs[kfs.len() - 1];
                if u < first.t {
                    if self.loop_cycle {
                        let span = (first.t - (last.t - 1.0)).max(1e-5);
                        (last, first, ((u - (last.t - 1.0)) / span).clamp(0.0, 1.0))
                    } else {
                        (first, first, 0.0)
                    }
                } else if u >= last.t {
                    if self.loop_cycle && last.t < 1.0 - 1e-5 {
                        let span = ((1.0 + first.t) - last.t).max(1e-5);
                        (last, first, ((u - last.t) / span).clamp(0.0, 1.0))
                    } else {
                        (last, last, 0.0)
                    }
                } else {
                    let mut seg = (first, &kfs[1], 0.0);
                    for pair in kfs.windows(2) {
                        if u >= pair[0].t && u <= pair[1].t {
                            let span = (pair[1].t - pair[0].t).max(1e-5);
                            seg = (&pair[0], &pair[1], ((u - pair[0].t) / span).clamp(0.0, 1.0));
                            break;
                        }
                    }
                    seg
                }
            };

            let alpha = kf_a.easing.apply(local_t);

            let mut transform_names = BTreeSet::new();
            for k in kf_a.layer_transforms.keys() {
                transform_names.insert(k.clone());
            }
            for k in kf_b.layer_transforms.keys() {
                transform_names.insert(k.clone());
            }

            let mut layer_transforms = HashMap::new();
            let ident = Transform2D::default();
            for name in transform_names {
                let ta = kf_a.layer_transforms.get(&name).unwrap_or(&ident);
                let tb = kf_b.layer_transforms.get(&name).unwrap_or(&ident);
                layer_transforms.insert(
                    name,
                    Transform2D {
                        translate: [
                            ta.translate[0] + (tb.translate[0] - ta.translate[0]) * alpha,
                            ta.translate[1] + (tb.translate[1] - ta.translate[1]) * alpha,
                        ],
                        rotate_deg: ta.rotate_deg + (tb.rotate_deg - ta.rotate_deg) * alpha,
                        scale: [
                            ta.scale[0] + (tb.scale[0] - ta.scale[0]) * alpha,
                            ta.scale[1] + (tb.scale[1] - ta.scale[1]) * alpha,
                        ],
                        pivot: ta.pivot.or(tb.pivot),
                    },
                );
            }

            let mut opacity_names = BTreeSet::new();
            for k in kf_a.layer_opacities.keys() {
                opacity_names.insert(k.clone());
            }
            for k in kf_b.layer_opacities.keys() {
                opacity_names.insert(k.clone());
            }
            let mut layer_opacities = HashMap::new();
            for name in opacity_names {
                let oa = kf_a.layer_opacities.get(&name).copied().unwrap_or(1.0);
                let ob = kf_b.layer_opacities.get(&name).copied().unwrap_or(1.0);
                layer_opacities.insert(name, (oa + (ob - oa) * alpha).clamp(0.0, 1.0));
            }

            out.push(ArtFrameSpec {
                layer_transforms,
                layer_opacities,
                hide_layers: kf_a.hide_layers.clone(),
                show_layers: kf_a.show_layers.clone(),
                extra_layers: Vec::new(),
            });
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScatterSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default = "default_scatter_seed")]
    pub seed: u64,
    #[serde(default = "default_scatter_count")]
    pub count: u32,
    pub region: [f32; 4],
    #[serde(default)]
    pub min_distance: f32,
    #[serde(default = "default_scale_range")]
    pub scale_range: [f32; 2],
    #[serde(default = "default_rotation_range")]
    pub rotation_range_deg: [f32; 2],
    #[serde(default)]
    pub clip_to_previous: bool,
    pub layers: Vec<ArtLayer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtVariant {
    pub suffix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub color_overrides: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide_layers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show_layers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtSpec {
    #[serde(default = "default_dim")]
    pub width: u32,
    #[serde(default = "default_dim")]
    pub height: u32,
    #[serde(default = "default_ssaa")]
    pub ssaa: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default = "default_light_dir")]
    pub light_dir: [f32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(default)]
    pub layers: Vec<ArtLayer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scatters: Vec<ScatterSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<ArtVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<ArtFrameSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<ArtAnimationSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    #[serde(default)]
    pub post_grain: f32,
}

impl Default for ArtSpec {
    fn default() -> Self {
        Self {
            width: default_dim(),
            height: default_dim(),
            ssaa: default_ssaa(),
            background: None,
            light_dir: default_light_dir(),
            palette: None,
            layers: Vec::new(),
            scatters: Vec::new(),
            variants: Vec::new(),
            frames: Vec::new(),
            animation: None,
            columns: None,
            post_grain: 0.0,
        }
    }
}

impl ArtSpec {
    pub fn to_ron_pretty(&self) -> Result<String, ArtError> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| ArtError::Serialization(e.to_string()))
    }

    pub fn from_ron(input: &str) -> Result<Self, ArtError> {
        ron::from_str(input).map_err(|e| ArtError::Serialization(e.to_string()))
    }
}

fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}
fn default_dim() -> u32 {
    256
}
fn default_ssaa() -> u32 {
    2
}
fn default_anim_frames() -> u32 {
    8
}
fn default_light_dir() -> [f32; 2] {
    [-0.6, -0.6]
}
fn default_scatter_seed() -> u64 {
    1
}
fn default_scatter_count() -> u32 {
    12
}
fn default_scale_range() -> [f32; 2] {
    [0.8, 1.2]
}
fn default_rotation_range() -> [f32; 2] {
    [0.0, 360.0]
}
