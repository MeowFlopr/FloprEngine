pub mod color;
pub mod material;
pub mod render;
pub mod sdf;
pub mod spec;

pub use color::{ArtPalette, RgbaF};
pub use material::{
    ColorStop, DropShadowSpec, FillStyle, InnerAoSpec, OutlineSpec, ShadingMode, SurfaceTexture,
};
pub use render::{ArtCanvas, MAX_ART_DIM, RenderedArt, render_spec};
pub use sdf::{Aabb, CornerRadii, SdfNode, SdfShape, Transform2D};
pub use spec::{ArtAnimationSpec, ArtFrameSpec, ArtKeyframe, ArtLayer, ArtSpec, BlendMode, EasingKind};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArtError {
    #[error("Invalid art dimensions {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("Unknown palette '{0}'")]
    UnknownPalette(String),
    #[error("Invalid color '{0}'")]
    InvalidColor(String),
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;

    #[test]
    fn sdf_shapes_shading_clip_and_spritesheet() {
        let mut layer_transforms = HashMap::new();
        layer_transforms.insert(
            String::from("body"),
            Transform2D {
                translate: [0.0, -6.0],
                rotate_deg: 0.0,
                scale: [1.04, 0.94],
                pivot: Some([128.0, 190.0]),
            },
        );

        let spec = ArtSpec {
            width: 256,
            height: 256,
            ssaa: 2,
            background: None,
            light_dir: [-0.6, -0.6],
            palette: Some(String::from("fantasy")),
            layers: vec![
                ArtLayer {
                    name: Some(String::from("body")),
                    parent: None,
                    pivot: None,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::SmoothUnion {
                        k: 18.0,
                        children: vec![
                            SdfShape::from_node(SdfNode::Ellipse {
                                cx: 128.0,
                                cy: 156.0,
                                rx: 68.0,
                                ry: 54.0,
                            }),
                            SdfShape::from_node(SdfNode::Capsule {
                                ax: 92.0,
                                ay: 188.0,
                                bx: 164.0,
                                by: 188.0,
                                ra: 18.0,
                                rb: Some(18.0),
                            }),
                        ],
                    }),
                    fill: FillStyle::RadialGradient {
                        center: [110.0, 130.0],
                        radius: 95.0,
                        stops: vec![
                            ColorStop {
                                offset: 0.0,
                                color: String::from("#6ef7b2"),
                            },
                            ColorStop {
                                offset: 1.0,
                                color: String::from("jade"),
                            },
                        ],
                    },
                    shading: ShadingMode::Cel {
                        steps: 3,
                        bevel_px: 65.0,
                        softness: 0.08,
                        shadow_tint: None,
                        highlight_tint: None,
                        rim_strength: 0.35,
                        specular: 0.25,
                        light_dir: None,
                    },
                    texture: SurfaceTexture::Grain {
                        amount: 0.15,
                        scale: 1.5,
                    },
                    outline: Some(OutlineSpec {
                        width: 4.0,
                        color: None,
                        darken: 0.65,
                        inner: false,
                    }),
                    shadow: Some(DropShadowSpec {
                        offset: [0.0, 10.0],
                        blur_px: 12.0,
                        color: String::from("#0d0f1855"),
                    }),
                    inner_ao: Some(InnerAoSpec {
                        radius_px: 16.0,
                        strength: 0.28,
                        color: None,
                    }),
                },
                ArtLayer {
                    name: Some(String::from("highlight_band")),
                    parent: None,
                    pivot: None,
                    visible: true,
                    opacity: 0.55,
                    blend_mode: BlendMode::Screen,
                    clip_to_previous: true,
                    shape: SdfShape::from_node(SdfNode::Ellipse {
                        cx: 112.0,
                        cy: 122.0,
                        rx: 28.0,
                        ry: 14.0,
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("#ffffff"),
                    },
                    shading: ShadingMode::Flat,
                    texture: SurfaceTexture::None,
                    outline: None,
                    shadow: None,
                    inner_ao: None,
                },
                ArtLayer {
                    name: Some(String::from("crown")),
                    parent: None,
                    pivot: None,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::Polygon {
                        points: vec![
                            [98.0, 106.0],
                            [92.0, 68.0],
                            [114.0, 86.0],
                            [128.0, 56.0],
                            [142.0, 86.0],
                            [164.0, 68.0],
                            [158.0, 106.0],
                        ],
                        round: 2.5,
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("gold"),
                    },
                    shading: ShadingMode::Metallic {
                        bevel_px: 16.0,
                        roughness: 0.25,
                        light_dir: None,
                    },
                    texture: SurfaceTexture::BrushedMetal {
                        amount: 0.18,
                        scale: 1.2,
                        angle_deg: 25.0,
                    },
                    outline: Some(OutlineSpec {
                        width: 3.5,
                        color: None,
                        darken: 0.65,
                        inner: false,
                    }),
                    shadow: None,
                    inner_ao: None,
                },
            ],
            frames: vec![
                ArtFrameSpec::default(),
                ArtFrameSpec {
                    layer_transforms,
                    ..Default::default()
                },
            ],
            animation: None,
            columns: Some(2),
            post_grain: 0.05,
        };

        let ron = spec.to_ron_pretty().unwrap();
        let parsed = ArtSpec::from_ron(&ron).unwrap();
        assert_eq!(spec, parsed);

        let rendered = render_spec(&parsed).unwrap();
        assert_eq!(rendered.sheet_grid, [2, 1]);
        assert_eq!(rendered.canvas.width(), 512);
        assert_eq!(rendered.canvas.height(), 256);
        assert!(rendered.canvas.get_pixel(128, 156)[3] > 240);
        assert_eq!(rendered.canvas.get_pixel(2, 2), [0, 0, 0, 0]);

        let tmp = std::env::temp_dir().join("flopr_art_roundtrip_test");
        let _ = fs::remove_dir_all(&tmp);
        let out_png = tmp.join("slime_sheet.png");
        rendered.canvas.save_png(&out_png).unwrap();
        assert!(fs::metadata(&out_png).unwrap().len() > 200);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn hierarchy_visibility_and_keyframe_animation_work() {
        let mut kf0_tr = HashMap::new();
        kf0_tr.insert(
            String::from("arm"),
            Transform2D {
                translate: [0.0, 0.0],
                rotate_deg: 0.0,
                scale: [1.0, 1.0],
                pivot: None,
            },
        );
        let mut kf1_tr = HashMap::new();
        kf1_tr.insert(
            String::from("arm"),
            Transform2D {
                translate: [0.0, 0.0],
                rotate_deg: 90.0,
                scale: [1.0, 1.0],
                pivot: None,
            },
        );
        let mut kf1_op = HashMap::new();
        kf1_op.insert(String::from("badge"), 0.0);

        let spec = ArtSpec {
            width: 128,
            height: 128,
            ssaa: 1,
            palette: Some(String::from("fantasy")),
            layers: vec![
                ArtLayer {
                    name: Some(String::from("arm")),
                    parent: None,
                    pivot: Some([64.0, 64.0]),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::Capsule {
                        ax: 64.0,
                        ay: 64.0,
                        bx: 94.0,
                        by: 64.0,
                        ra: 8.0,
                        rb: Some(8.0),
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("cobalt"),
                    },
                    shading: ShadingMode::Flat,
                    texture: SurfaceTexture::None,
                    outline: None,
                    shadow: None,
                    inner_ao: None,
                },
                ArtLayer {
                    name: Some(String::from("tip")),
                    parent: Some(String::from("arm")),
                    pivot: None,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::Circle {
                        cx: 96.0,
                        cy: 64.0,
                        r: 10.0,
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("gold"),
                    },
                    shading: ShadingMode::Flat,
                    texture: SurfaceTexture::None,
                    outline: None,
                    shadow: None,
                    inner_ao: None,
                },
                ArtLayer {
                    name: Some(String::from("badge")),
                    parent: None,
                    pivot: None,
                    visible: true,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::Circle {
                        cx: 20.0,
                        cy: 20.0,
                        r: 8.0,
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("crimson"),
                    },
                    shading: ShadingMode::Flat,
                    texture: SurfaceTexture::None,
                    outline: None,
                    shadow: None,
                    inner_ao: None,
                },
                ArtLayer {
                    name: Some(String::from("hidden_spark")),
                    parent: None,
                    pivot: None,
                    visible: false,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    clip_to_previous: false,
                    shape: SdfShape::from_node(SdfNode::Circle {
                        cx: 20.0,
                        cy: 100.0,
                        r: 8.0,
                    }),
                    fill: FillStyle::Solid {
                        color: String::from("emerald"),
                    },
                    shading: ShadingMode::Flat,
                    texture: SurfaceTexture::None,
                    outline: None,
                    shadow: None,
                    inner_ao: None,
                },
            ],
            animation: Some(ArtAnimationSpec {
                frame_count: 4,
                loop_cycle: true,
                keyframes: vec![
                    ArtKeyframe {
                        t: 0.0,
                        easing: EasingKind::Linear,
                        layer_transforms: kf0_tr,
                        layer_opacities: HashMap::new(),
                        hide_layers: Vec::new(),
                        show_layers: Vec::new(),
                    },
                    ArtKeyframe {
                        t: 0.5,
                        easing: EasingKind::Linear,
                        layer_transforms: kf1_tr,
                        layer_opacities: kf1_op,
                        hide_layers: vec![String::from("badge")],
                        show_layers: vec![String::from("hidden_spark")],
                    },
                ],
            }),
            ..Default::default()
        };

        let ron = spec.to_ron_pretty().unwrap();
        let parsed = ArtSpec::from_ron(&ron).unwrap();
        assert_eq!(spec, parsed);

        let rendered = render_spec(&parsed).unwrap();
        assert_eq!(rendered.sheet_grid, [4, 1]);
        assert_eq!(rendered.frame_count, 4);
        assert_eq!(rendered.canvas.width(), 512);

        assert!(rendered.canvas.get_pixel(96, 64)[3] > 200);
        assert!(rendered.canvas.get_pixel(20, 20)[3] > 200);
        assert_eq!(rendered.canvas.get_pixel(20, 100)[3], 0);

        let frame2_x = 256;
        assert!(rendered.canvas.get_pixel(frame2_x + 64, 96)[3] > 200);
        assert_eq!(rendered.canvas.get_pixel(frame2_x + 20, 20)[3], 0);
        assert!(rendered.canvas.get_pixel(frame2_x + 20, 100)[3] > 200);
    }
}
