use crate::PixelError;
use crate::palette::{Palette, Rgba, TRANSPARENT, shift_color_for_outline};
use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::Path;

pub const MAX_CANVAS_DIM: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DitherPattern {
    Bayer2x2,
    #[default]
    Bayer4x4,
    Checker,
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextureStyle {
    #[default]
    Stone,
    Grass,
    Brick,
    Wood,
    Metal,
    Speckle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Result<Self, PixelError> {
        if width == 0 || height == 0 || width > MAX_CANVAS_DIM || height > MAX_CANVAS_DIM {
            return Err(PixelError::InvalidDimensions { width, height });
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .ok_or(PixelError::InvalidDimensions { width, height })?;
        Ok(Self {
            width,
            height,
            pixels: vec![TRANSPARENT; len],
        })
    }

    pub fn from_rgba(width: u32, height: u32, pixels: Vec<Rgba>) -> Result<Self, PixelError> {
        let mut canvas = Self::new(width, height)?;
        if pixels.len() != canvas.pixels.len() {
            return Err(PixelError::InvalidDimensions { width, height });
        }
        canvas.pixels = pixels;
        Ok(canvas)
    }

    pub fn from_png(path: impl AsRef<Path>) -> Result<Self, PixelError> {
        let img = image::open(path)?.into_rgba8();
        let (width, height) = img.dimensions();
        let raw = img.into_raw();
        let mut pixels = Vec::with_capacity((width as usize) * (height as usize));
        for chunk in raw.as_chunks::<4>().0 {
            pixels.push(*chunk);
        }
        Self::from_rgba(width, height, pixels)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height
    }

    pub fn get_pixel(&self, x: i32, y: i32) -> Rgba {
        if !self.in_bounds(x, y) {
            return TRANSPARENT;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.pixels[idx]
    }

    pub fn set_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if !self.in_bounds(x, y) {
            return;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.pixels[idx] = color;
    }

    pub fn draw_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        self.set_pixel(x, y, color);
    }

    pub fn blend_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if !self.in_bounds(x, y) || color[3] == 0 {
            return;
        }
        if color[3] == 255 {
            self.set_pixel(x, y, color);
            return;
        }
        let bg = self.get_pixel(x, y);
        if bg[3] == 0 {
            self.set_pixel(x, y, color);
            return;
        }
        let sa = color[3] as f32 / 255.0;
        let da = (bg[3] as f32 / 255.0) * (1.0 - sa);
        let oa = sa + da;
        if oa > 0.0 {
            let r = ((color[0] as f32 * sa + bg[0] as f32 * da) / oa) as u8;
            let g = ((color[1] as f32 * sa + bg[1] as f32 * da) / oa) as u8;
            let b = ((color[2] as f32 * sa + bg[2] as f32 * da) / oa) as u8;
            let a = (oa * 255.0).clamp(0.0, 255.0) as u8;
            self.set_pixel(x, y, [r, g, b, a]);
        }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(TRANSPARENT);
    }

    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for px in &self.pixels {
            out.extend_from_slice(px);
        }
        out
    }

    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut x = x0;
        let mut y = y0;
        loop {
            self.set_pixel(x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    pub fn draw_thick_line(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        thickness: i32,
        color: Rgba,
    ) {
        if thickness <= 1 {
            self.draw_line(x0, y0, x1, y1, color);
            return;
        }
        let mut stamp_offsets = Vec::new();
        if thickness % 2 == 1 {
            let k = thickness / 2;
            let r2 = (k as f32 + 0.5).powi(2);
            for dy in -k..=k {
                for dx in -k..=k {
                    if ((dx * dx + dy * dy) as f32) <= r2 {
                        stamp_offsets.push((dx, dy));
                    }
                }
            }
        } else {
            let k = thickness / 2;
            let r2 = (k as f32 + 0.05).powi(2);
            for dy in (-k + 1)..=k {
                for dx in (-k + 1)..=k {
                    let d2 = (dx as f32 - 0.5).powi(2) + (dy as f32 - 0.5).powi(2);
                    if d2 <= r2 {
                        stamp_offsets.push((dx, dy));
                    }
                }
            }
        }

        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut x = x0;
        let mut y = y0;
        loop {
            for (ox, oy) in &stamp_offsets {
                self.set_pixel(x + ox, y + oy, color);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    pub fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba, fill: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x_end = (x + w).min(self.width as i32);
        let y_end = (y + h).min(self.height as i32);
        if fill {
            for py in y.max(0)..y_end {
                for px in x.max(0)..x_end {
                    self.set_pixel(px, py, color);
                }
            }
        } else {
            for px in x.max(0)..x_end {
                self.set_pixel(px, y, color);
                self.set_pixel(px, y + h - 1, color);
            }
            for py in y.max(0)..y_end {
                self.set_pixel(x, py, color);
                self.set_pixel(x + w - 1, py, color);
            }
        }
    }

    pub fn draw_circle(&mut self, cx: i32, cy: i32, radius: i32, color: Rgba, fill: bool) {
        if radius < 0 {
            return;
        }
        if radius == 0 {
            self.set_pixel(cx, cy, color);
            return;
        }
        let mut f = 1 - radius;
        let mut ddf_x = 1;
        let mut ddf_y = -2 * radius;
        let mut x = 0;
        let mut y = radius;
        let mut points = HashSet::new();

        let mut add_sym = |px: i32, py: i32| {
            if fill {
                for cur_x in (cx - px)..=(cx + px) {
                    points.insert((cur_x, cy + py));
                    points.insert((cur_x, cy - py));
                }
                for cur_x in (cx - py)..=(cx + py) {
                    points.insert((cur_x, cy + px));
                    points.insert((cur_x, cy - px));
                }
            } else {
                points.insert((cx + px, cy + py));
                points.insert((cx - px, cy + py));
                points.insert((cx + px, cy - py));
                points.insert((cx - px, cy - py));
                points.insert((cx + py, cy + px));
                points.insert((cx - py, cy + px));
                points.insert((cx + py, cy - px));
                points.insert((cx - py, cy - px));
            }
        };

        add_sym(x, y);
        while x < y {
            if f >= 0 {
                y -= 1;
                ddf_y += 2;
                f += ddf_y;
            }
            x += 1;
            ddf_x += 2;
            f += ddf_x;
            add_sym(x, y);
        }

        for (px, py) in points {
            self.set_pixel(px, py, color);
        }
    }

    pub fn draw_ellipse(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, color: Rgba, fill: bool) {
        if rx <= 0 || ry <= 0 {
            return;
        }
        let rx2 = (rx * rx) as f32;
        let ry2 = (ry * ry) as f32;
        for y in -ry..=ry {
            for x in -rx..=rx {
                let val = ((x * x) as f32) / rx2 + ((y * y) as f32) / ry2;
                if fill {
                    if val <= 1.0 {
                        self.set_pixel(cx + x, cy + y, color);
                    }
                } else if (0.75..=1.25).contains(&val) {
                    self.set_pixel(cx + x, cy + y, color);
                }
            }
        }
    }

    pub fn draw_polygon(
        &mut self,
        points: &[(i32, i32)],
        fill_color: Option<Rgba>,
        outline_color: Option<Rgba>,
    ) {
        if points.len() < 3 {
            return;
        }
        if let Some(fill) = fill_color {
            let min_y = points
                .iter()
                .map(|p| p.1)
                .min()
                .unwrap_or(0)
                .max(0);
            let max_y = points
                .iter()
                .map(|p| p.1)
                .max()
                .unwrap_or(0)
                .min(self.height as i32 - 1);
            let n = points.len();
            for y in min_y..=max_y {
                let mut nodes = Vec::new();
                for i in 0..n {
                    let p1 = points[i];
                    let p2 = points[(i + 1) % n];
                    let y1 = p1.1;
                    let y2 = p2.1;
                    let x1 = p1.0;
                    let x2 = p2.0;
                    if (y1 <= y && y < y2) || (y2 <= y && y < y1) {
                        let xi = x1 as f32 + ((y - y1) as f32) * ((x2 - x1) as f32) / ((y2 - y1) as f32);
                        nodes.push(xi);
                    }
                }
                nodes.sort_by(|a, b| a.total_cmp(b));
                for pair in nodes.as_chunks::<2>().0 {
                    let x_start = (pair[0].round() as i32).max(0);
                    let x_end = (pair[1].round() as i32).min(self.width as i32 - 1);
                    for x in x_start..=x_end {
                        self.set_pixel(x, y, fill);
                    }
                }
            }
        }
        if let Some(outline) = outline_color {
            let n = points.len();
            for i in 0..n {
                let p1 = points[i];
                let p2 = points[(i + 1) % n];
                self.draw_line(p1.0, p1.1, p2.0, p2.1, outline);
            }
        }
    }

    pub fn draw_shaded_sphere(
        &mut self,
        cx: i32,
        cy: i32,
        radius: i32,
        ramp: &[Rgba],
        light_dir: (f32, f32),
    ) {
        if ramp.is_empty() || radius <= 0 {
            return;
        }
        let (lx, ly, lz) = normalize_light(light_dir);
        let r2 = radius * radius;
        let num_steps = ramp.len();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let dist2 = dx * dx + dy * dy;
                if dist2 <= r2 {
                    let dz = ((r2 - dist2) as f32).sqrt();
                    let nx = dx as f32 / radius as f32;
                    let ny = dy as f32 / radius as f32;
                    let nz = dz / radius as f32;
                    let dot = nx * lx + ny * ly + nz * lz;
                    let norm_dot = ((dot + 0.2) / 1.2).clamp(0.0, 1.0);
                    let idx = ((norm_dot * num_steps as f32) as usize).min(num_steps - 1);
                    self.set_pixel(cx + dx, cy + dy, ramp[idx]);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_shaded_cylinder(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: &[Rgba],
        vertical: bool,
        light_dir: (f32, f32),
    ) {
        if ramp.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        let (lx, ly, lz) = normalize_light(light_dir);
        let num_steps = ramp.len();
        if vertical {
            for cx in 0..w {
                let u = if w > 1 {
                    -1.0 + 2.0 * (cx as f32) / ((w - 1) as f32)
                } else {
                    0.0
                };
                let nx = u;
                let nz = (1.0 - u * u).max(0.0).sqrt();
                let dot = nx * lx + nz * lz;
                let norm_dot = ((dot + 0.2) / 1.2).clamp(0.0, 1.0);
                let idx = ((norm_dot * num_steps as f32) as usize).min(num_steps - 1);
                let col = ramp[idx];
                for cy in 0..h {
                    self.set_pixel(x + cx, y + cy, col);
                }
            }
        } else {
            for cy in 0..h {
                let v = if h > 1 {
                    -1.0 + 2.0 * (cy as f32) / ((h - 1) as f32)
                } else {
                    0.0
                };
                let ny = v;
                let nz = (1.0 - v * v).max(0.0).sqrt();
                let dot = ny * ly + nz * lz;
                let norm_dot = ((dot + 0.2) / 1.2).clamp(0.0, 1.0);
                let idx = ((norm_dot * num_steps as f32) as usize).min(num_steps - 1);
                let col = ramp[idx];
                for cx in 0..w {
                    self.set_pixel(x + cx, y + cy, col);
                }
            }
        }
    }

    pub fn flood_fill(&mut self, x: i32, y: i32, color: Rgba) {
        if !self.in_bounds(x, y) {
            return;
        }
        let target = self.get_pixel(x, y);
        if target == color {
            return;
        }
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back((x, y));
        visited.insert((x, y));
        while let Some((cx, cy)) = queue.pop_front() {
            if self.get_pixel(cx, cy) != target {
                continue;
            }
            self.set_pixel(cx, cy, color);
            for (nx, ny) in [(cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)] {
                if self.in_bounds(nx, ny)
                    && !visited.contains(&(nx, ny))
                    && self.get_pixel(nx, ny) == target
                {
                    visited.insert((nx, ny));
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    pub fn mirror_horizontal(&mut self, from_left: bool) {
        let w = self.width as i32;
        let mid = w / 2;
        for y in 0..self.height as i32 {
            for x in 0..mid {
                let opposite_x = w - 1 - x;
                if from_left {
                    let col = self.get_pixel(x, y);
                    self.set_pixel(opposite_x, y, col);
                } else {
                    let col = self.get_pixel(opposite_x, y);
                    self.set_pixel(x, y, col);
                }
            }
        }
    }

    pub fn mirror_vertical(&mut self, from_top: bool) {
        let h = self.height as i32;
        let mid = h / 2;
        for y in 0..mid {
            let opposite_y = h - 1 - y;
            for x in 0..self.width as i32 {
                if from_top {
                    let col = self.get_pixel(x, y);
                    self.set_pixel(x, opposite_y, col);
                } else {
                    let col = self.get_pixel(x, opposite_y);
                    self.set_pixel(x, y, col);
                }
            }
        }
    }

    pub fn auto_outline(&self, color: Rgba, diagonal: bool) -> Self {
        let mut result = self.clone();
        let ortho = [(0, 1), (0, -1), (1, 0), (-1, 0)];
        let diag = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if self.get_pixel(x, y)[3] > 0 {
                    continue;
                }
                let mut has_neighbor = false;
                for (dx, dy) in ortho {
                    let nx = x + dx;
                    let ny = y + dy;
                    if self.in_bounds(nx, ny) && self.get_pixel(nx, ny)[3] > 0 {
                        has_neighbor = true;
                        break;
                    }
                }
                if !has_neighbor && diagonal {
                    for (dx, dy) in diag {
                        let nx = x + dx;
                        let ny = y + dy;
                        if self.in_bounds(nx, ny) && self.get_pixel(nx, ny)[3] > 0 {
                            has_neighbor = true;
                            break;
                        }
                    }
                }
                if has_neighbor {
                    result.set_pixel(x, y, color);
                }
            }
        }
        result
    }

    pub fn auto_shadow(&self, dx: i32, dy: i32, shadow_color: Rgba) -> Self {
        let mut result = Self {
            width: self.width,
            height: self.height,
            pixels: vec![TRANSPARENT; self.pixels.len()],
        };
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if self.get_pixel(x, y)[3] > 0 {
                    result.set_pixel(x + dx, y + dy, shadow_color);
                }
            }
        }
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let px = self.get_pixel(x, y);
                if px[3] > 0 {
                    result.set_pixel(x, y, px);
                }
            }
        }
        result
    }

    pub fn palette_swap(&self, swaps: &[(Rgba, Rgba)]) -> Self {
        let mut result = self.clone();
        for px in &mut result.pixels {
            for (src, dst) in swaps {
                if px == src {
                    *px = *dst;
                    break;
                }
            }
        }
        result
    }

    pub fn shift(&self, dx: i32, dy: i32) -> Self {
        let mut out = Self {
            width: self.width,
            height: self.height,
            pixels: vec![TRANSPARENT; self.pixels.len()],
        };
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let px = self.get_pixel(x, y);
                if px[3] > 0 {
                    out.set_pixel(x + dx, y + dy, px);
                }
            }
        }
        out
    }

    pub fn selective_outline(
        &self,
        darken: f32,
        hue_shift_deg: f32,
        diagonal: bool,
        palette: Option<&Palette>,
    ) -> Self {
        let mut result = self.clone();
        let ortho = [(0, 1), (0, -1), (1, 0), (-1, 0)];
        let diag = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if self.get_pixel(x, y)[3] > 0 {
                    continue;
                }
                let mut sum_r = 0u32;
                let mut sum_g = 0u32;
                let mut sum_b = 0u32;
                let mut count = 0u32;
                for (dx, dy) in ortho {
                    let nx = x + dx;
                    let ny = y + dy;
                    let p = self.get_pixel(nx, ny);
                    if p[3] > 0 {
                        sum_r += p[0] as u32;
                        sum_g += p[1] as u32;
                        sum_b += p[2] as u32;
                        count += 1;
                    }
                }
                if count == 0 && diagonal {
                    for (dx, dy) in diag {
                        let nx = x + dx;
                        let ny = y + dy;
                        let p = self.get_pixel(nx, ny);
                        if p[3] > 0 {
                            sum_r += p[0] as u32;
                            sum_g += p[1] as u32;
                            sum_b += p[2] as u32;
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    continue;
                }
                let denom = count.max(1);
                let avg = [
                    (sum_r / denom) as u8,
                    (sum_g / denom) as u8,
                    (sum_b / denom) as u8,
                    255,
                ];
                let mut out_col = shift_color_for_outline(avg, darken, hue_shift_deg);
                if let Some(pal) = palette {
                    out_col = pal.nearest(out_col);
                }
                result.set_pixel(x, y, out_col);
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_rect(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: i32,
        color: Rgba,
        fill: bool,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = radius.max(0).min(w / 2).min(h / 2);
        if r == 0 {
            self.draw_rect(x, y, w, h, color, fill);
            return;
        }
        let x0 = x as f32;
        let y0 = y as f32;
        let x1 = (x + w - 1) as f32;
        let y1 = (y + h - 1) as f32;
        let rf = r as f32;

        let dist_to_rounded = |px: f32, py: f32| -> f32 {
            let cx = px.clamp(x0 + rf, x1 - rf);
            let cy = py.clamp(y0 + rf, y1 - rf);
            let dx = px - cx;
            let dy = py - cy;
            (dx * dx + dy * dy).sqrt() - rf
        };

        for py in y.max(0)..(y + h).min(self.height as i32) {
            for px in x.max(0)..(x + w).min(self.width as i32) {
                let d = dist_to_rounded(px as f32, py as f32);
                if fill {
                    if d <= 0.35 {
                        self.set_pixel(px, py, color);
                    }
                } else if d <= 0.35 && d > -1.0 {
                    self.set_pixel(px, py, color);
                }
            }
        }
    }

    pub fn draw_capsule(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, radius: i32, color: Rgba) {
        let r = radius.max(0);
        if r == 0 {
            self.draw_line(x0, y0, x1, y1, color);
            return;
        }
        let ax = x0 as f32;
        let ay = y0 as f32;
        let bx = x1 as f32;
        let by = y1 as f32;
        let abx = bx - ax;
        let aby = by - ay;
        let len2 = abx * abx + aby * aby;
        let min_x = (x0.min(x1) - r - 1).max(0);
        let max_x = (x0.max(x1) + r + 1).min(self.width as i32 - 1);
        let min_y = (y0.min(y1) - r - 1).max(0);
        let max_y = (y0.max(y1) + r + 1).min(self.height as i32 - 1);
        let thresh = r as f32 + 0.35;

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let apx = px as f32 - ax;
                let apy = py as f32 - ay;
                let t = if len2 > 1e-6 {
                    ((apx * abx + apy * aby) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = ax + abx * t;
                let cy = ay + aby * t;
                let dx = px as f32 - cx;
                let dy = py as f32 - cy;
                if (dx * dx + dy * dy).sqrt() <= thresh {
                    self.set_pixel(px, py, color);
                }
            }
        }
    }

    pub fn draw_bezier(&mut self, points: &[(f32, f32)], thickness: i32, color: Rgba) {
        if points.len() < 2 {
            return;
        }
        if points.len() == 2 {
            self.draw_thick_line(
                points[0].0.round() as i32,
                points[0].1.round() as i32,
                points[1].0.round() as i32,
                points[1].1.round() as i32,
                thickness,
                color,
            );
            return;
        }
        let eval = |t: f32| -> (f32, f32) {
            if points.len() == 3 {
                let u = 1.0 - t;
                let w0 = u * u;
                let w1 = 2.0 * u * t;
                let w2 = t * t;
                (
                    w0 * points[0].0 + w1 * points[1].0 + w2 * points[2].0,
                    w0 * points[0].1 + w1 * points[1].1 + w2 * points[2].1,
                )
            } else {
                let u = 1.0 - t;
                let w0 = u * u * u;
                let w1 = 3.0 * u * u * t;
                let w2 = 3.0 * u * t * t;
                let w3 = t * t * t;
                (
                    w0 * points[0].0 + w1 * points[1].0 + w2 * points[2].0 + w3 * points[3].0,
                    w0 * points[0].1 + w1 * points[1].1 + w2 * points[2].1 + w3 * points[3].1,
                )
            }
        };

        let mut approx_len = 0.0_f32;
        for w in points.windows(2) {
            let dx = w[1].0 - w[0].0;
            let dy = w[1].1 - w[0].1;
            approx_len += (dx * dx + dy * dy).sqrt();
        }
        let steps = ((approx_len * 2.0).ceil() as usize).clamp(12, 512);
        let mut prev = eval(0.0);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let cur = eval(t);
            self.draw_thick_line(
                prev.0.round() as i32,
                prev.1.round() as i32,
                cur.0.round() as i32,
                cur.1.round() as i32,
                thickness,
                color,
            );
            prev = cur;
        }
    }

    pub fn draw_shaded_ellipse(
        &mut self,
        cx: i32,
        cy: i32,
        rx: i32,
        ry: i32,
        ramp: &[Rgba],
        light_dir: (f32, f32),
    ) {
        if ramp.is_empty() || rx <= 0 || ry <= 0 {
            return;
        }
        let (lx, ly, lz) = normalize_light(light_dir);
        let num_steps = ramp.len();
        let rx_f = rx as f32;
        let ry_f = ry as f32;
        for dy in -ry..=ry {
            for dx in -rx..=rx {
                let nx = dx as f32 / rx_f;
                let ny = dy as f32 / ry_f;
                let r2 = nx * nx + ny * ny;
                if r2 <= 1.0 {
                    let nz = (1.0 - r2).max(0.0).sqrt();
                    let dot = nx * lx + ny * ly + nz * lz;
                    let norm_dot = ((dot + 0.2) / 1.2).clamp(0.0, 1.0);
                    let idx = ((norm_dot * num_steps as f32) as usize).min(num_steps - 1);
                    self.set_pixel(cx + dx, cy + dy, ramp[idx]);
                }
            }
        }
    }

    pub fn draw_shaded_polygon(
        &mut self,
        points: &[(i32, i32)],
        ramp: &[Rgba],
        light_dir: (f32, f32),
        bevel: f32,
    ) {
        if points.len() < 3 || ramp.is_empty() {
            return;
        }
        let (lx, ly, lz) = normalize_light(light_dir);
        let min_y = points.iter().map(|p| p.1).min().unwrap_or(0).max(0);
        let max_y = points
            .iter()
            .map(|p| p.1)
            .max()
            .unwrap_or(0)
            .min(self.height as i32 - 1);
        let min_x = points.iter().map(|p| p.0).min().unwrap_or(0) as f32;
        let max_x = points.iter().map(|p| p.0).max().unwrap_or(0) as f32;
        let span = ((max_x - min_x).max((max_y - min_y) as f32)).max(1.0);
        let bevel_dist = (bevel.clamp(0.05, 1.0) * span * 0.4).max(1.5);
        let num_steps = ramp.len();
        let n = points.len();

        for y in min_y..=max_y {
            let mut nodes = Vec::new();
            for i in 0..n {
                let p1 = points[i];
                let p2 = points[(i + 1) % n];
                if (p1.1 <= y && y < p2.1) || (p2.1 <= y && y < p1.1) {
                    let xi = p1.0 as f32
                        + ((y - p1.1) as f32) * ((p2.0 - p1.0) as f32) / ((p2.1 - p1.1) as f32);
                    nodes.push(xi);
                }
            }
            nodes.sort_by(|a, b| a.total_cmp(b));
            for pair in nodes.as_chunks::<2>().0 {
                let x_start = (pair[0].round() as i32).max(0);
                let x_end = (pair[1].round() as i32).min(self.width as i32 - 1);
                for x in x_start..=x_end {
                    let px = x as f32;
                    let py = y as f32;
                    let mut best_d2 = f32::MAX;
                    let mut best_nx = 0.0_f32;
                    let mut best_ny = 0.0_f32;
                    for i in 0..n {
                        let a = points[i];
                        let b = points[(i + 1) % n];
                        let ax = a.0 as f32;
                        let ay = a.1 as f32;
                        let bx = b.0 as f32;
                        let by = b.1 as f32;
                        let abx = bx - ax;
                        let aby = by - ay;
                        let len2 = abx * abx + aby * aby;
                        let t = if len2 > 1e-6 {
                            (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let cx = ax + abx * t;
                        let cy = ay + aby * t;
                        let dx = cx - px;
                        let dy = cy - py;
                        let d2 = dx * dx + dy * dy;
                        if d2 < best_d2 {
                            best_d2 = d2;
                            let d = d2.sqrt();
                            if d > 1e-4 {
                                best_nx = dx / d;
                                best_ny = dy / d;
                            }
                        }
                    }
                    let dist = best_d2.sqrt();
                    let edge_factor = (1.0 - (dist / bevel_dist).clamp(0.0, 1.0)).powf(0.8);
                    let nx = best_nx * edge_factor;
                    let ny = best_ny * edge_factor;
                    let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();
                    let dot = nx * lx + ny * ly + nz * lz;
                    let norm_dot = ((dot + 0.15) / 1.15).clamp(0.0, 1.0);
                    let idx = ((norm_dot * num_steps as f32) as usize).min(num_steps - 1);
                    self.set_pixel(x, y, ramp[idx]);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_dither_gradient(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: &[Rgba],
        pattern: DitherPattern,
        vertical: bool,
    ) {
        if w <= 0 || h <= 0 || ramp.is_empty() {
            return;
        }
        let bayer4: [[f32; 4]; 4] = [
            [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
            [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
            [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
            [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
        ];
        let bayer2: [[f32; 2]; 2] = [[0.0 / 4.0, 2.0 / 4.0], [3.0 / 4.0, 1.0 / 4.0]];
        let steps = ramp.len();
        let x_end = (x + w).min(self.width as i32);
        let y_end = (y + h).min(self.height as i32);

        for py in y.max(0)..y_end {
            for px in x.max(0)..x_end {
                let u = if vertical {
                    if h > 1 {
                        (py - y) as f32 / (h - 1) as f32
                    } else {
                        0.0
                    }
                } else if w > 1 {
                    (px - x) as f32 / (w - 1) as f32
                } else {
                    0.0
                };
                if steps == 1 {
                    self.set_pixel(px, py, ramp[0]);
                    continue;
                }
                let scaled = u.clamp(0.0, 1.0) * (steps - 1) as f32;
                let base_idx = (scaled.floor() as usize).min(steps - 1);
                let frac = scaled - base_idx as f32;
                let threshold = match pattern {
                    DitherPattern::Bayer2x2 => {
                        bayer2[(py.rem_euclid(2)) as usize][(px.rem_euclid(2)) as usize]
                    }
                    DitherPattern::Bayer4x4 => {
                        bayer4[(py.rem_euclid(4)) as usize][(px.rem_euclid(4)) as usize]
                    }
                    DitherPattern::Checker => {
                        if (px + py).rem_euclid(2) == 0 {
                            0.25
                        } else {
                            0.75
                        }
                    }
                    DitherPattern::Horizontal => {
                        if py.rem_euclid(2) == 0 {
                            0.25
                        } else {
                            0.75
                        }
                    }
                    DitherPattern::Vertical => {
                        if px.rem_euclid(2) == 0 {
                            0.25
                        } else {
                            0.75
                        }
                    }
                };
                let idx = if frac > threshold && base_idx + 1 < steps {
                    base_idx + 1
                } else {
                    base_idx
                };
                self.set_pixel(px, py, ramp[idx]);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_noise_texture(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        ramp: &[Rgba],
        style: TextureStyle,
        seed: u64,
        scale: f32,
    ) {
        if w <= 0 || h <= 0 || ramp.is_empty() {
            return;
        }
        let steps = ramp.len();
        let sc = scale.max(0.25);
        let x_end = (x + w).min(self.width as i32);
        let y_end = (y + h).min(self.height as i32);

        for py in y.max(0)..y_end {
            for px in x.max(0)..x_end {
                let lx = px - x;
                let ly = py - y;
                let v = match style {
                    TextureStyle::Stone => {
                        let n1 = value_noise_2d(lx as f32 / (4.0 * sc), ly as f32 / (4.0 * sc), seed);
                        let n2 = value_noise_2d(lx as f32 / (2.0 * sc), ly as f32 / (2.0 * sc), seed ^ 0x517C);
                        (n1 * 0.65 + n2 * 0.35).clamp(0.0, 1.0)
                    }
                    TextureStyle::Grass => {
                        let blade = value_noise_2d(lx as f32 / (1.5 * sc), ly as f32 / (4.5 * sc), seed);
                        let tuft = hash_2d(lx, ly, seed) * 0.25;
                        (blade * 0.75 + tuft).clamp(0.0, 1.0)
                    }
                    TextureStyle::Brick => {
                        let bh = (4.0 * sc).round().max(3.0) as i32;
                        let bw = (8.0 * sc).round().max(4.0) as i32;
                        let row = ly.div_euclid(bh);
                        let offset = if row.rem_euclid(2) == 1 { bw / 2 } else { 0 };
                        let bx = (lx + offset).rem_euclid(bw);
                        let by = ly.rem_euclid(bh);
                        if bx == 0 || by == 0 {
                            0.08
                        } else {
                            let grain = value_noise_2d(lx as f32 / (2.5 * sc), ly as f32 / (2.5 * sc), seed);
                            (0.35 + grain * 0.65).clamp(0.0, 1.0)
                        }
                    }
                    TextureStyle::Wood => {
                        let grain = value_noise_2d(lx as f32 / (8.0 * sc), ly as f32 / (1.5 * sc), seed);
                        let streak = ((ly as f32 * 0.6 / sc + grain * 2.5).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                        (grain * 0.5 + streak * 0.5).clamp(0.0, 1.0)
                    }
                    TextureStyle::Metal => {
                        let diag = ((lx + ly) as f32 / (6.0 * sc)).sin() * 0.25 + 0.5;
                        let fine = value_noise_2d(lx as f32 / (1.5 * sc), ly as f32 / (3.0 * sc), seed);
                        (diag * 0.55 + fine * 0.45).clamp(0.0, 1.0)
                    }
                    TextureStyle::Speckle => hash_2d(lx, ly, seed),
                };
                let idx = ((v * steps as f32) as usize).min(steps - 1);
                self.set_pixel(px, py, ramp[idx]);
            }
        }
    }

    pub fn upscale_nearest(&self, scale: u32) -> Result<Self, PixelError> {
        if scale <= 1 {
            return Ok(self.clone());
        }
        let new_w = self
            .width
            .checked_mul(scale)
            .ok_or(PixelError::InvalidDimensions {
                width: MAX_CANVAS_DIM + 1,
                height: self.height,
            })?;
        let new_h = self
            .height
            .checked_mul(scale)
            .ok_or(PixelError::InvalidDimensions {
                width: self.width,
                height: MAX_CANVAS_DIM + 1,
            })?;
        let mut out = Self::new(new_w, new_h)?;
        for y in 0..self.height {
            for x in 0..self.width {
                let c = self.get_pixel(x as i32, y as i32);
                let bx = (x * scale) as i32;
                let by = (y * scale) as i32;
                for dy in 0..scale as i32 {
                    for dx in 0..scale as i32 {
                        out.set_pixel(bx + dx, by + dy, c);
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn blit(&mut self, src: &Canvas, dst_x: i32, dst_y: i32, blend_alpha: bool) {
        for sy in 0..src.height as i32 {
            for sx in 0..src.width as i32 {
                let src_px = src.get_pixel(sx, sy);
                if src_px[3] == 0 {
                    continue;
                }
                let tx = dst_x + sx;
                let ty = dst_y + sy;
                if !self.in_bounds(tx, ty) {
                    continue;
                }
                if !blend_alpha || src_px[3] == 255 {
                    self.set_pixel(tx, ty, src_px);
                } else {
                    let bg = self.get_pixel(tx, ty);
                    if bg[3] == 0 {
                        self.set_pixel(tx, ty, src_px);
                    } else {
                        let sa = src_px[3] as f32 / 255.0;
                        let da = (bg[3] as f32 / 255.0) * (1.0 - sa);
                        let oa = sa + da;
                        if oa > 0.0 {
                            let r = ((src_px[0] as f32 * sa + bg[0] as f32 * da) / oa) as u8;
                            let g = ((src_px[1] as f32 * sa + bg[1] as f32 * da) / oa) as u8;
                            let b = ((src_px[2] as f32 * sa + bg[2] as f32 * da) / oa) as u8;
                            let a = (oa * 255.0).clamp(0.0, 255.0) as u8;
                            self.set_pixel(tx, ty, [r, g, b, a]);
                        }
                    }
                }
            }
        }
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, PixelError> {
        let raw = self.to_rgba_bytes();
        let img = RgbaImage::from_raw(self.width, self.height, raw).ok_or(
            PixelError::InvalidDimensions {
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

    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<(), PixelError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let bytes = self.encode_png()?;
        fs::write(path, bytes)?;
        Ok(())
    }
}

pub fn pack_spritesheet(
    frames: &[Canvas],
    columns: Option<u32>,
) -> Result<(Canvas, [u32; 2]), PixelError> {
    if frames.is_empty() {
        return Err(PixelError::EmptyFrames);
    }
    let fw = frames[0].width();
    let fh = frames[0].height();
    for frame in frames {
        if frame.width() != fw || frame.height() != fh {
            return Err(PixelError::InconsistentFrameSize {
                expected: (fw, fh),
                actual: (frame.width(), frame.height()),
            });
        }
    }
    let count = frames.len() as u32;
    let cols = columns.unwrap_or(count).clamp(1, count);
    let rows = count.div_ceil(cols);
    let mut sheet = Canvas::new(fw * cols, fh * rows)?;
    for (idx, frame) in frames.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        sheet.blit(frame, (col * fw) as i32, (row * fh) as i32, false);
    }
    Ok((sheet, [cols, rows]))
}

pub fn save_spritesheet(
    frames: &[Canvas],
    path: impl AsRef<Path>,
    columns: Option<u32>,
) -> Result<([u32; 2], u32, u32), PixelError> {
    let (sheet, grid) = pack_spritesheet(frames, columns)?;
    let w = sheet.width();
    let h = sheet.height();
    sheet.save_png(path)?;
    Ok((grid, w, h))
}

fn normalize_light(light_dir: (f32, f32)) -> (f32, f32, f32) {
    let lx = light_dir.0;
    let ly = light_dir.1;
    let lz = 0.577_f32;
    let len = (lx * lx + ly * ly + lz * lz).sqrt();
    if len <= f32::EPSILON {
        (-0.577, -0.577, 0.577)
    } else {
        (lx / len, ly / len, lz / len)
    }
}

fn hash_2d(x: i32, y: i32, seed: u64) -> f32 {
    let mut z = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

fn value_noise_2d(x: f32, y: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_2d(ix, iy, seed);
    let b = hash_2d(ix + 1, iy, seed);
    let c = hash_2d(ix, iy + 1, seed);
    let d = hash_2d(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}
