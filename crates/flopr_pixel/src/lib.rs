pub mod canvas;
pub mod palette;
pub mod spec;

pub use canvas::{Canvas, MAX_CANVAS_DIM, pack_spritesheet, save_spritesheet};
pub use palette::{Palette, Rgba, TRANSPARENT, create_ramp, hex_to_rgba, parse_color, rgba_to_hex};
pub use spec::{
    DrawOp, FrameSpec, RampInput, RampSpec, RenderedSprite, ShadowSpec, SpriteSpec, render_spec,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PixelError {
    #[error("Invalid canvas dimensions {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("Unknown palette '{0}'")]
    UnknownPalette(String),
    #[error("Unknown ramp '{0}'")]
    UnknownRamp(String),
    #[error("Invalid color '{0}'")]
    InvalidColor(String),
    #[error("Frame list cannot be empty")]
    EmptyFrames,
    #[error("Frame size mismatch: expected {expected:?}, got {actual:?}")]
    InconsistentFrameSize {
        expected: (u32, u32),
        actual: (u32, u32),
    },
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
    fn builtin_palettes_and_hue_shifted_ramps() {
        for name in ["pico8", "db16", "sweetie16", "db32", "edg32"] {
            let pal = Palette::load(name).unwrap();
            assert!(!pal.colors().is_empty());
        }
        let edg = Palette::load("edg32").unwrap();
        assert_eq!(edg.colors().len(), 32);
        assert!(edg.get("obsidian").is_some());

        let ramp = create_ramp([56, 183, 100, 255], 5, 0.5, 0.4, 15.0);
        assert_eq!(ramp.len(), 5);
        assert_ne!(ramp[0], ramp[4]);
        let lum = |c: Rgba| c[0] as u32 + c[1] as u32 + c[2] as u32;
        assert!(lum(ramp[0]) < lum(ramp[4]));
    }

    #[test]
    fn primitives_and_flood_fill_work() {
        let mut c = Canvas::new(24, 24).unwrap();
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        let green = [0, 255, 0, 255];

        c.draw_pixel(1, 1, red);
        assert_eq!(c.get_pixel(1, 1), red);

        c.draw_rect(3, 3, 6, 6, blue, false);
        assert_eq!(c.get_pixel(3, 3), blue);
        assert_eq!(c.get_pixel(5, 5), TRANSPARENT);
        c.flood_fill(5, 5, green);
        assert_eq!(c.get_pixel(5, 5), green);
        assert_eq!(c.get_pixel(0, 0), TRANSPARENT);

        c.draw_circle(16, 8, 3, red, true);
        assert_eq!(c.get_pixel(16, 8), red);
        c.draw_ellipse(16, 16, 4, 2, blue, true);
        assert_eq!(c.get_pixel(16, 16), blue);

        c.draw_line(0, 20, 10, 20, red);
        assert_eq!(c.get_pixel(5, 20), red);
        c.draw_thick_line(2, 22, 10, 22, 2, green);
        assert_eq!(c.get_pixel(6, 22), green);

        c.draw_polygon(&[(18, 18), (23, 18), (21, 23)], Some(red), Some(blue));
        assert_eq!(c.get_pixel(18, 18), blue);
        assert_eq!(c.get_pixel(21, 19), red);
    }

    #[test]
    fn shaded_primitives_symmetry_and_filters() {
        let mut c = Canvas::new(16, 16).unwrap();
        let ramp = create_ramp([215, 118, 67, 255], 4, 0.5, 0.4, 10.0);
        c.draw_shaded_sphere(7, 8, 4, &ramp, (-0.6, -0.6));
        assert_ne!(c.get_pixel(5, 6), c.get_pixel(10, 11));

        let mut sym = Canvas::new(8, 8).unwrap();
        sym.draw_pixel(1, 2, [255, 255, 255, 255]);
        sym.mirror_horizontal(true);
        assert_eq!(sym.get_pixel(6, 2), [255, 255, 255, 255]);
        sym.mirror_vertical(true);
        assert_eq!(sym.get_pixel(6, 5), [255, 255, 255, 255]);

        let outlined = sym.auto_outline([20, 12, 28, 255], true);
        assert_eq!(outlined.get_pixel(0, 2), [20, 12, 28, 255]);

        let shadowed = sym.auto_shadow(1, 1, [0, 0, 0, 128]);
        assert_eq!(shadowed.get_pixel(2, 3), [0, 0, 0, 128]);

        let swapped = sym.palette_swap(&[([255, 255, 255, 255], [10, 20, 30, 255])]);
        assert_eq!(swapped.get_pixel(1, 2), [10, 20, 30, 255]);

        let mut cyl = Canvas::new(10, 10).unwrap();
        cyl.draw_shaded_cylinder(1, 1, 6, 8, &ramp, true, (-0.6, -0.6));
        assert_ne!(cyl.get_pixel(2, 4), TRANSPARENT);
    }

    #[test]
    fn png_roundtrip_spritesheet_and_spec() {
        let tmp = std::env::temp_dir().join("flopr_pixel_roundtrip_test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut f1 = Canvas::new(8, 8).unwrap();
        f1.draw_rect(1, 1, 6, 6, [255, 0, 77, 255], true);
        let png_path = tmp.join("single.png");
        f1.save_png(&png_path).unwrap();
        let loaded = Canvas::from_png(&png_path).unwrap();
        assert_eq!(loaded, f1);

        let mut f2 = Canvas::new(8, 8).unwrap();
        f2.draw_circle(4, 4, 2, [0, 228, 54, 255], true);
        let sheet_path = tmp.join("sheet.png");
        let (grid, sw, sh) = save_spritesheet(&[f1, f2], &sheet_path, None).unwrap();
        assert_eq!(grid, [2, 1]);
        assert_eq!((sw, sh), (16, 8));

        let mut ramps = HashMap::new();
        ramps.insert(
            String::from("body"),
            RampSpec {
                base: String::from("#38b764"),
                steps: 4,
                darken_factor: 0.5,
                brighten_factor: 0.4,
                hue_shift_deg: 12.0,
                snap_to_palette: false,
            },
        );
        let spec = SpriteSpec {
            width: 16,
            height: 16,
            palette: Some(String::from("edg32")),
            ramps,
            ops: vec![DrawOp::ShadedSphere {
                cx: 8,
                cy: 8,
                radius: 5,
                ramp: RampInput::Named(String::from("body")),
                light_dir: [-0.6, -0.6],
            }],
            frames: vec![
                FrameSpec {
                    ops: vec![DrawOp::Pixel {
                        x: 6,
                        y: 7,
                        color: String::from("cloud"),
                    }],
                    ..Default::default()
                },
                FrameSpec {
                    ops: vec![DrawOp::Pixel {
                        x: 6,
                        y: 8,
                        color: String::from("cloud"),
                    }],
                    ..Default::default()
                },
            ],
            columns: None,
            mirror_horizontal: None,
            mirror_vertical: None,
            auto_outline: Some(String::from("obsidian")),
            auto_shadow: None,
        };
        let rendered = render_spec(&spec).unwrap();
        assert_eq!(rendered.sheet_grid, [2, 1]);
        assert_eq!(rendered.canvas.width(), 32);
        assert_eq!(rendered.canvas.height(), 16);

        let mut small = Canvas::new(2, 2).unwrap();
        small.set_pixel(0, 0, [255, 0, 0, 255]);
        small.set_pixel(1, 1, [0, 255, 0, 255]);
        let up = small.upscale_nearest(4).unwrap();
        assert_eq!(up.width(), 8);
        assert_eq!(up.height(), 8);
        assert_eq!(up.get_pixel(3, 3), [255, 0, 0, 255]);
        assert_eq!(up.get_pixel(4, 4), [0, 255, 0, 255]);
        assert_eq!(up.get_pixel(7, 0), TRANSPARENT);

        let _ = fs::remove_dir_all(&tmp);
    }
}
