use crate::components::BlendMode2D;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_segments() -> u32 {
    48
}

fn default_stroke_width() -> f32 {
    4.0
}

fn default_fill() -> [f32; 4] {
    [0.22, 0.56, 0.96, 1.0]
}

fn default_stroke() -> [f32; 4] {
    [1.0, 1.0, 1.0, 1.0]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ShapeKind2D {
    Rect {
        size: [f32; 2],
        #[serde(default)]
        corner_radius: f32,
    },
    Circle {
        radius: f32,
        #[serde(default = "default_segments")]
        segments: u32,
    },
    Ring {
        outer_radius: f32,
        inner_radius: f32,
        #[serde(default = "default_segments")]
        segments: u32,
    },
    Polygon {
        radius: f32,
        sides: u32,
    },
    Star {
        outer_radius: f32,
        inner_radius: f32,
        points: u32,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        #[serde(default)]
        closed: bool,
    },
}

impl Default for ShapeKind2D {
    fn default() -> Self {
        Self::Rect {
            size: [160.0, 160.0],
            corner_radius: 16.0,
        }
    }
}

/// Vector motion-design 2D shape with Trim Paths (`fill_color` and `stroke_color` are sRGB `[0..1]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape2D {
    #[serde(default)]
    pub kind: ShapeKind2D,
    #[serde(default = "default_fill")]
    pub fill_color: [f32; 4],
    #[serde(default = "default_stroke")]
    pub stroke_color: [f32; 4],
    #[serde(default = "default_stroke_width")]
    pub stroke_width: f32,
    #[serde(default)]
    pub trim_start: f32,
    #[serde(default = "default_one")]
    pub trim_end: f32,
    #[serde(default)]
    pub trim_offset: f32,
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub blend_mode: BlendMode2D,
    #[serde(default = "default_true")]
    pub visible: bool,
}

impl Default for Shape2D {
    fn default() -> Self {
        Self {
            kind: ShapeKind2D::default(),
            fill_color: default_fill(),
            stroke_color: default_stroke(),
            stroke_width: default_stroke_width(),
            trim_start: 0.0,
            trim_end: 1.0,
            trim_offset: 0.0,
            layer: 0,
            blend_mode: BlendMode2D::Alpha,
            visible: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::EntityData;

    #[test]
    fn legacy_entity_and_shape2d_ron_compat() {
        let shape = Shape2D {
            kind: ShapeKind2D::Ring {
                outer_radius: 90.0,
                inner_radius: 64.0,
                segments: 64,
            },
            trim_start: 0.1,
            trim_end: 0.85,
            trim_offset: 0.25,
            ..Default::default()
        };
        let encoded = ron::to_string(&shape).unwrap();
        let decoded: Shape2D = ron::from_str(&encoded).unwrap();
        assert_eq!(shape, decoded);

        let min_shape: Shape2D = ron::from_str("(kind: Circle(radius: 40.0))").unwrap();
        assert!(min_shape.visible);
        assert!((min_shape.trim_end - 1.0).abs() < 1e-5);

        let mut ent = EntityData::new_empty(1, "LegacyNode");
        ent.shape2d = None;
        let ent_ron = ron::to_string(&ent).unwrap();
        let ent_decoded: EntityData = ron::from_str(&ent_ron).unwrap();
        assert!(ent_decoded.shape2d.is_none());
    }
}
