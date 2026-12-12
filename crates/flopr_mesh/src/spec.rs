use crate::sdf3d::Sdf3DNode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::attach::{AttachAnchor, PartAttachSpec};
pub use crate::builders::LoftProfile;
pub use crate::decal::{DecalProjection3D, MaterialDecalSpec};
pub use crate::garment::{BootSide, GarmentKind};
pub use crate::hard_surface::OpticPartMode;
pub use crate::humanoid::{
    FootStyle, HandStyle, HumanoidArchetype, HumanoidBuild, HumanoidPartMode,
};
pub use crate::rig_skin::{BoneSpec, SkinBindSpec};
pub use crate::spec_serde::resolve_color_srgb;
use crate::spec_serde::{
    deserialize_color_flexible, deserialize_keyframes_flexible, deserialize_opt_color_flexible,
    deserialize_rgb_flexible,
};
pub use crate::stylized::{AnimalEarPart, HairProfile, HairStyle, PleatStyle};
pub use crate::stylized_face::{EyePartMode, EyeShape, MouthStyle, MuzzlePartMode};
pub use crate::subd::MeshModifierSpec;

fn default_resolution() -> u32 {
    32
}

fn default_smooth_iters() -> u32 {
    1
}

fn default_zero() -> u32 {
    0
}

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_roughness() -> f32 {
    0.5
}

fn default_alpha_cutoff() -> f32 {
    0.5
}

fn default_clearcoat_roughness() -> f32 {
    0.12
}

fn default_rim_color() -> [f32; 3] {
    [1.0, 0.98, 0.94]
}

fn default_outline_color() -> [f32; 3] {
    [0.12, 0.10, 0.12]
}

fn default_pattern_scale() -> f32 {
    4.0
}

fn default_pattern_amount() -> f32 {
    0.25
}

fn default_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_vec2_one() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_up_axis() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn default_full_arc() -> f32 {
    360.0
}

fn default_smooth_angle() -> f32 {
    45.0
}

fn default_color() -> String {
    String::from("#d9dde6")
}

fn default_material_name() -> String {
    String::from("default")
}

fn default_segments() -> u32 {
    24
}

fn default_model_name() -> String {
    String::from("Model3D")
}

fn default_detail_weight() -> u32 {
    1
}

fn default_subdiv() -> u32 {
    2
}

fn parse_mirror_axes_str(s: &str) -> [bool; 3] {
    let lower = s.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "false" || lower == "none" {
        return [false, false, false];
    }
    if lower == "true" {
        return [true, false, false];
    }
    [
        lower.contains('x'),
        lower.contains('y'),
        lower.contains('z'),
    ]
}

fn deserialize_mirror_copy_opt<'de, D>(
    deserializer: D,
) -> Result<Option<MirrorCopySpec>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct MirrorOptVisitor;

    impl<'de> serde::de::Visitor<'de> for MirrorOptVisitor {
        type Value = Option<MirrorCopySpec>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bool, axis string, [bool; 3], { axes, name }, or null")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            deserializer.deserialize_any(MirrorOptVisitor)
        }

        fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
            if v {
                Ok(Some(MirrorCopySpec {
                    axes: [true, false, false],
                    name: None,
                }))
            } else {
                Ok(None)
            }
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
            let axes = parse_mirror_axes_str(v);
            if axes.iter().any(|&b| b) {
                Ok(Some(MirrorCopySpec { axes, name: None }))
            } else {
                Ok(None)
            }
        }

        fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            let mut axes = [false; 3];
            for item in &mut axes {
                if let Some(b) = seq.next_element::<bool>()? {
                    *item = b;
                } else {
                    break;
                }
            }
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            if axes.iter().any(|&b| b) {
                Ok(Some(MirrorCopySpec { axes, name: None }))
            } else {
                Ok(None)
            }
        }

        fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
        where
            M: serde::de::MapAccess<'de>,
        {
            let mut axes = [true, false, false];
            let mut has_axes = false;
            let mut name: Option<String> = None;
            while let Some(key) = map.next_key::<String>()? {
                match key.as_str() {
                    "axes" => {
                        axes = map.next_value::<[bool; 3]>()?;
                        has_axes = true;
                    }
                    "name" => name = map.next_value()?,
                    _ => {
                        let _: serde::de::IgnoredAny = map.next_value()?;
                    }
                }
            }
            if has_axes && !axes.iter().any(|&b| b) {
                return Ok(None);
            }
            Ok(Some(MirrorCopySpec { axes, name }))
        }
    }

    deserializer.deserialize_any(MirrorOptVisitor)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AoMode {
    #[default]
    #[serde(alias = "auto")]
    Auto,
    #[serde(alias = "fast", alias = "character")]
    Fast,
    #[serde(alias = "quality", alias = "high")]
    Quality,
    #[serde(alias = "off", alias = "none")]
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SurfacePattern3D {
    #[default]
    #[serde(alias = "solid")]
    Solid,
    #[serde(alias = "noise")]
    Noise,
    #[serde(alias = "wood")]
    Wood,
    #[serde(alias = "stone")]
    Stone,
    #[serde(alias = "brushed_metal", alias = "brushedmetal")]
    BrushedMetal,
    #[serde(alias = "brick")]
    Brick,
    #[serde(alias = "gradient")]
    Gradient,
    #[serde(alias = "fabric", alias = "cloth", alias = "weave")]
    Fabric,
    #[serde(alias = "leather")]
    Leather,
    #[serde(alias = "fur")]
    Fur,
    #[serde(alias = "panel_lines", alias = "panellines", alias = "panels")]
    PanelLines,
    #[serde(alias = "carbon_fiber", alias = "carbonfiber", alias = "carbon")]
    CarbonFiber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UvProjection3D {
    #[default]
    #[serde(alias = "triplanar")]
    Triplanar,
    #[serde(alias = "front_planar", alias = "frontplanar", alias = "front")]
    FrontPlanar,
    #[serde(alias = "top_planar", alias = "topplanar", alias = "top")]
    TopPlanar,
    #[serde(alias = "cylindrical")]
    Cylindrical,
    #[serde(alias = "spherical")]
    Spherical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MaterialAlphaMode3D {
    #[default]
    #[serde(alias = "opaque")]
    Opaque,
    #[serde(alias = "mask")]
    Mask,
    #[serde(alias = "blend")]
    Blend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshMaterialSpec {
    #[serde(default = "default_color", deserialize_with = "deserialize_color_flexible")]
    pub color: String,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<String>,
    #[serde(default = "default_one")]
    pub emissive_strength: f32,
    #[serde(default)]
    pub pattern: SurfacePattern3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_color: Option<String>,
    #[serde(default = "default_pattern_scale")]
    pub pattern_scale: f32,
    #[serde(default = "default_pattern_amount")]
    pub pattern_amount: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decals: Vec<MaterialDecalSpec>,
    #[serde(default)]
    pub unlit: bool,
    #[serde(default)]
    pub toon_steps: u8,
    #[serde(default)]
    pub diffuse_wrap: f32,
    #[serde(default)]
    pub rim_strength: f32,
    #[serde(default = "default_rim_color", deserialize_with = "deserialize_rgb_flexible")]
    pub rim_color: [f32; 3],
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_color_flexible"
    )]
    pub shadow_color: Option<String>,
    #[serde(default)]
    pub outline_width: f32,
    #[serde(default = "default_outline_color", deserialize_with = "deserialize_rgb_flexible")]
    pub outline_color: [f32; 3],
    #[serde(default)]
    pub alpha_mode: MaterialAlphaMode3D,
    #[serde(default = "default_alpha_cutoff")]
    pub alpha_cutoff: f32,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default = "default_clearcoat_roughness")]
    pub clearcoat_roughness: f32,
    #[serde(default)]
    pub subsurface: f32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_opt_color_flexible"
    )]
    pub subsurface_color: Option<String>,
    #[serde(default)]
    pub sheen: f32,
    #[serde(default)]
    pub edge_wear: f32,
    #[serde(default)]
    pub cavity_strength: f32,
    #[serde(default)]
    pub pixel_art: bool,
}

impl Default for MeshMaterialSpec {
    fn default() -> Self {
        Self {
            color: default_color(),
            metallic: 0.0,
            roughness: 0.5,
            emissive: None,
            emissive_strength: 1.0,
            pattern: SurfacePattern3D::Solid,
            pattern_color: None,
            pattern_scale: 4.0,
            pattern_amount: 0.25,
            texture_path: None,
            decals: Vec::new(),
            unlit: false,
            toon_steps: 0,
            diffuse_wrap: 0.0,
            rim_strength: 0.0,
            rim_color: default_rim_color(),
            shadow_color: None,
            outline_width: 0.0,
            outline_color: default_outline_color(),
            alpha_mode: MaterialAlphaMode3D::Opaque,
            alpha_cutoff: default_alpha_cutoff(),
            double_sided: false,
            clearcoat: 0.0,
            clearcoat_roughness: default_clearcoat_roughness(),
            subsurface: 0.0,
            subsurface_color: None,
            sheen: 0.0,
            edge_wear: 0.0,
            cavity_strength: 0.0,
            pixel_art: false,
        }
    }
}

pub use crate::branch_loft::BranchNodeSpec;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PartGeometrySpec {
    Sdf(Sdf3DNode),
    BranchLoft {
        nodes: Vec<BranchNodeSpec>,
        #[serde(default = "default_branch_sides")]
        profile_sides: u32,
        #[serde(default = "default_subdiv")]
        subdivisions: u32,
    },
    SectionLoft {
        sections: Vec<crate::section_loft::BodySection>,
        #[serde(default = "default_segments")]
        sides: u32,
        #[serde(default = "default_subdiv")]
        subdivisions: u32,
    },
    Lathe {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_segments")]
        segments: u32,
        #[serde(default = "default_true")]
        cap_bottom: bool,
        #[serde(default = "default_true")]
        cap_top: bool,
        #[serde(default = "default_full_arc")]
        arc_deg: f32,
        #[serde(default = "default_vec2_one")]
        scale_xz: [f32; 2],
        #[serde(default)]
        thickness: f32,
        #[serde(default)]
        subdivisions: u32,
    },
    Extrude {
        polygon: Vec<[f32; 2]>,
        depth: f32,
        #[serde(default)]
        bevel: f32,
        #[serde(default)]
        bevel_steps: u32,
    },
    Loft {
        spine: Vec<[f32; 3]>,
        radii: Vec<f32>,
        #[serde(default = "default_segments")]
        profile_sides: u32,
        #[serde(default = "default_true")]
        cap_ends: bool,
        #[serde(default)]
        smooth_spine: bool,
        #[serde(default)]
        profile: LoftProfile,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        scale_xy: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        twist_deg: Vec<f32>,
        #[serde(default)]
        subdivisions: u32,
    },
    SubdivBox {
        size: [f32; 3],
        #[serde(default = "default_subdiv")]
        subdivisions: u32,
    },
    SubdMesh {
        vertices: Vec<[f32; 3]>,
        faces: Vec<Vec<u32>>,
        #[serde(default = "default_subdiv")]
        subdivisions: u32,
        #[serde(default)]
        mirror_x: bool,
        #[serde(default)]
        solidify: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        creases: Vec<[u32; 2]>,
        #[serde(default = "default_smooth_angle")]
        smooth_angle_deg: f32,
    },
    StylizedHead {
        #[serde(default = "default_head_width")]
        width: f32,
        #[serde(default = "default_head_height")]
        height: f32,
        #[serde(default = "default_head_depth")]
        depth: f32,
        #[serde(default = "default_chin_taper")]
        chin_taper: f32,
        #[serde(default = "default_cheek_fullness")]
        cheek_fullness: f32,
        #[serde(default = "default_cheek_y")]
        cheek_y: f32,
        #[serde(default = "default_front_flatness")]
        front_flatness: f32,
        #[serde(default = "default_head_sides")]
        sides: u32,
        #[serde(default = "default_head_rings")]
        rings: u32,
        #[serde(default)]
        subdivisions: u32,
    },
    PleatedSkirt {
        #[serde(default = "default_skirt_height")]
        height: f32,
        #[serde(default = "default_waist_rx")]
        waist_rx: f32,
        #[serde(default = "default_waist_rz")]
        waist_rz: f32,
        #[serde(default = "default_hem_rx")]
        hem_rx: f32,
        #[serde(default = "default_hem_rz")]
        hem_rz: f32,
        #[serde(default = "default_pleats")]
        pleats: u32,
        #[serde(default = "default_pleat_depth")]
        pleat_depth: f32,
        #[serde(default = "default_pleat_skew")]
        pleat_skew: f32,
        #[serde(default = "default_skirt_thickness")]
        thickness: f32,
        #[serde(default = "default_skirt_rings")]
        rings: u32,
        #[serde(default = "default_one")]
        flare_curve: f32,
        #[serde(default = "default_skirt_crease")]
        crease_angle_deg: f32,
        #[serde(default)]
        subdivisions: u32,
        #[serde(default)]
        pleat_style: PleatStyle,
        #[serde(default)]
        waistband_height: f32,
    },
    HairLock {
        spine: Vec<[f32; 3]>,
        widths: Vec<f32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        thicknesses: Vec<f32>,
        #[serde(default = "default_hair_camber")]
        camber: f32,
        #[serde(default = "default_hair_ridge")]
        ridge: f32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        twist_deg: Vec<f32>,
        #[serde(default = "default_true")]
        smooth: bool,
        #[serde(default = "default_true")]
        tip_sharp: bool,
        #[serde(default = "default_hair_crease")]
        crease_angle_deg: f32,
        #[serde(default)]
        profile: HairProfile,
        #[serde(default = "default_hair_subdiv")]
        subdivisions: u32,
    },
    HairLayer {
        #[serde(default = "default_skull_radii")]
        skull_radii: [f32; 3],
        #[serde(default = "default_azimuth_start")]
        azimuth_start_deg: f32,
        #[serde(default = "default_azimuth_end")]
        azimuth_end_deg: f32,
        #[serde(default = "default_hair_strands")]
        strands: u32,
        #[serde(default = "default_root_y_frac")]
        root_y_frac: f32,
        #[serde(default = "default_hair_length")]
        length: f32,
        #[serde(default = "default_hair_jitter")]
        length_jitter: f32,
        #[serde(default = "default_strand_width")]
        strand_width: f32,
        #[serde(default = "default_strand_thickness")]
        thickness: f32,
        #[serde(default = "default_hair_flare")]
        flare: f32,
        #[serde(default)]
        curl: f32,
        #[serde(default)]
        tilt_deg: f32,
        #[serde(default = "default_hair_camber")]
        camber: f32,
        #[serde(default = "default_hair_ridge")]
        ridge: f32,
        #[serde(default)]
        seed: u32,
        #[serde(default = "default_true")]
        cap_crown: bool,
        #[serde(default = "default_hair_crease")]
        crease_angle_deg: f32,
        #[serde(default)]
        profile: HairProfile,
        #[serde(default = "default_hair_subdiv")]
        subdivisions: u32,
        #[serde(default)]
        style: HairStyle,
        #[serde(default)]
        bangs_gap_deg: f32,
        #[serde(default = "default_flare_curve")]
        flare_curve: f32,
        #[serde(default)]
        clump_variation: f32,
    },
    HairAhoge {
        #[serde(default = "default_ahoge_count")]
        count: u32,
        #[serde(default = "default_ahoge_height")]
        height: f32,
        #[serde(default = "default_ahoge_width")]
        width: f32,
        #[serde(default = "default_ahoge_thick")]
        thickness: f32,
        #[serde(default = "default_ahoge_curve")]
        curve_deg: f32,
        #[serde(default = "default_ahoge_spread")]
        spread_deg: f32,
        #[serde(default = "default_zero")]
        subdivisions: u32,
    },
    AnimalEar {
        #[serde(default = "default_ear_width")]
        width: f32,
        #[serde(default = "default_ear_height")]
        height: f32,
        #[serde(default = "default_ear_depth")]
        depth: f32,
        #[serde(default = "default_ear_curve")]
        curve_back: f32,
        #[serde(default = "default_ear_tip")]
        tip_sharpness: f32,
        #[serde(default = "default_ear_hollow_depth")]
        hollow_depth: f32,
        #[serde(default = "default_ear_hollow_scale")]
        hollow_scale: f32,
        #[serde(default)]
        part_mode: AnimalEarPart,
        #[serde(default = "default_ear_sides")]
        sides: u32,
        #[serde(default = "default_skirt_rings")]
        rings: u32,
        #[serde(default)]
        subdivisions: u32,
        #[serde(default = "default_tufts")]
        tuft_count: u32,
        #[serde(default = "default_jag_depth")]
        tuft_jag: f32,
    },
    EyePair {
        #[serde(default = "default_eye_spacing")]
        spacing: f32,
        #[serde(default = "default_eye_width")]
        eye_width: f32,
        #[serde(default = "default_eye_height")]
        eye_height: f32,
        #[serde(default = "default_eye_depth")]
        eye_depth: f32,
        #[serde(default = "default_iris_width")]
        iris_width: f32,
        #[serde(default = "default_iris_height")]
        iris_height: f32,
        #[serde(default = "default_iris_protrude")]
        iris_protrude: f32,
        #[serde(default)]
        iris_offset: [f32; 2],
        #[serde(default = "default_eyelid_cover")]
        eyelid_cover: f32,
        #[serde(default)]
        tilt_deg: f32,
        #[serde(default = "default_face_wrap")]
        wrap_curve: f32,
        #[serde(default)]
        part_mode: EyePartMode,
        #[serde(default = "default_ear_sides")]
        sides: u32,
        #[serde(default = "default_eye_rings")]
        rings: u32,
        #[serde(default = "default_zero")]
        subdivisions: u32,
        #[serde(default)]
        eye_shape: EyeShape,
        #[serde(default = "default_brow_angle")]
        brow_angle_deg: f32,
        #[serde(default = "default_brow_height")]
        brow_height: f32,
    },
    EarTuft {
        #[serde(default = "default_tuft_width")]
        width: f32,
        #[serde(default = "default_tuft_height")]
        height: f32,
        #[serde(default = "default_tuft_depth")]
        depth: f32,
        #[serde(default = "default_ear_curve")]
        curve_back: f32,
        #[serde(default = "default_tufts")]
        tufts: u32,
        #[serde(default = "default_jag_depth")]
        jag_depth: f32,
        #[serde(default = "default_hair_subdiv")]
        subdivisions: u32,
    },
    StylizedMuzzle {
        #[serde(default = "default_muzzle_width")]
        width: f32,
        #[serde(default = "default_muzzle_height")]
        height: f32,
        #[serde(default = "default_muzzle_depth")]
        depth: f32,
        #[serde(default = "default_muzzle_stroke")]
        stroke_radius: f32,
        #[serde(default = "default_face_wrap")]
        wrap_curve: f32,
        #[serde(default)]
        style: MouthStyle,
        #[serde(default)]
        part_mode: MuzzlePartMode,
        #[serde(default = "default_zero")]
        subdivisions: u32,
    },
    BevelBox {
        size: [f32; 3],
        #[serde(default = "default_hs_bevel")]
        bevel: f32,
        #[serde(default = "default_hs_bevel_segs")]
        segments: u32,
        #[serde(default = "default_vec2_one")]
        taper_top: [f32; 2],
        #[serde(default = "default_hs_crease")]
        crease_angle_deg: f32,
    },
    BevelCylinder {
        radius_bottom: f32,
        #[serde(default)]
        radius_top: Option<f32>,
        height: f32,
        #[serde(default)]
        inner_radius: f32,
        #[serde(default = "default_hs_bevel")]
        bevel: f32,
        #[serde(default = "default_hs_bevel_segs")]
        bevel_segments: u32,
        #[serde(default = "default_segments")]
        sides: u32,
        #[serde(default = "default_full_arc")]
        arc_deg: f32,
        #[serde(default = "default_hs_crease")]
        crease_angle_deg: f32,
    },
    PanelFrame {
        width: f32,
        height: f32,
        #[serde(default = "default_panel_depth")]
        depth: f32,
        #[serde(default = "default_panel_border")]
        border: f32,
        #[serde(default = "default_panel_recess")]
        recess_depth: f32,
        #[serde(default = "default_panel_bevel")]
        bevel: f32,
        #[serde(default)]
        louvers: u32,
        #[serde(default = "default_hs_crease")]
        crease_angle_deg: f32,
    },
    OpticLens {
        #[serde(default = "default_optic_radius")]
        outer_radius: f32,
        #[serde(default = "default_optic_depth")]
        housing_depth: f32,
        #[serde(default = "default_panel_bevel")]
        bevel: f32,
        #[serde(default = "default_optic_bulge")]
        lens_bulge: f32,
        #[serde(default = "default_optic_recess")]
        recess: f32,
        #[serde(default = "default_segments")]
        sides: u32,
        #[serde(default)]
        part_mode: OpticPartMode,
    },
    HumanoidBody {
        #[serde(default)]
        archetype: HumanoidArchetype,
        #[serde(default)]
        build: HumanoidBuild,
        #[serde(default = "default_humanoid_height")]
        height: f32,
        #[serde(default = "default_one")]
        head_scale: f32,
        #[serde(default = "default_one")]
        shoulder_width: f32,
        #[serde(default = "default_one")]
        waist_width: f32,
        #[serde(default = "default_one")]
        hip_width: f32,
        #[serde(default = "default_one")]
        limb_thickness: f32,
        #[serde(default = "default_arm_pose_deg")]
        arm_pose_deg: f32,
        #[serde(default)]
        hand_style: HandStyle,
        #[serde(default)]
        foot_style: FootStyle,
        #[serde(default)]
        part_mode: HumanoidPartMode,
        #[serde(default = "default_hair_subdiv")]
        subdivisions: u32,
    },
    Garment {
        kind: GarmentKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fit_target: Option<String>,
        #[serde(default = "default_hair_subdiv")]
        subdivisions: u32,
    },
}

fn default_flare_curve() -> f32 { 1.5 }
fn default_ahoge_count() -> u32 { 1 }
fn default_ahoge_height() -> f32 { 0.14 }
fn default_ahoge_width() -> f32 { 0.048 }
fn default_ahoge_thick() -> f32 { 0.024 }
fn default_ahoge_curve() -> f32 { 48.0 }
fn default_ahoge_spread() -> f32 { 20.0 }
fn default_brow_angle() -> f32 { 6.0 }
fn default_brow_height() -> f32 { 1.28 }
fn default_humanoid_height() -> f32 { 1.65 }
fn default_arm_pose_deg() -> f32 { 52.0 }

fn default_hs_bevel() -> f32 { 0.025 }
fn default_hs_bevel_segs() -> u32 { 2 }
fn default_hs_crease() -> f32 { 40.0 }
fn default_panel_depth() -> f32 { 0.08 }
fn default_panel_border() -> f32 { 0.05 }
fn default_panel_recess() -> f32 { 0.03 }
fn default_panel_bevel() -> f32 { 0.01 }
fn default_optic_radius() -> f32 { 0.16 }
fn default_optic_depth() -> f32 { 0.10 }
fn default_optic_bulge() -> f32 { 0.035 }
fn default_optic_recess() -> f32 { 0.025 }

fn default_head_width() -> f32 { 0.42 }
fn default_head_height() -> f32 { 0.36 }
fn default_head_depth() -> f32 { 0.36 }
fn default_chin_taper() -> f32 { 0.36 }
fn default_cheek_fullness() -> f32 { 0.16 }
fn default_cheek_y() -> f32 { -0.18 }
fn default_front_flatness() -> f32 { 0.35 }
fn default_head_sides() -> u32 { 28 }
fn default_head_rings() -> u32 { 16 }
fn default_skirt_height() -> f32 { 0.22 }
fn default_waist_rx() -> f32 { 0.13 }
fn default_waist_rz() -> f32 { 0.10 }
fn default_hem_rx() -> f32 { 0.24 }
fn default_hem_rz() -> f32 { 0.21 }
fn default_pleats() -> u32 { 14 }
fn default_pleat_depth() -> f32 { 0.028 }
fn default_pleat_skew() -> f32 { 0.45 }
fn default_skirt_thickness() -> f32 { 0.014 }
fn default_skirt_rings() -> u32 { 6 }
fn default_skirt_crease() -> f32 { 42.0 }
fn default_hair_camber() -> f32 { 0.25 }
fn default_hair_ridge() -> f32 { 0.50 }
fn default_hair_crease() -> f32 { 120.0 }
fn default_hair_subdiv() -> u32 { 1 }
fn default_skull_radii() -> [f32; 3] { [0.22, 0.20, 0.20] }
fn default_azimuth_start() -> f32 { 45.0 }
fn default_azimuth_end() -> f32 { 315.0 }
fn default_hair_strands() -> u32 { 12 }
fn default_root_y_frac() -> f32 { 0.55 }
fn default_hair_length() -> f32 { 0.36 }
fn default_hair_jitter() -> f32 { 0.18 }
fn default_strand_width() -> f32 { 0.09 }
fn default_strand_thickness() -> f32 { 0.032 }
fn default_hair_flare() -> f32 { 0.05 }
fn default_ear_width() -> f32 { 0.14 }
fn default_ear_height() -> f32 { 0.16 }
fn default_ear_depth() -> f32 { 0.08 }
fn default_ear_curve() -> f32 { 0.02 }
fn default_ear_tip() -> f32 { 0.15 }
fn default_ear_hollow_depth() -> f32 { 0.028 }
fn default_ear_hollow_scale() -> f32 { 0.62 }
fn default_ear_sides() -> u32 { 16 }
fn default_eye_spacing() -> f32 { 0.19 }
fn default_eye_width() -> f32 { 0.17 }
fn default_eye_height() -> f32 { 0.125 }
fn default_eye_depth() -> f32 { 0.042 }
fn default_iris_width() -> f32 { 0.042 }
fn default_iris_height() -> f32 { 0.105 }
fn default_iris_protrude() -> f32 { 0.008 }
fn default_eyelid_cover() -> f32 { 0.30 }
fn default_face_wrap() -> f32 { 0.65 }
fn default_eye_rings() -> u32 { 8 }
fn default_tuft_width() -> f32 { 0.105 }
fn default_tuft_height() -> f32 { 0.12 }
fn default_tuft_depth() -> f32 { 0.036 }
fn default_tufts() -> u32 { 3 }
fn default_jag_depth() -> f32 { 0.36 }
fn default_muzzle_width() -> f32 { 0.085 }
fn default_muzzle_height() -> f32 { 0.026 }
fn default_muzzle_depth() -> f32 { 0.016 }
fn default_muzzle_stroke() -> f32 { 0.0045 }
fn default_branch_sides() -> u32 { 4 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MirrorCopySpec {
    #[serde(default)]
    pub axes: [bool; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RepeatSpec {
    #[serde(alias = "radial")]
    Radial {
        count: u32,
        #[serde(default = "default_up_axis")]
        axis: [f32; 3],
        #[serde(default)]
        radius: f32,
        #[serde(default = "default_full_arc")]
        arc_deg: f32,
        #[serde(default)]
        center: [f32; 3],
        #[serde(default)]
        merge: bool,
    },
    #[serde(alias = "linear")]
    Linear {
        count: u32,
        offset: [f32; 3],
        #[serde(default)]
        rotation_step_deg: [f32; 3],
        #[serde(default = "default_scale")]
        scale_step: [f32; 3],
        #[serde(default)]
        merge: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelPartSpec {
    #[serde(default = "default_detail_weight")]
    pub detail_weight: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach: Option<PartAttachSpec>,
    #[serde(default)]
    pub pivot: [f32; 3],
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_scale")]
    pub scale: [f32; 3],
    #[serde(default = "default_material_name")]
    pub material: String,
    #[serde(default)]
    pub uv_projection: UvProjection3D,
    pub geometry: PartGeometrySpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<MeshModifierSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<RepeatSpec>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_mirror_copy_opt"
    )]
    pub mirror_copy: Option<MirrorCopySpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_bind: Option<SkinBindSpec>,
}

impl Default for ModelPartSpec {
    fn default() -> Self {
        Self {
            detail_weight: 1,
            name: String::from("part"),
            parent: None,
            attach: None,
            pivot: [0.0; 3],
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: default_scale(),
            material: default_material_name(),
            uv_projection: UvProjection3D::default(),
            geometry: PartGeometrySpec::SubdivBox {
                size: [1.0, 1.0, 1.0],
                subdivisions: 1,
            },
            resolution: None,
            modifiers: Vec::new(),
            repeat: None,
            mirror_copy: None,
            skin_bind: None,
        }
    }
}

fn default_sway_axis() -> String {
    String::from("z")
}

fn default_secondary_sway_axis() -> String {
    String::from("x")
}

fn default_breathe_amp() -> f32 {
    0.03
}

fn default_breathe_tilt() -> f32 {
    2.5
}

fn default_bob_height() -> f32 {
    0.12
}

fn default_spin_deg() -> f32 {
    360.0
}

fn default_stride_deg() -> f32 {
    28.0
}

fn default_run_stride_deg() -> f32 {
    48.0
}

fn default_run_lean_deg() -> f32 {
    12.0
}

fn default_run_bob() -> f32 {
    0.08
}

fn default_walk_bob() -> f32 {
    0.04
}

fn default_knee_bend_deg() -> f32 {
    32.0
}

fn default_run_knee_bend_deg() -> f32 {
    48.0
}

fn default_elbow_bend_deg() -> f32 {
    20.0
}

fn default_run_elbow_bend_deg() -> f32 {
    55.0
}

fn default_secondary_deg() -> f32 {
    8.0
}

fn default_jump_height() -> f32 {
    0.35
}

fn default_tuck_deg() -> f32 {
    30.0
}

fn default_reach_deg() -> f32 {
    65.0
}

fn default_interact_lean_deg() -> f32 {
    10.0
}

fn default_phase_offset() -> f32 {
    0.25
}

fn default_sway_deg() -> f32 {
    6.0
}

fn default_swing_deg() -> f32 {
    35.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelAnimTrackSpec {
    pub part: String,
    pub path: String,
    #[serde(default)]
    pub relative: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpolation: Option<String>,
    #[serde(deserialize_with = "deserialize_keyframes_flexible")]
    pub keyframes: Vec<(f32, [f32; 4])>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelAnimPresetSpec {
    IdleBreathe {
        parts: Vec<String>,
        #[serde(default = "default_breathe_amp")]
        amplitude: f32,
        #[serde(default = "default_breathe_tilt")]
        tilt_deg: f32,
    },
    BobSpin {
        part: String,
        #[serde(default = "default_bob_height")]
        bob_height: f32,
        #[serde(default = "default_spin_deg")]
        spin_deg: f32,
    },
    WalkBiped {
        #[serde(default)]
        body: Option<String>,
        left_leg: String,
        right_leg: String,
        #[serde(default)]
        left_arm: Option<String>,
        #[serde(default)]
        right_arm: Option<String>,
        #[serde(default = "default_stride_deg")]
        stride_deg: f32,
        #[serde(default = "default_walk_bob")]
        bob_height: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_foot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_foot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_elbow: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_elbow: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pelvis: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        secondary_parts: Vec<String>,
        #[serde(default = "default_knee_bend_deg")]
        knee_bend_deg: f32,
        #[serde(default = "default_elbow_bend_deg")]
        elbow_bend_deg: f32,
        #[serde(default = "default_secondary_deg")]
        secondary_deg: f32,
    },
    RunBiped {
        #[serde(default)]
        body: Option<String>,
        left_leg: String,
        right_leg: String,
        #[serde(default)]
        left_arm: Option<String>,
        #[serde(default)]
        right_arm: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_foot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_foot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_elbow: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_elbow: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        secondary_parts: Vec<String>,
        #[serde(default = "default_run_stride_deg")]
        stride_deg: f32,
        #[serde(default = "default_run_lean_deg")]
        lean_deg: f32,
        #[serde(default = "default_run_bob")]
        bob_height: f32,
        #[serde(default = "default_run_knee_bend_deg")]
        knee_bend_deg: f32,
        #[serde(default = "default_run_elbow_bend_deg")]
        elbow_bend_deg: f32,
        #[serde(default = "default_secondary_deg")]
        secondary_deg: f32,
    },
    Jump {
        #[serde(default)]
        body: Option<String>,
        #[serde(default)]
        left_leg: Option<String>,
        #[serde(default)]
        right_leg: Option<String>,
        #[serde(default)]
        left_arm: Option<String>,
        #[serde(default)]
        right_arm: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right_knee: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        secondary_parts: Vec<String>,
        #[serde(default = "default_jump_height")]
        jump_height: f32,
        #[serde(default = "default_tuck_deg")]
        tuck_deg: f32,
    },
    Interact {
        #[serde(default)]
        body: Option<String>,
        arm: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forearm: Option<String>,
        #[serde(default = "default_reach_deg")]
        reach_deg: f32,
        #[serde(default = "default_interact_lean_deg")]
        lean_deg: f32,
    },
    SecondarySway {
        parts: Vec<String>,
        #[serde(default = "default_secondary_deg")]
        angle_deg: f32,
        #[serde(default = "default_secondary_sway_axis")]
        axis: String,
        #[serde(default = "default_phase_offset")]
        phase_offset: f32,
    },
    Sway {
        parts: Vec<String>,
        #[serde(default = "default_sway_deg")]
        angle_deg: f32,
        #[serde(default = "default_sway_axis")]
        axis: String,
    },
    Swing {
        part: String,
        #[serde(default = "default_swing_deg")]
        angle_deg: f32,
        #[serde(default = "default_sway_axis")]
        axis: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelAnimClipSpec {
    #[serde(default = "default_one")]
    pub duration: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default)]
    pub tracks: Vec<ModelAnimTrackSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<ModelAnimPresetSpec>,
}

impl Default for ModelAnimClipSpec {
    fn default() -> Self {
        Self {
            duration: 1.0,
            looping: true,
            tracks: Vec::new(),
            preset: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model3DSpec {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub character: bool,
    #[serde(default = "default_model_name")]
    pub name: String,
    #[serde(default = "default_resolution")]
    pub resolution: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_triangles: Option<u32>,
    #[serde(default = "default_smooth_iters")]
    pub smooth_iterations: u32,
    #[serde(default = "default_true")]
    pub bake_ao: bool,
    #[serde(default)]
    pub ao_mode: AoMode,
    #[serde(default)]
    pub anchor_to_ground: bool,
    #[serde(default)]
    pub world_coords: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    #[serde(default)]
    pub materials: BTreeMap<String, MeshMaterialSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skeleton: Vec<BoneSpec>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_rig: bool,
    #[serde(default)]
    pub parts: Vec<ModelPartSpec>,
    #[serde(default)]
    pub animations: BTreeMap<String, ModelAnimClipSpec>,
}

impl Default for Model3DSpec {
    fn default() -> Self {
        Self {
            character: false,
            name: String::from("Model3D"),
            resolution: 32,
            target_triangles: None,
            smooth_iterations: 1,
            bake_ao: true,
            ao_mode: AoMode::Auto,
            anchor_to_ground: false,
            world_coords: false,
            palette: None,
            materials: BTreeMap::new(),
            skeleton: Vec::new(),
            auto_rig: false,
            parts: Vec::new(),
            animations: BTreeMap::new(),
        }
    }
}

impl Model3DSpec {
    pub fn single_primitive(&self) -> bool {
        let [part] = self.parts.as_slice() else { return false };
        part.repeat.is_none() && part.modifiers.is_empty() && matches!(
            part.geometry,
            PartGeometrySpec::SubdivBox { .. }
                | PartGeometrySpec::BevelBox { .. }
                | PartGeometrySpec::BevelCylinder { .. }
                | PartGeometrySpec::Sdf(
                    Sdf3DNode::Box { .. } | Sdf3DNode::RoundedBox { .. }
                        | Sdf3DNode::Sphere { .. } | Sdf3DNode::Ellipsoid { .. }
                        | Sdf3DNode::Capsule { .. } | Sdf3DNode::Cylinder { .. }
                        | Sdf3DNode::Cone { .. } | Sdf3DNode::Torus { .. }
                )
        )
    }

    pub fn from_ron(raw: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(raw)
    }

    pub fn to_ron_pretty(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, Default::default())
    }
}
