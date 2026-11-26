use crate::ArtError;
use crate::color::{
    ArtPalette, RgbaF, derive_outline_color, derive_shadow_tint, lerp_rgba, linear_to_rgba_u8,
    rgba_u8_to_linear,
};
use crate::material::{apply_surface_texture, shade_pixel, smoothstep, value_noise};
use crate::sdf::Transform2D;
use crate::spec::{ArtFrameSpec, ArtLayer, ArtSpec, BlendMode};
use glam::{Affine2, Vec2};
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const MAX_ART_DIM: u32 = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtCanvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl ArtCanvas {
    pub fn new(width: u32, height: u32) -> Result<Self, ArtError> {
        if width == 0 || height == 0 || width > MAX_ART_DIM || height > MAX_ART_DIM {
            return Err(ArtError::InvalidDimensions { width, height });
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or(ArtError::InvalidDimensions { width, height })?;
        Ok(Self {
            width,
            height,
            pixels: vec![0; len],
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, ArtError> {
        let img = RgbaImage::from_raw(self.width, self.height, self.pixels.clone()).ok_or(
            ArtError::InvalidDimensions {
                width: self.width,
                height: self.height,
            },
        )?;
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes).write_image(
            img.as_raw(),
            self.width,
            self.height,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(bytes)
    }

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), ArtError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.encode_png()?)?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct RenderedArt {
    pub canvas: ArtCanvas,
    pub frame_width: u32,
    pub frame_height: u32,
    pub sheet_grid: [u32; 2],
    pub frame_count: usize,
}

fn composite_pixel(dst: RgbaF, src: RgbaF, mode: BlendMode) -> RgbaF {
    let sa = src[3].clamp(0.0, 1.0);
    if sa <= 1e-6 {
        return dst;
    }
    let da = dst[3].clamp(0.0, 1.0);
    if da <= 1e-6 && matches!(mode, BlendMode::Normal) {
        return [src[0], src[1], src[2], sa];
    }
    let blended = match mode {
        BlendMode::Normal => [src[0], src[1], src[2]],
        BlendMode::Multiply => [dst[0] * src[0], dst[1] * src[1], dst[2] * src[2]],
        BlendMode::Screen => [
            1.0 - (1.0 - dst[0]) * (1.0 - src[0]),
            1.0 - (1.0 - dst[1]) * (1.0 - src[1]),
            1.0 - (1.0 - dst[2]) * (1.0 - src[2]),
        ],
        BlendMode::Overlay => {
            let ov = |b: f32, s: f32| {
                if b < 0.5 {
                    2.0 * b * s
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - s)
                }
            };
            [
                ov(dst[0], src[0]),
                ov(dst[1], src[1]),
                ov(dst[2], src[2]),
            ]
        }
        BlendMode::Add => [
            (dst[0] + src[0]).min(1.0),
            (dst[1] + src[1]).min(1.0),
            (dst[2] + src[2]).min(1.0),
        ],
    };

    let oa = sa + da * (1.0 - sa);
    if oa <= 1e-6 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let k_src = sa * (1.0 - da) / oa;
    let k_dst = da * (1.0 - sa) / oa;
    let k_both = sa * da / oa;
    [
        (src[0] * k_src + dst[0] * k_dst + blended[0] * k_both).clamp(0.0, 1.0),
        (src[1] * k_src + dst[1] * k_dst + blended[1] * k_both).clamp(0.0, 1.0),
        (src[2] * k_src + dst[2] * k_dst + blended[2] * k_both).clamp(0.0, 1.0),
        oa.clamp(0.0, 1.0),
    ]
}

fn eval_sdf_grad(
    layer: &ArtLayer,
    p: Vec2,
    inv_world: Option<&Affine2>,
    scale_factor: f32,
) -> (f32, Vec2) {
    let d = layer.shape.eval_with_affine(p, inv_world, scale_factor);
    let eps = 1.0;
    let dx = layer
        .shape
        .eval_with_affine(p + Vec2::new(eps, 0.0), inv_world, scale_factor)
        - layer
            .shape
            .eval_with_affine(p - Vec2::new(eps, 0.0), inv_world, scale_factor);
    let dy = layer
        .shape
        .eval_with_affine(p + Vec2::new(0.0, eps), inv_world, scale_factor)
        - layer
            .shape
            .eval_with_affine(p - Vec2::new(0.0, eps), inv_world, scale_factor);
    (d, Vec2::new(dx, dy) / (2.0 * eps))
}

fn resolve_world_affine(
    layer_idx: usize,
    all_layers: &[&ArtLayer],
    name_to_idx: &HashMap<&str, usize>,
    frame: Option<&ArtFrameSpec>,
) -> Option<Affine2> {
    let mut chain = Vec::with_capacity(8);
    let mut cur = Some(layer_idx);
    let mut depth = 0usize;
    while let Some(idx) = cur {
        if depth >= 32 {
            break;
        }
        chain.push(idx);
        cur = all_layers[idx]
            .parent
            .as_deref()
            .and_then(|p| name_to_idx.get(p).copied());
        depth += 1;
    }

    let mut world = Affine2::IDENTITY;
    let mut any_transform = false;
    for &idx in chain.iter().rev() {
        let l = all_layers[idx];
        if let Some(t) = frame
            .and_then(|f| l.name.as_deref().and_then(|n| f.layer_transforms.get(n)))
        {
            world *= t.to_affine(l.pivot);
            any_transform = true;
        }
    }
    if any_transform { Some(world) } else { None }
}

fn render_frame_canvas(
    spec: &ArtSpec,
    frame: Option<&ArtFrameSpec>,
    palette: &ArtPalette,
) -> Result<ArtCanvas, ArtError> {
    if spec.width == 0 || spec.height == 0 || spec.width > MAX_ART_DIM || spec.height > MAX_ART_DIM
    {
        return Err(ArtError::InvalidDimensions {
            width: spec.width,
            height: spec.height,
        });
    }
    let ssaa = spec.ssaa.clamp(1, 4);
    let sw = spec.width * ssaa;
    let sh = spec.height * ssaa;
    let total_ssaa = (sw as usize) * (sh as usize);

    let bg_col = if let Some(bg) = &spec.background {
        palette.resolve(bg)?
    } else {
        [0.0, 0.0, 0.0, 0.0]
    };
    let mut fb = vec![bg_col; total_ssaa];
    let mut prev_alpha = vec![0.0_f32; total_ssaa];

    let mut all_layers: Vec<&ArtLayer> = spec.layers.iter().collect();
    if let Some(f) = frame {
        for extra in &f.extra_layers {
            all_layers.push(extra);
        }
    }

    let mut name_to_idx: HashMap<&str, usize> = HashMap::new();
    for (idx, l) in all_layers.iter().enumerate() {
        if let Some(name) = l.name.as_deref() {
            name_to_idx.insert(name, idx);
        }
    }

    let aa = 0.8 / (ssaa as f32).max(1.0);

    for (layer_idx, layer) in all_layers.iter().enumerate() {
        let mut is_visible = layer.visible;
        if let (Some(f), Some(name)) = (frame, layer.name.as_deref()) {
            if f.hide_layers.iter().any(|n| n == name) {
                is_visible = false;
            }
            if f.show_layers.iter().any(|n| n == name) {
                is_visible = true;
            }
        }
        let layer_opacity = frame
            .and_then(|f| {
                layer
                    .name
                    .as_deref()
                    .and_then(|n| f.layer_opacities.get(n).copied())
            })
            .unwrap_or(layer.opacity)
            .clamp(0.0, 1.0);

        if !is_visible || layer_opacity <= 1e-4 {
            continue;
        }

        let world_affine = resolve_world_affine(layer_idx, &all_layers, &name_to_idx, frame);
        let (inv_world, scale_factor) = match world_affine {
            Some(ref w) if w.matrix2.determinant().abs() >= 1e-6 => {
                (Some(w.inverse()), Transform2D::affine_scale_factor(w))
            }
            _ => (None, 1.0),
        };
        let inv_ref = inv_world.as_ref();

        let resolved_fill = layer.fill.resolve(palette)?;
        let resolved_outline_col = if let Some(out) = &layer.outline {
            if let Some(c) = &out.color {
                Some(palette.resolve(c)?)
            } else {
                None
            }
        } else {
            None
        };
        let resolved_shadow = if let Some(sh_spec) = &layer.shadow {
            Some((
                Vec2::from_array(sh_spec.offset),
                sh_spec.blur_px.max(1.0),
                palette.resolve(&sh_spec.color)?,
            ))
        } else {
            None
        };
        let resolved_ao = if let Some(ao) = &layer.inner_ao {
            let c = if let Some(raw) = &ao.color {
                Some(palette.resolve(raw)?)
            } else {
                None
            };
            Some((ao.radius_px.max(1.0), ao.strength.clamp(0.0, 1.0), c))
        } else {
            None
        };

        let mut aabb = layer.shape.aabb();
        if let Some(ref w) = world_affine {
            aabb = aabb.transformed_affine(w);
        }
        let outline_pad = layer
            .outline
            .as_ref()
            .map(|o| o.width.abs() + 2.0)
            .unwrap_or(2.0);
        let shadow_pad = resolved_shadow
            .as_ref()
            .map(|(off, blur, _)| off.x.abs().max(off.y.abs()) + *blur + 2.0)
            .unwrap_or(0.0);
        aabb = aabb.expand(outline_pad + shadow_pad + 3.0);

        let x0 = ((aabb.min_x * ssaa as f32).floor() as i32).max(0) as u32;
        let y0 = ((aabb.min_y * ssaa as f32).floor() as i32).max(0) as u32;
        let x1 = ((aabb.max_x * ssaa as f32).ceil() as i32).min(sw as i32) as u32;
        let y1 = ((aabb.max_y * ssaa as f32).ceil() as i32).min(sh as i32) as u32;
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        let mut cur_layer_alpha = if !layer.clip_to_previous {
            vec![0.0_f32; total_ssaa]
        } else {
            Vec::new()
        };

        for py in y0..y1 {
            for px in x0..x1 {
                let idx = (py as usize) * (sw as usize) + (px as usize);
                let clip_mask = if layer.clip_to_previous {
                    prev_alpha[idx]
                } else {
                    1.0
                };
                if clip_mask <= 1e-4 {
                    continue;
                }
                let world_p = Vec2::new(
                    (px as f32 + 0.5) / ssaa as f32,
                    (py as f32 + 0.5) / ssaa as f32,
                );
                let local_p = inv_ref.map(|m| m.transform_point2(world_p)).unwrap_or(world_p);

                if let Some((off, blur, sh_col)) = resolved_shadow {
                    let sd = layer
                        .shape
                        .eval_with_affine(world_p - off, inv_ref, scale_factor);
                    let sh_cov = 1.0 - smoothstep(-blur * 0.15, blur, sd);
                    if sh_cov > 1e-4 {
                        let s = [
                            sh_col[0],
                            sh_col[1],
                            sh_col[2],
                            sh_col[3] * sh_cov * layer_opacity * clip_mask,
                        ];
                        fb[idx] = composite_pixel(fb[idx], s, BlendMode::Normal);
                    }
                }

                let d = layer.shape.eval_with_affine(world_p, inv_ref, scale_factor);
                let outline_outer = match &layer.outline {
                    Some(o) if !o.inner && o.width > 0.0 => o.width * 0.5,
                    _ => 0.0,
                };
                if d > outline_outer + aa * 2.0 {
                    continue;
                }

                let fill_cov = 1.0 - smoothstep(-aa, aa, d);
                let base_sample = resolved_fill.sample(local_p);

                let mut body_col = if fill_cov > 1e-4 {
                    let (_, grad) = eval_sdf_grad(layer, world_p, inv_ref, scale_factor);
                    let mut shaded = shade_pixel(
                        base_sample,
                        d,
                        grad,
                        &layer.shading,
                        spec.light_dir,
                        palette,
                    );
                    shaded = apply_surface_texture(shaded, local_p, &layer.texture);
                    if let Some((ao_r, ao_str, ao_col)) = resolved_ao {
                        let ao_t = (1.0 - (-d / ao_r).clamp(0.0, 1.0)).powf(1.5) * ao_str;
                        let target_ao = ao_col.unwrap_or_else(|| derive_shadow_tint(shaded, 0.72));
                        shaded = lerp_rgba(shaded, target_ao, ao_t);
                    }
                    shaded[3] *= fill_cov;
                    shaded
                } else {
                    [base_sample[0], base_sample[1], base_sample[2], 0.0]
                };

                if let Some(out) = &layer.outline
                    && out.width > 0.0
                {
                    let hw = out.width * 0.5;
                    let stroke_cov = if out.inner {
                        let cov_outer = 1.0 - smoothstep(-aa, aa, d);
                        let cov_inner = smoothstep(-out.width - aa, -out.width + aa, d);
                        (cov_outer * cov_inner).clamp(0.0, 1.0)
                    } else {
                        let band = d.abs() - hw;
                        (1.0 - smoothstep(-aa, aa, band)).clamp(0.0, 1.0)
                    };
                    if stroke_cov > 1e-4 {
                        let line_col = resolved_outline_col
                            .unwrap_or_else(|| derive_outline_color(base_sample, out.darken));
                        let sa = line_col[3] * stroke_cov;
                        let ba = body_col[3] * (1.0 - sa);
                        let oa = sa + ba;
                        if oa > 1e-5 {
                            body_col = [
                                (line_col[0] * sa + body_col[0] * ba) / oa,
                                (line_col[1] * sa + body_col[1] * ba) / oa,
                                (line_col[2] * sa + body_col[2] * ba) / oa,
                                oa,
                            ];
                        }
                    }
                }

                body_col[3] *= layer_opacity * clip_mask;
                if body_col[3] > 1e-4 {
                    fb[idx] = composite_pixel(fb[idx], body_col, layer.blend_mode);
                    if !layer.clip_to_previous {
                        cur_layer_alpha[idx] =
                            (fill_cov * base_sample[3] * layer_opacity).clamp(0.0, 1.0);
                    }
                }
            }
        }

        if !layer.clip_to_previous {
            prev_alpha = cur_layer_alpha;
        }
    }

    let mut out = ArtCanvas::new(spec.width, spec.height)?;
    let inv_samples = 1.0 / (ssaa * ssaa) as f32;
    for y in 0..spec.height {
        for x in 0..spec.width {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;
            for sy in 0..ssaa {
                for sx in 0..ssaa {
                    let sidx = ((y * ssaa + sy) as usize) * (sw as usize) + (x * ssaa + sx) as usize;
                    let c = fb[sidx];
                    acc_r += c[0] * c[3];
                    acc_g += c[1] * c[3];
                    acc_b += c[2] * c[3];
                    acc_a += c[3];
                }
            }
            let a = (acc_a * inv_samples).clamp(0.0, 1.0);
            let mut lin = if a > 1e-5 {
                let inv_a = inv_samples / a;
                [acc_r * inv_a, acc_g * inv_a, acc_b * inv_a, a]
            } else {
                [0.0, 0.0, 0.0, 0.0]
            };
            if spec.post_grain > 1e-4 && a > 0.05 {
                let g = (value_noise(x as f32 * 0.9, y as f32 * 0.9, 9091) - 0.5)
                    * spec.post_grain.clamp(0.0, 0.35)
                    * 0.2;
                lin[0] = (lin[0] + g).clamp(0.0, 1.0);
                lin[1] = (lin[1] + g).clamp(0.0, 1.0);
                lin[2] = (lin[2] + g).clamp(0.0, 1.0);
            }
            let u8_px = linear_to_rgba_u8(lin);
            let dst_idx = ((y as usize) * (spec.width as usize) + (x as usize)) * 4;
            out.pixels[dst_idx..dst_idx + 4].copy_from_slice(&u8_px);
        }
    }
    let _ = rgba_u8_to_linear;
    Ok(out)
}

pub fn render_spec(spec: &ArtSpec) -> Result<RenderedArt, ArtError> {
    let pal_name = spec.palette.as_deref().unwrap_or("fantasy");
    let palette = ArtPalette::load(pal_name)?;
    let expanded_frames;
    let frame_list: &[ArtFrameSpec] = if !spec.frames.is_empty() {
        &spec.frames
    } else if let Some(anim) = &spec.animation {
        expanded_frames = anim.expand_frames();
        &expanded_frames
    } else {
        let canvas = render_frame_canvas(spec, None, &palette)?;
        return Ok(RenderedArt {
            frame_width: canvas.width(),
            frame_height: canvas.height(),
            sheet_grid: [1, 1],
            frame_count: 1,
            canvas,
        });
    };

    let mut frames = Vec::with_capacity(frame_list.len());
    for frame in frame_list {
        frames.push(render_frame_canvas(spec, Some(frame), &palette)?);
    }

    let count = frames.len() as u32;
    let cols = spec.columns.unwrap_or(count).clamp(1, count);
    let rows = count.div_ceil(cols);
    let fw = spec.width;
    let fh = spec.height;
    let mut sheet = ArtCanvas::new(fw * cols, fh * rows)?;

    for (idx, f) in frames.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let bx = col * fw;
        let by = row * fh;
        for y in 0..fh {
            let src_row = (y as usize) * (fw as usize) * 4;
            let dst_row = ((by + y) as usize) * (sheet.width as usize) * 4 + (bx as usize) * 4;
            sheet.pixels[dst_row..dst_row + (fw as usize) * 4]
                .copy_from_slice(&f.pixels[src_row..src_row + (fw as usize) * 4]);
        }
    }

    Ok(RenderedArt {
        canvas: sheet,
        frame_width: fw,
        frame_height: fh,
        sheet_grid: [cols, rows],
        frame_count: frames.len(),
    })
}
