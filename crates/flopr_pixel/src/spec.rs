use crate::PixelError;
use crate::canvas::{Canvas, DitherPattern, TextureStyle, pack_spritesheet};
use crate::palette::{Palette, Rgba, TRANSPARENT, create_ramp};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpriteSpec {
    #[serde(default = "default_size")]
    pub width: u32,
    #[serde(default = "default_size")]
    pub height: u32,
    #[serde(default)]
    pub palette: Option<String>,
    #[serde(default)]
    pub ramps: HashMap<String, RampSpec>,
    #[serde(default)]
    pub ops: Vec<DrawOp>,
    #[serde(default)]
    pub frames: Vec<FrameSpec>,
    #[serde(default)]
    pub columns: Option<u32>,
    #[serde(default)]
    pub mirror_horizontal: Option<bool>,
    #[serde(default)]
    pub mirror_vertical: Option<bool>,
    #[serde(default)]
    pub auto_outline: Option<String>,
    #[serde(default)]
    pub selective_outline: Option<SelectiveOutlineSpec>,
    #[serde(default)]
    pub auto_shadow: Option<ShadowSpec>,
    #[serde(default)]
    pub shift: Option<[i32; 2]>,
}

fn default_size() -> u32 {
    24
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrameSpec {
    #[serde(default)]
    pub ops: Vec<DrawOp>,
    #[serde(default)]
    pub base_shift: Option<[i32; 2]>,
    #[serde(default)]
    pub mirror_horizontal: Option<bool>,
    #[serde(default)]
    pub mirror_vertical: Option<bool>,
    #[serde(default)]
    pub auto_outline: Option<String>,
    #[serde(default)]
    pub selective_outline: Option<SelectiveOutlineSpec>,
    #[serde(default)]
    pub auto_shadow: Option<ShadowSpec>,
    #[serde(default)]
    pub shift: Option<[i32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SelectiveOutlineSpec {
    #[serde(default = "default_sel_darken")]
    pub darken: f32,
    #[serde(default = "default_sel_hue")]
    pub hue_shift_deg: f32,
    #[serde(default = "default_true")]
    pub diagonal: bool,
    #[serde(default)]
    pub snap_to_palette: bool,
}

impl Default for SelectiveOutlineSpec {
    fn default() -> Self {
        Self {
            darken: default_sel_darken(),
            hue_shift_deg: default_sel_hue(),
            diagonal: true,
            snap_to_palette: false,
        }
    }
}

fn default_sel_darken() -> f32 {
    0.48
}

fn default_sel_hue() -> f32 {
    18.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RampSpec {
    pub base: String,
    #[serde(default = "default_ramp_steps")]
    pub steps: usize,
    #[serde(default = "default_darken")]
    pub darken_factor: f32,
    #[serde(default = "default_brighten")]
    pub brighten_factor: f32,
    #[serde(default)]
    pub hue_shift_deg: f32,
    #[serde(default)]
    pub snap_to_palette: bool,
}

fn default_ramp_steps() -> usize {
    4
}

fn default_darken() -> f32 {
    0.5
}

fn default_brighten() -> f32 {
    0.4
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShadowSpec {
    #[serde(default = "default_shadow_offset")]
    pub dx: i32,
    #[serde(default = "default_shadow_offset")]
    pub dy: i32,
    #[serde(default)]
    pub color: Option<String>,
}

fn default_shadow_offset() -> i32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RampInput {
    Named(String),
    Colors(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DrawOp {
    Pixel {
        x: i32,
        y: i32,
        color: String,
    },
    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: String,
        #[serde(default = "default_true")]
        fill: bool,
    },
    Circle {
        cx: i32,
        cy: i32,
        radius: i32,
        color: String,
        #[serde(default = "default_true")]
        fill: bool,
    },
    Ellipse {
        cx: i32,
        cy: i32,
        rx: i32,
        ry: i32,
        color: String,
        #[serde(default = "default_true")]
        fill: bool,
    },
    Line {
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        color: String,
    },
    ThickLine {
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        thickness: i32,
        color: String,
    },
    Polygon {
        points: Vec<[i32; 2]>,
        #[serde(default)]
        fill_color: Option<String>,
        #[serde(default)]
        outline_color: Option<String>,
    },
    ShadedSphere {
        cx: i32,
        cy: i32,
        radius: i32,
        ramp: RampInput,
        #[serde(default = "default_light_dir")]
        light_dir: [f32; 2],
    },
    ShadedCylinder {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: RampInput,
        #[serde(default = "default_true")]
        vertical: bool,
        #[serde(default = "default_light_dir")]
        light_dir: [f32; 2],
    },
    FloodFill {
        x: i32,
        y: i32,
        color: String,
    },
    MirrorHorizontal {
        #[serde(default = "default_true")]
        from_left: bool,
    },
    MirrorVertical {
        #[serde(default = "default_true")]
        from_top: bool,
    },
    AutoOutline {
        color: String,
        #[serde(default = "default_true")]
        diagonal: bool,
    },
    AutoShadow {
        #[serde(default = "default_shadow_offset")]
        dx: i32,
        #[serde(default = "default_shadow_offset")]
        dy: i32,
        #[serde(default)]
        color: Option<String>,
    },
    PaletteSwap {
        swaps: HashMap<String, String>,
    },
    RoundedRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: i32,
        color: String,
        #[serde(default = "default_true")]
        fill: bool,
    },
    Capsule {
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: i32,
        color: String,
    },
    Bezier {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_thickness")]
        thickness: i32,
        color: String,
    },
    ShadedEllipse {
        cx: i32,
        cy: i32,
        rx: i32,
        ry: i32,
        ramp: RampInput,
        #[serde(default = "default_light_dir")]
        light_dir: [f32; 2],
    },
    ShadedPolygon {
        points: Vec<[i32; 2]>,
        ramp: RampInput,
        #[serde(default = "default_light_dir")]
        light_dir: [f32; 2],
        #[serde(default = "default_bevel")]
        bevel: f32,
    },
    DitherGradient {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: RampInput,
        #[serde(default)]
        pattern: DitherPattern,
        #[serde(default = "default_true")]
        vertical: bool,
    },
    NoiseTexture {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: RampInput,
        #[serde(default)]
        style: TextureStyle,
        #[serde(default = "default_seed")]
        seed: u64,
        #[serde(default = "default_scale")]
        scale: f32,
    },
    SelectiveOutline {
        #[serde(default = "default_sel_darken")]
        darken: f32,
        #[serde(default = "default_sel_hue")]
        hue_shift_deg: f32,
        #[serde(default = "default_true")]
        diagonal: bool,
        #[serde(default)]
        snap_to_palette: bool,
    },
    Shift {
        dx: i32,
        dy: i32,
    },
    Layer {
        ops: Vec<DrawOp>,
        #[serde(default)]
        offset: [i32; 2],
        #[serde(default = "default_true")]
        blend_alpha: bool,
        #[serde(default)]
        auto_outline: Option<String>,
        #[serde(default)]
        selective_outline: Option<SelectiveOutlineSpec>,
    },
}

fn default_thickness() -> i32 {
    1
}

fn default_bevel() -> f32 {
    0.5
}

fn default_seed() -> u64 {
    1337
}

fn default_scale() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_light_dir() -> [f32; 2] {
    [-0.577, -0.577]
}

#[derive(Clone, Debug)]
pub struct RenderedSprite {
    pub canvas: Canvas,
    pub frame_width: u32,
    pub frame_height: u32,
    pub sheet_grid: [u32; 2],
    pub frame_count: usize,
}

pub fn render_spec(spec: &SpriteSpec) -> Result<RenderedSprite, PixelError> {
    let palette_name = spec.palette.as_deref().unwrap_or("edg32");
    let palette = Palette::load(palette_name)?;
    let mut resolved_ramps = HashMap::new();
    for (name, ramp_spec) in &spec.ramps {
        let base = palette
            .resolve(&ramp_spec.base)?
            .unwrap_or([255, 255, 255, 255]);
        let mut ramp = create_ramp(
            base,
            ramp_spec.steps.max(1),
            ramp_spec.darken_factor,
            ramp_spec.brighten_factor,
            ramp_spec.hue_shift_deg,
        );
        if ramp_spec.snap_to_palette {
            ramp = palette.snap_ramp(&ramp);
        }
        resolved_ramps.insert(name.clone(), ramp);
    }

    if spec.frames.is_empty() {
        let mut canvas = Canvas::new(spec.width, spec.height)?;
        apply_ops(&mut canvas, &spec.ops, &palette, &resolved_ramps)?;
        apply_post_filters(
            &mut canvas,
            &palette,
            spec.mirror_horizontal,
            spec.mirror_vertical,
            spec.auto_outline.as_deref(),
            spec.selective_outline.as_ref(),
            spec.auto_shadow.as_ref(),
            spec.shift,
        )?;
        let fw = canvas.width();
        let fh = canvas.height();
        return Ok(RenderedSprite {
            canvas,
            frame_width: fw,
            frame_height: fh,
            sheet_grid: [1, 1],
            frame_count: 1,
        });
    }

    let mut base_canvas = Canvas::new(spec.width, spec.height)?;
    if !spec.ops.is_empty() {
        apply_ops(&mut base_canvas, &spec.ops, &palette, &resolved_ramps)?;
    }

    let mut frames = Vec::with_capacity(spec.frames.len());
    for frame in &spec.frames {
        let mut c = if let Some([dx, dy]) = frame.base_shift {
            base_canvas.shift(dx, dy)
        } else {
            base_canvas.clone()
        };
        apply_ops(&mut c, &frame.ops, &palette, &resolved_ramps)?;
        let mh = frame.mirror_horizontal.or(spec.mirror_horizontal);
        let mv = frame.mirror_vertical.or(spec.mirror_vertical);
        let outline = frame
            .auto_outline
            .as_deref()
            .or(spec.auto_outline.as_deref());
        let sel_outline = frame
            .selective_outline
            .as_ref()
            .or(spec.selective_outline.as_ref());
        let shadow = frame.auto_shadow.as_ref().or(spec.auto_shadow.as_ref());
        let shift = frame.shift.or(spec.shift);
        apply_post_filters(
            &mut c,
            &palette,
            mh,
            mv,
            outline,
            sel_outline,
            shadow,
            shift,
        )?;
        frames.push(c);
    }

    let frame_count = frames.len();
    let (sheet, sheet_grid) = pack_spritesheet(&frames, spec.columns)?;
    Ok(RenderedSprite {
        canvas: sheet,
        frame_width: spec.width,
        frame_height: spec.height,
        sheet_grid,
        frame_count,
    })
}

fn resolve_rgba(palette: &Palette, color: &str) -> Result<Rgba, PixelError> {
    Ok(palette.resolve(color)?.unwrap_or(TRANSPARENT))
}

fn resolve_ramp_input(
    input: &RampInput,
    palette: &Palette,
    ramps: &HashMap<String, Vec<Rgba>>,
) -> Result<Vec<Rgba>, PixelError> {
    match input {
        RampInput::Named(name) => ramps
            .get(name)
            .cloned()
            .ok_or_else(|| PixelError::UnknownRamp(name.clone())),
        RampInput::Colors(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(resolve_rgba(palette, item)?);
            }
            Ok(out)
        }
    }
}

fn apply_ops(
    canvas: &mut Canvas,
    ops: &[DrawOp],
    palette: &Palette,
    ramps: &HashMap<String, Vec<Rgba>>,
) -> Result<(), PixelError> {
    for op in ops {
        match op {
            DrawOp::Pixel { x, y, color } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_pixel(*x, *y, c);
            }
            DrawOp::Rect {
                x,
                y,
                w,
                h,
                color,
                fill,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_rect(*x, *y, *w, *h, c, *fill);
            }
            DrawOp::Circle {
                cx,
                cy,
                radius,
                color,
                fill,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_circle(*cx, *cy, *radius, c, *fill);
            }
            DrawOp::Ellipse {
                cx,
                cy,
                rx,
                ry,
                color,
                fill,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_ellipse(*cx, *cy, *rx, *ry, c, *fill);
            }
            DrawOp::Line {
                x0,
                y0,
                x1,
                y1,
                color,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_line(*x0, *y0, *x1, *y1, c);
            }
            DrawOp::ThickLine {
                x0,
                y0,
                x1,
                y1,
                thickness,
                color,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_thick_line(*x0, *y0, *x1, *y1, *thickness, c);
            }
            DrawOp::Polygon {
                points,
                fill_color,
                outline_color,
            } => {
                let pts: Vec<(i32, i32)> = points.iter().map(|p| (p[0], p[1])).collect();
                let fill = match fill_color {
                    Some(col) => palette.resolve(col)?,
                    None => None,
                };
                let outline = match outline_color {
                    Some(col) => palette.resolve(col)?,
                    None => None,
                };
                canvas.draw_polygon(&pts, fill, outline);
            }
            DrawOp::ShadedSphere {
                cx,
                cy,
                radius,
                ramp,
                light_dir,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                canvas.draw_shaded_sphere(*cx, *cy, *radius, &cols, (light_dir[0], light_dir[1]));
            }
            DrawOp::ShadedCylinder {
                x,
                y,
                w,
                h,
                ramp,
                vertical,
                light_dir,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                canvas.draw_shaded_cylinder(
                    *x,
                    *y,
                    *w,
                    *h,
                    &cols,
                    *vertical,
                    (light_dir[0], light_dir[1]),
                );
            }
            DrawOp::FloodFill { x, y, color } => {
                let c = resolve_rgba(palette, color)?;
                canvas.flood_fill(*x, *y, c);
            }
            DrawOp::MirrorHorizontal { from_left } => {
                canvas.mirror_horizontal(*from_left);
            }
            DrawOp::MirrorVertical { from_top } => {
                canvas.mirror_vertical(*from_top);
            }
            DrawOp::AutoOutline { color, diagonal } => {
                let c = resolve_rgba(palette, color)?;
                *canvas = canvas.auto_outline(c, *diagonal);
            }
            DrawOp::AutoShadow { dx, dy, color } => {
                let c = match color {
                    Some(s) => resolve_rgba(palette, s)?,
                    None => [0, 0, 0, 120],
                };
                *canvas = canvas.auto_shadow(*dx, *dy, c);
            }
            DrawOp::PaletteSwap { swaps } => {
                let mut pairs = Vec::with_capacity(swaps.len());
                for (src, dst) in swaps {
                    let s = resolve_rgba(palette, src)?;
                    let d = resolve_rgba(palette, dst)?;
                    pairs.push((s, d));
                }
                *canvas = canvas.palette_swap(&pairs);
            }
            DrawOp::RoundedRect {
                x,
                y,
                w,
                h,
                radius,
                color,
                fill,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_rounded_rect(*x, *y, *w, *h, *radius, c, *fill);
            }
            DrawOp::Capsule {
                x0,
                y0,
                x1,
                y1,
                radius,
                color,
            } => {
                let c = resolve_rgba(palette, color)?;
                canvas.draw_capsule(*x0, *y0, *x1, *y1, *radius, c);
            }
            DrawOp::Bezier {
                points,
                thickness,
                color,
            } => {
                let c = resolve_rgba(palette, color)?;
                let pts: Vec<(f32, f32)> = points.iter().map(|p| (p[0], p[1])).collect();
                canvas.draw_bezier(&pts, *thickness, c);
            }
            DrawOp::ShadedEllipse {
                cx,
                cy,
                rx,
                ry,
                ramp,
                light_dir,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                canvas.draw_shaded_ellipse(*cx, *cy, *rx, *ry, &cols, (light_dir[0], light_dir[1]));
            }
            DrawOp::ShadedPolygon {
                points,
                ramp,
                light_dir,
                bevel,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                let pts: Vec<(i32, i32)> = points.iter().map(|p| (p[0], p[1])).collect();
                canvas.draw_shaded_polygon(&pts, &cols, (light_dir[0], light_dir[1]), *bevel);
            }
            DrawOp::DitherGradient {
                x,
                y,
                w,
                h,
                ramp,
                pattern,
                vertical,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                canvas.draw_dither_gradient(*x, *y, *w, *h, &cols, *pattern, *vertical);
            }
            DrawOp::NoiseTexture {
                x,
                y,
                w,
                h,
                ramp,
                style,
                seed,
                scale,
            } => {
                let cols = resolve_ramp_input(ramp, palette, ramps)?;
                canvas.draw_noise_texture(*x, *y, *w, *h, &cols, *style, *seed, *scale);
            }
            DrawOp::SelectiveOutline {
                darken,
                hue_shift_deg,
                diagonal,
                snap_to_palette,
            } => {
                let pal_opt = if *snap_to_palette { Some(palette) } else { None };
                *canvas = canvas.selective_outline(*darken, *hue_shift_deg, *diagonal, pal_opt);
            }
            DrawOp::Shift { dx, dy } => {
                *canvas = canvas.shift(*dx, *dy);
            }
            DrawOp::Layer {
                ops: layer_ops,
                offset,
                blend_alpha,
                auto_outline,
                selective_outline,
            } => {
                let mut layer_canvas = Canvas::new(canvas.width(), canvas.height())?;
                apply_ops(&mut layer_canvas, layer_ops, palette, ramps)?;
                if let Some(outline) = auto_outline {
                    let c = resolve_rgba(palette, outline)?;
                    if c[3] > 0 {
                        layer_canvas = layer_canvas.auto_outline(c, true);
                    }
                }
                if let Some(sel) = selective_outline {
                    let pal_opt = if sel.snap_to_palette {
                        Some(palette)
                    } else {
                        None
                    };
                    layer_canvas = layer_canvas.selective_outline(
                        sel.darken,
                        sel.hue_shift_deg,
                        sel.diagonal,
                        pal_opt,
                    );
                }
                canvas.blit(&layer_canvas, offset[0], offset[1], *blend_alpha);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_post_filters(
    canvas: &mut Canvas,
    palette: &Palette,
    mirror_horizontal: Option<bool>,
    mirror_vertical: Option<bool>,
    auto_outline: Option<&str>,
    selective_outline: Option<&SelectiveOutlineSpec>,
    auto_shadow: Option<&ShadowSpec>,
    shift: Option<[i32; 2]>,
) -> Result<(), PixelError> {
    if let Some([dx, dy]) = shift {
        *canvas = canvas.shift(dx, dy);
    }
    if let Some(true) = mirror_horizontal {
        canvas.mirror_horizontal(true);
    }
    if let Some(true) = mirror_vertical {
        canvas.mirror_vertical(true);
    }
    if let Some(outline) = auto_outline {
        let c = resolve_rgba(palette, outline)?;
        if c[3] > 0 {
            *canvas = canvas.auto_outline(c, true);
        }
    }
    if let Some(sel) = selective_outline {
        let pal_opt = if sel.snap_to_palette {
            Some(palette)
        } else {
            None
        };
        *canvas = canvas.selective_outline(sel.darken, sel.hue_shift_deg, sel.diagonal, pal_opt);
    }
    if let Some(shadow) = auto_shadow {
        let c = match shadow.color.as_deref() {
            Some(raw) => resolve_rgba(palette, raw)?,
            None => [0, 0, 0, 120],
        };
        *canvas = canvas.auto_shadow(shadow.dx, shadow.dy, c);
    }
    Ok(())
}
