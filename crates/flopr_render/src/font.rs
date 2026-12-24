use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use std::collections::HashMap;
use std::path::PathBuf;

const TOTAL_SLOTS: u32 = 165;

#[derive(Clone, Copy)]
pub struct TtfGlyph {
    pub uv: [f32; 4],
    pub offset: [f32; 2],
    pub size: [f32; 2],
    pub advance: f32,
}

pub struct PositionedGlyph {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub uv: [f32; 4],
}

pub struct TtfFontAtlas {
    font: FontArc,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    glyphs: HashMap<(char, u16), TtfGlyph>,
    pub dirty: bool,
    pub needs_full_upload: bool,
    needs_reset: bool,
    dirty_rects: Vec<[u32; 4]>,
}

impl TtfFontAtlas {
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let font = FontArc::try_from_vec(bytes).ok()?;
        let width = 512u32;
        let height = 512u32;
        Some(Self {
            font,
            width,
            height,
            pixels: vec![0u8; (width * height * 4) as usize],
            cursor_x: 1,
            cursor_y: 1,
            row_h: 0,
            glyphs: HashMap::new(),
            dirty: true,
            needs_full_upload: true,
            needs_reset: false,
            dirty_rects: Vec::new(),
        })
    }

    pub fn begin_frame(&mut self) {
        if self.needs_reset {
            self.pixels.fill(0);
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.row_h = 0;
            self.glyphs.clear();
            self.needs_reset = false;
            self.dirty = true;
            self.needs_full_upload = true;
            self.dirty_rects.clear();
        }
    }

    pub fn take_dirty_rects(&mut self) -> Vec<[u32; 4]> {
        std::mem::take(&mut self.dirty_rects)
    }

    pub fn extract_subrect_rgba(&self, x: u32, y: u32, w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        let row_bytes = (w * 4) as usize;
        let atlas_stride = (self.width * 4) as usize;
        for row in 0..h {
            let start = ((y + row) as usize) * atlas_stride + (x as usize) * 4;
            let end = start + row_bytes;
            if end <= self.pixels.len() {
                out.extend_from_slice(&self.pixels[start..end]);
            } else {
                out.resize(out.len() + row_bytes, 0);
            }
        }
        out
    }

    #[cfg(target_arch = "wasm32")]
    pub fn load_system_default() -> Option<Self> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_system_default() -> Option<Self> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(win) = std::env::var_os("WINDIR") {
            let dir = PathBuf::from(win).join("Fonts");
            candidates.push(dir.join("segoeui.ttf"));
            candidates.push(dir.join("arial.ttf"));
        }
        candidates.push(PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"));
        candidates.push(PathBuf::from("/system/fonts/Roboto-Regular.ttf"));
        candidates.push(PathBuf::from("/system/fonts/NotoSans-Regular.ttf"));
        candidates.push(PathBuf::from("/system/fonts/DroidSans.ttf"));
        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path)
                && let Some(atlas) = Self::from_bytes(bytes)
            {
                return Some(atlas);
            }
        }
        None
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn rgba_bytes(&self) -> &[u8] {
        &self.pixels
    }

    fn grow_atlas(&mut self) -> bool {
        let new_w = (self.width * 2).min(2048);
        let new_h = (self.height * 2).min(2048);
        if new_w == self.width && new_h == self.height {
            self.needs_reset = true;
            return false;
        }
        let mut new_pixels = vec![0u8; (new_w * new_h * 4) as usize];
        for row in 0..self.height {
            let src_start = (row * self.width * 4) as usize;
            let src_end = src_start + (self.width * 4) as usize;
            let dst_start = (row * new_w * 4) as usize;
            let dst_end = dst_start + (self.width * 4) as usize;
            new_pixels[dst_start..dst_end].copy_from_slice(&self.pixels[src_start..src_end]);
        }
        let sx = self.width as f32 / new_w as f32;
        let sy = self.height as f32 / new_h as f32;
        for g in self.glyphs.values_mut() {
            g.uv[0] *= sx;
            g.uv[2] *= sx;
            g.uv[1] *= sy;
            g.uv[3] *= sy;
        }
        self.width = new_w;
        self.height = new_h;
        self.pixels = new_pixels;
        self.dirty = true;
        self.needs_full_upload = true;
        self.dirty_rects.clear();
        true
    }

    pub fn ensure_glyph(&mut self, ch: char, px_size: f32) -> TtfGlyph {
        let qpx = px_size.round().clamp(8.0, 128.0) as u16;
        if let Some(&g) = self.glyphs.get(&(ch, qpx)) {
            return g;
        }
        let scale = PxScale::from(qpx as f32);
        let scaled = self.font.as_scaled(scale);
        let gid = scaled.glyph_id(ch);
        let advance = scaled.h_advance(gid);
        let positioned = gid.with_scale_and_position(scale, point(0.0, 0.0));
        let Some(outlined) = self.font.outline_glyph(positioned) else {
            let g = TtfGlyph {
                uv: [0.0; 4],
                offset: [0.0; 2],
                size: [0.0; 2],
                advance,
            };
            self.glyphs.insert((ch, qpx), g);
            return g;
        };
        let bounds = outlined.px_bounds();
        let gw = (bounds.width().ceil() as u32).max(1);
        let gh = (bounds.height().ceil() as u32).max(1);

        if self.cursor_x + gw + 1 >= self.width {
            self.cursor_x = 1;
            self.cursor_y += self.row_h + 1;
            self.row_h = 0;
        }
        while self.cursor_y + gh + 1 >= self.height {
            if !self.grow_atlas() {
                return TtfGlyph {
                    uv: [0.0; 4],
                    offset: [0.0; 2],
                    size: [0.0; 2],
                    advance,
                };
            }
        }
        if self.cursor_x + gw + 1 >= self.width {
            self.cursor_x = 1;
            self.cursor_y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.cursor_y + gh + 1 >= self.height {
            self.needs_reset = true;
            return TtfGlyph {
                uv: [0.0; 4],
                offset: [0.0; 2],
                size: [0.0; 2],
                advance,
            };
        }

        let ox = self.cursor_x;
        let oy = self.cursor_y;
        let w = self.width;
        let h = self.height;
        outlined.draw(|gx, gy, cov| {
            let px = ox + gx;
            let py = oy + gy;
            if px < w && py < h {
                let off = ((py * w + px) * 4) as usize;
                let a = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                self.pixels[off] = 255;
                self.pixels[off + 1] = 255;
                self.pixels[off + 2] = 255;
                self.pixels[off + 3] = a;
            }
        });

        let glyph = TtfGlyph {
            uv: [
                ox as f32 / w as f32,
                oy as f32 / h as f32,
                (ox + gw) as f32 / w as f32,
                (oy + gh) as f32 / h as f32,
            ],
            offset: [bounds.min.x, bounds.min.y],
            size: [gw as f32, gh as f32],
            advance,
        };
        self.cursor_x += gw + 1;
        self.row_h = self.row_h.max(gh);
        self.glyphs.insert((ch, qpx), glyph);
        self.dirty = true;
        if !self.needs_full_upload {
            self.dirty_rects.push([ox, oy, gw, gh]);
        }
        glyph
    }

    pub fn digit_advance(&mut self, px_size: f32) -> f32 {
        let qpx = px_size.round().clamp(8.0, 128.0);
        let scaled = self.font.as_scaled(PxScale::from(qpx));
        let mut max_adv = 0.0f32;
        for ch in '0'..='9' {
            let gid = scaled.glyph_id(ch);
            max_adv = max_adv.max(scaled.h_advance(gid));
        }
        max_adv
    }

    pub fn measure_text(&mut self, text: &str, px_size: f32) -> [f32; 2] {
        self.measure_text_styled(text, px_size, 0.0, false)
    }

    pub fn measure_text_styled(
        &mut self,
        text: &str,
        px_size: f32,
        letter_spacing: f32,
        tabular_nums: bool,
    ) -> [f32; 2] {
        let qpx = px_size.round().clamp(8.0, 128.0);
        let tab_adv = tabular_nums.then(|| self.digit_advance(qpx));
        let scaled = self.font.as_scaled(PxScale::from(qpx));
        let line_h = (scaled.ascent() - scaled.descent() + scaled.line_gap()).max(qpx);
        let mut max_w = 0.0f32;
        let mut cur_w = 0.0f32;
        let mut count = 0usize;
        let mut lines = 1u32;
        for ch in text.chars() {
            if ch == '\n' {
                if count > 1 {
                    cur_w += letter_spacing * (count - 1) as f32;
                }
                max_w = max_w.max(cur_w);
                cur_w = 0.0;
                count = 0;
                lines += 1;
            } else {
                let g = self.ensure_glyph(ch, qpx);
                cur_w += if ch.is_ascii_digit() {
                    tab_adv.unwrap_or(g.advance)
                } else {
                    g.advance
                };
                count += 1;
            }
        }
        if count > 1 {
            cur_w += letter_spacing * (count - 1) as f32;
        }
        max_w = max_w.max(cur_w);
        [max_w, lines as f32 * line_h]
    }

    #[allow(dead_code)]
    pub fn layout_text(&mut self, text: &str, px_size: f32, x: f32, y: f32) -> Vec<PositionedGlyph> {
        self.layout_text_aligned(
            text,
            px_size,
            x,
            y,
            0.0,
            flopr_core::UiTextAlign::Left,
            false,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn layout_text_aligned(
        &mut self,
        text: &str,
        px_size: f32,
        x: f32,
        y: f32,
        max_width: f32,
        align: flopr_core::UiTextAlign,
        wrap: bool,
        visible_chars: Option<u32>,
    ) -> Vec<PositionedGlyph> {
        self.layout_text_styled(
            text,
            px_size,
            x,
            y,
            max_width,
            align,
            wrap,
            visible_chars,
            0.0,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn layout_text_styled(
        &mut self,
        text: &str,
        px_size: f32,
        x: f32,
        y: f32,
        max_width: f32,
        align: flopr_core::UiTextAlign,
        wrap: bool,
        visible_chars: Option<u32>,
        letter_spacing: f32,
        tabular_nums: bool,
    ) -> Vec<PositionedGlyph> {
        let qpx = px_size.round().clamp(8.0, 128.0);
        let tab_adv = tabular_nums.then(|| self.digit_advance(qpx));
        let (ascent, line_h) = {
            let scaled = self.font.as_scaled(PxScale::from(qpx));
            let asc = scaled.ascent();
            let lh = (asc - scaled.descent() + scaled.line_gap()).max(qpx);
            (asc, lh)
        };
        let space_adv = self.ensure_glyph(' ', qpx).advance;
        let char_adv = |atlas: &mut Self, ch: char| -> f32 {
            let raw = atlas.ensure_glyph(ch, qpx).advance;
            if ch.is_ascii_digit() {
                tab_adv.unwrap_or(raw)
            } else {
                raw
            }
        };
        let str_width = |atlas: &mut Self, s: &str| -> f32 {
            let mut w = 0.0f32;
            let mut n = 0usize;
            for ch in s.chars() {
                w += char_adv(atlas, ch);
                n += 1;
            }
            if n > 1 {
                w += letter_spacing * (n - 1) as f32;
            }
            w
        };
        let mut lines: Vec<(String, f32)> = Vec::new();
        for paragraph in text.split('\n') {
            if !wrap || max_width <= 0.0 {
                let w = str_width(self, paragraph);
                lines.push((paragraph.to_string(), w));
                continue;
            }
            let mut cur_line = String::new();
            let mut cur_w = 0.0f32;
            for (word_idx, word) in paragraph.split(' ').enumerate() {
                let word_w = str_width(self, word);
                let need_space = word_idx > 0 && !cur_line.is_empty();
                let extra = if need_space {
                    letter_spacing + space_adv + letter_spacing + word_w
                } else {
                    word_w
                };
                if !cur_line.is_empty() && cur_w + extra > max_width {
                    lines.push((cur_line, cur_w));
                    cur_line = String::new();
                    cur_w = 0.0;
                }
                if word_w > max_width && cur_line.is_empty() {
                    for ch in word.chars() {
                        let cw = char_adv(self, ch);
                        let step = if cur_line.is_empty() {
                            cw
                        } else {
                            letter_spacing + cw
                        };
                        if !cur_line.is_empty() && cur_w + step > max_width {
                            lines.push((cur_line, cur_w));
                            cur_line = String::new();
                            cur_w = 0.0;
                        }
                        cur_w += if cur_line.is_empty() {
                            cw
                        } else {
                            letter_spacing + cw
                        };
                        cur_line.push(ch);
                    }
                } else {
                    if !cur_line.is_empty() {
                        cur_line.push(' ');
                        cur_w += letter_spacing + space_adv + letter_spacing;
                    }
                    cur_line.push_str(word);
                    cur_w += word_w;
                }
            }
            lines.push((cur_line, cur_w));
        }

        let mut remaining = visible_chars.map(|n| n as usize);
        let mut out = Vec::new();
        let mut baseline_y = y + ascent;
        for (line_text, line_w) in lines {
            if remaining == Some(0) {
                break;
            }
            let start_x = match align {
                flopr_core::UiTextAlign::Left => x,
                flopr_core::UiTextAlign::Center => x + (max_width - line_w) * 0.5,
                flopr_core::UiTextAlign::Right => x + (max_width - line_w),
            };
            let mut cx = start_x;
            for ch in line_text.chars() {
                if let Some(ref mut rem) = remaining {
                    if *rem == 0 {
                        break;
                    }
                    *rem -= 1;
                }
                let g = self.ensure_glyph(ch, qpx);
                let cell_adv = if ch.is_ascii_digit() {
                    tab_adv.unwrap_or(g.advance)
                } else {
                    g.advance
                };
                let digit_pad = (cell_adv - g.advance) * 0.5;
                if g.size[0] > 0.0 && g.size[1] > 0.0 {
                    out.push(PositionedGlyph {
                        x: cx + digit_pad + g.offset[0],
                        y: baseline_y + g.offset[1],
                        w: g.size[0],
                        h: g.size[1],
                        uv: g.uv,
                    });
                }
                cx += cell_adv + letter_spacing;
            }
            baseline_y += line_h;
        }
        out
    }

    #[allow(dead_code, clippy::too_many_arguments)]
    pub fn layout_rich_spans_aligned(
        &mut self,
        spans: &[flopr_core::RichTextSpan],
        px_size: f32,
        x: f32,
        y: f32,
        max_width: f32,
        align: flopr_core::UiTextAlign,
        wrap: bool,
        visible_chars: Option<u32>,
    ) -> Vec<(PositionedGlyph, [f32; 4])> {
        self.layout_rich_spans_styled(
            spans,
            px_size,
            x,
            y,
            max_width,
            align,
            wrap,
            visible_chars,
            0.0,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn layout_rich_spans_styled(
        &mut self,
        spans: &[flopr_core::RichTextSpan],
        px_size: f32,
        x: f32,
        y: f32,
        max_width: f32,
        align: flopr_core::UiTextAlign,
        wrap: bool,
        visible_chars: Option<u32>,
        letter_spacing: f32,
        tabular_nums: bool,
    ) -> Vec<(PositionedGlyph, [f32; 4])> {
        let qpx = px_size.round().clamp(8.0, 128.0);
        let tab_adv = tabular_nums.then(|| self.digit_advance(qpx));
        let (ascent, line_h) = {
            let scaled = self.font.as_scaled(PxScale::from(qpx));
            let asc = scaled.ascent();
            let lh = (asc - scaled.descent() + scaled.line_gap()).max(qpx);
            (asc, lh)
        };
        let space_adv = self.ensure_glyph(' ', qpx).advance;
        let char_adv = |atlas: &mut Self, ch: char| -> f32 {
            let raw = atlas.ensure_glyph(ch, qpx).advance;
            if ch.is_ascii_digit() {
                tab_adv.unwrap_or(raw)
            } else {
                raw
            }
        };
        let slice_width = |atlas: &mut Self, items: &[(char, [f32; 4])]| -> f32 {
            let mut w = 0.0f32;
            for &(ch, _) in items {
                w += char_adv(atlas, ch);
            }
            if items.len() > 1 {
                w += letter_spacing * (items.len() - 1) as f32;
            }
            w
        };

        let mut paragraphs: Vec<Vec<(char, [f32; 4])>> = vec![Vec::new()];
        for span in spans {
            for ch in span.text.chars() {
                if ch == '\n' {
                    paragraphs.push(Vec::new());
                } else if let Some(last) = paragraphs.last_mut() {
                    last.push((ch, span.color));
                }
            }
        }

        let mut lines: Vec<(Vec<(char, [f32; 4])>, f32)> = Vec::new();
        for para in paragraphs {
            if !wrap || max_width <= 0.0 {
                let w = slice_width(self, &para);
                lines.push((para, w));
                continue;
            }
            let mut cur_line: Vec<(char, [f32; 4])> = Vec::new();
            let mut cur_w = 0.0f32;
            for (word_idx, word) in para.split(|&(ch, _)| ch == ' ').enumerate() {
                let word_w = slice_width(self, word);
                let need_space = word_idx > 0 && !cur_line.is_empty();
                let extra = if need_space {
                    letter_spacing + space_adv + letter_spacing + word_w
                } else {
                    word_w
                };
                if !cur_line.is_empty() && cur_w + extra > max_width {
                    lines.push((cur_line, cur_w));
                    cur_line = Vec::new();
                    cur_w = 0.0;
                }
                if word_w > max_width && cur_line.is_empty() {
                    for &(ch, col) in word {
                        let cw = char_adv(self, ch);
                        let step = if cur_line.is_empty() {
                            cw
                        } else {
                            letter_spacing + cw
                        };
                        if !cur_line.is_empty() && cur_w + step > max_width {
                            lines.push((cur_line, cur_w));
                            cur_line = Vec::new();
                            cur_w = 0.0;
                        }
                        cur_w += if cur_line.is_empty() {
                            cw
                        } else {
                            letter_spacing + cw
                        };
                        cur_line.push((ch, col));
                    }
                } else {
                    if !cur_line.is_empty() {
                        cur_line.push((' ', [1.0; 4]));
                        cur_w += letter_spacing + space_adv + letter_spacing;
                    }
                    cur_line.extend_from_slice(word);
                    cur_w += word_w;
                }
            }
            lines.push((cur_line, cur_w));
        }

        let mut remaining = visible_chars.map(|n| n as usize);
        let mut out = Vec::new();
        let mut baseline_y = y + ascent;
        for (line_chars, line_w) in lines {
            if remaining == Some(0) {
                break;
            }
            let start_x = match align {
                flopr_core::UiTextAlign::Left => x,
                flopr_core::UiTextAlign::Center => x + (max_width - line_w) * 0.5,
                flopr_core::UiTextAlign::Right => x + (max_width - line_w),
            };
            let mut cx = start_x;
            for (ch, col) in line_chars {
                if let Some(ref mut rem) = remaining {
                    if *rem == 0 {
                        break;
                    }
                    *rem -= 1;
                }
                let g = self.ensure_glyph(ch, qpx);
                let cell_adv = if ch.is_ascii_digit() {
                    tab_adv.unwrap_or(g.advance)
                } else {
                    g.advance
                };
                let digit_pad = (cell_adv - g.advance) * 0.5;
                if g.size[0] > 0.0 && g.size[1] > 0.0 {
                    out.push((
                        PositionedGlyph {
                            x: cx + digit_pad + g.offset[0],
                            y: baseline_y + g.offset[1],
                            w: g.size[0],
                            h: g.size[1],
                            uv: g.uv,
                        },
                        col,
                    ));
                }
                cx += cell_adv + letter_spacing;
            }
            baseline_y += line_h;
        }
        out
    }
}

pub fn build_font_atlas_rgba() -> (u32, u32, Vec<u8>) {
    let cols = 16u32;
    let rows = 16u32;
    let width = cols * 8;
    let height = rows * 8;
    let mut pixels = vec![0u8; (width * height * 4) as usize];

    for idx in 0..TOTAL_SLOTS {
        let cx = idx % cols;
        let cy = idx / cols;
        let glyph = slot_glyph(idx);
        for (gy, row_bits) in glyph.iter().enumerate() {
            for gx in 0..8u32 {
                if (row_bits >> (7 - gx)) & 1 != 0 {
                    let px = cx * 8 + gx;
                    let py = cy * 8 + gy as u32;
                    let off = ((py * width + px) * 4) as usize;
                    pixels[off] = 255;
                    pixels[off + 1] = 255;
                    pixels[off + 2] = 255;
                    pixels[off + 3] = 255;
                }
            }
        }
    }

    (width, height, pixels)
}

pub fn char_to_slot(ch: char) -> u32 {
    if ch.is_ascii() {
        let b = ch as u8;
        if (32..=126).contains(&b) {
            return (b - 32) as u32;
        }
    } else if ('А'..='Я').contains(&ch) {
        return 95 + (ch as u32 - 'А' as u32);
    } else if ('а'..='я').contains(&ch) {
        return 127 + (ch as u32 - 'а' as u32);
    } else {
        match ch {
            'Ё' => return 159,
            'ё' => return 160,
            '«' => return 161,
            '»' => return 162,
            '№' => return 163,
            '—' | '–' => return 164,
            _ => {}
        }
    }
    (b'?' - 32) as u32
}

pub fn glyph_uv(ch: char) -> [f32; 4] {
    let idx = char_to_slot(ch);
    let cx = (idx % 16) as f32;
    let cy = (idx / 16) as f32;
    let u0 = cx * 8.0 / 128.0;
    let v0 = cy * 8.0 / 128.0;
    let u1 = (cx + 1.0) * 8.0 / 128.0;
    let v1 = (cy + 1.0) * 8.0 / 128.0;
    [u0, v0, u1, v1]
}

fn slot_glyph(slot: u32) -> [u8; 8] {
    if slot < 95 {
        return ascii_glyph((slot + 32) as u8);
    }
    if (95..=126).contains(&slot) {
        return cyrillic_upper_glyph(slot - 95);
    }
    if (127..=158).contains(&slot) {
        return cyrillic_lower_glyph(slot - 127);
    }
    match slot {
        159 => [0x6C, 0x00, 0xFE, 0xC0, 0xF8, 0xC0, 0xFE, 0x00],
        160 => [0x00, 0x6C, 0x00, 0x7C, 0xC6, 0xFE, 0xC0, 0x7C],
        161 => [0x00, 0x18, 0x36, 0x6C, 0x36, 0x18, 0x00, 0x00],
        162 => [0x00, 0x60, 0x36, 0x1B, 0x36, 0x60, 0x00, 0x00],
        163 => [0x84, 0xCC, 0xEC, 0xBC, 0x9C, 0x84, 0x00, 0x00],
        164 => [0x00, 0x00, 0x00, 0xFE, 0x00, 0x00, 0x00, 0x00],
        _ => [0x00; 8],
    }
}

fn ascii_glyph(code: u8) -> [u8; 8] {
    match code {
        b' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        b'"' => [0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'#' => [0x6C, 0xFE, 0x6C, 0x6C, 0xFE, 0x6C, 0x00, 0x00],
        b'$' => [0x18, 0x7E, 0xC0, 0x7C, 0x06, 0xFC, 0x18, 0x00],
        b'%' => [0xC6, 0xCC, 0x18, 0x30, 0x66, 0xC6, 0x00, 0x00],
        b'&' => [0x38, 0x6C, 0x38, 0x76, 0xDC, 0xCC, 0x76, 0x00],
        b'\'' => [0x18, 0x18, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        b')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        b'*' => [0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00],
        b'+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        b',' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x30],
        b'-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        b'/' => [0x06, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0x80, 0x00],
        b'0' => [0x7C, 0xC6, 0xCE, 0xD6, 0xE6, 0xC6, 0x7C, 0x00],
        b'1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'2' => [0x7C, 0xC6, 0x06, 0x1C, 0x30, 0x60, 0xFE, 0x00],
        b'3' => [0x7C, 0xC6, 0x06, 0x3C, 0x06, 0xC6, 0x7C, 0x00],
        b'4' => [0x1C, 0x3C, 0x6C, 0xCC, 0xFE, 0x0C, 0x0C, 0x00],
        b'5' => [0xFE, 0xC0, 0xFC, 0x06, 0x06, 0xC6, 0x7C, 0x00],
        b'6' => [0x3C, 0x60, 0xC0, 0xFC, 0xC6, 0xC6, 0x7C, 0x00],
        b'7' => [0xFE, 0xC6, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x00],
        b'8' => [0x7C, 0xC6, 0xC6, 0x7C, 0xC6, 0xC6, 0x7C, 0x00],
        b'9' => [0x7C, 0xC6, 0xC6, 0x7E, 0x06, 0x0C, 0x78, 0x00],
        b':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        b';' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x30, 0x00],
        b'<' => [0x0C, 0x18, 0x30, 0x60, 0x30, 0x18, 0x0C, 0x00],
        b'=' => [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00],
        b'>' => [0x30, 0x18, 0x0C, 0x06, 0x0C, 0x18, 0x30, 0x00],
        b'?' => [0x7C, 0xC6, 0x0C, 0x18, 0x18, 0x00, 0x18, 0x00],
        b'@' => [0x7C, 0xC6, 0xDE, 0xDE, 0xDC, 0xC0, 0x7E, 0x00],
        b'A' => [0x38, 0x6C, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00],
        b'B' => [0xFC, 0xC6, 0xC6, 0xFC, 0xC6, 0xC6, 0xFC, 0x00],
        b'C' => [0x7C, 0xC6, 0xC0, 0xC0, 0xC0, 0xC6, 0x7C, 0x00],
        b'D' => [0xF8, 0xCC, 0xC6, 0xC6, 0xC6, 0xCC, 0xF8, 0x00],
        b'E' => [0xFE, 0xC0, 0xC0, 0xF8, 0xC0, 0xC0, 0xFE, 0x00],
        b'F' => [0xFE, 0xC0, 0xC0, 0xF8, 0xC0, 0xC0, 0xC0, 0x00],
        b'G' => [0x7C, 0xC6, 0xC0, 0xCE, 0xC6, 0xC6, 0x7E, 0x00],
        b'H' => [0xC6, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00],
        b'I' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'J' => [0x1E, 0x06, 0x06, 0x06, 0xC6, 0xC6, 0x7C, 0x00],
        b'K' => [0xC6, 0xCC, 0xD8, 0xF0, 0xD8, 0xCC, 0xC6, 0x00],
        b'L' => [0xC0, 0xC0, 0xC0, 0xC0, 0xC0, 0xC0, 0xFE, 0x00],
        b'M' => [0xC6, 0xEE, 0xFE, 0xD6, 0xC6, 0xC6, 0xC6, 0x00],
        b'N' => [0xC6, 0xE6, 0xF6, 0xDE, 0xCE, 0xC6, 0xC6, 0x00],
        b'O' => [0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00],
        b'P' => [0xFC, 0xC6, 0xC6, 0xFC, 0xC0, 0xC0, 0xC0, 0x00],
        b'Q' => [0x7C, 0xC6, 0xC6, 0xC6, 0xD6, 0xDE, 0x7C, 0x06],
        b'R' => [0xFC, 0xC6, 0xC6, 0xFC, 0xD8, 0xCC, 0xC6, 0x00],
        b'S' => [0x7C, 0xC6, 0xC0, 0x7C, 0x06, 0xC6, 0x7C, 0x00],
        b'T' => [0xFE, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'U' => [0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00],
        b'V' => [0xC6, 0xC6, 0xC6, 0xC6, 0x6C, 0x38, 0x10, 0x00],
        b'W' => [0xC6, 0xC6, 0xC6, 0xD6, 0xFE, 0xEE, 0xC6, 0x00],
        b'X' => [0xC6, 0x6C, 0x38, 0x10, 0x38, 0x6C, 0xC6, 0x00],
        b'Y' => [0xC6, 0x6C, 0x38, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'Z' => [0xFE, 0x0C, 0x18, 0x30, 0x60, 0xC0, 0xFE, 0x00],
        b'[' => [0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00],
        b'\\' => [0xC0, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x02, 0x00],
        b']' => [0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00],
        b'^' => [0x10, 0x38, 0x6C, 0xC6, 0x00, 0x00, 0x00, 0x00],
        b'_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFE, 0x00],
        b'`' => [0x30, 0x18, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'a' => [0x00, 0x00, 0x7C, 0x06, 0x7E, 0xC6, 0x7E, 0x00],
        b'b' => [0xC0, 0xC0, 0xFC, 0xC6, 0xC6, 0xC6, 0xFC, 0x00],
        b'c' => [0x00, 0x00, 0x7C, 0xC6, 0xC0, 0xC6, 0x7C, 0x00],
        b'd' => [0x06, 0x06, 0x7E, 0xC6, 0xC6, 0xC6, 0x7E, 0x00],
        b'e' => [0x00, 0x00, 0x7C, 0xC6, 0xFE, 0xC0, 0x7C, 0x00],
        b'f' => [0x1C, 0x30, 0x7C, 0x30, 0x30, 0x30, 0x30, 0x00],
        b'g' => [0x00, 0x00, 0x7E, 0xC6, 0xC6, 0x7E, 0x06, 0x7C],
        b'h' => [0xC0, 0xC0, 0xFC, 0xC6, 0xC6, 0xC6, 0xC6, 0x00],
        b'i' => [0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'j' => [0x0C, 0x00, 0x1C, 0x0C, 0x0C, 0xCC, 0x78, 0x00],
        b'k' => [0xC0, 0xC0, 0xCC, 0xD8, 0xF0, 0xD8, 0xCC, 0x00],
        b'l' => [0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'm' => [0x00, 0x00, 0xEC, 0xFE, 0xD6, 0xC6, 0xC6, 0x00],
        b'n' => [0x00, 0x00, 0xFC, 0xC6, 0xC6, 0xC6, 0xC6, 0x00],
        b'o' => [0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0x7C, 0x00],
        b'p' => [0x00, 0x00, 0xFC, 0xC6, 0xC6, 0xFC, 0xC0, 0xC0],
        b'q' => [0x00, 0x00, 0x7E, 0xC6, 0xC6, 0x7E, 0x06, 0x06],
        b'r' => [0x00, 0x00, 0xDC, 0xE6, 0xC0, 0xC0, 0xC0, 0x00],
        b's' => [0x00, 0x00, 0x7E, 0xC0, 0x7C, 0x06, 0xFC, 0x00],
        b't' => [0x30, 0x30, 0x7C, 0x30, 0x30, 0x34, 0x18, 0x00],
        b'u' => [0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xC6, 0x7E, 0x00],
        b'v' => [0x00, 0x00, 0xC6, 0xC6, 0x6C, 0x38, 0x10, 0x00],
        b'w' => [0x00, 0x00, 0xC6, 0xC6, 0xD6, 0xFE, 0x6C, 0x00],
        b'x' => [0x00, 0x00, 0xC6, 0x6C, 0x38, 0x6C, 0xC6, 0x00],
        b'y' => [0x00, 0x00, 0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0x7C],
        b'z' => [0x00, 0x00, 0xFE, 0x0C, 0x38, 0x60, 0xFE, 0x00],
        b'{' => [0x1C, 0x30, 0x30, 0x60, 0x30, 0x30, 0x1C, 0x00],
        b'|' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'}' => [0x70, 0x18, 0x18, 0x0C, 0x18, 0x18, 0x70, 0x00],
        b'~' => [0x76, 0xDC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        _ => [0x00; 8],
    }
}

fn cyrillic_upper_glyph(index: u32) -> [u8; 8] {
    match index {
        0 => [0x38, 0x6C, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00],
        1 => [0xFE, 0xC0, 0xC0, 0xFC, 0xC6, 0xC6, 0xFC, 0x00],
        2 => [0xFC, 0xC6, 0xC6, 0xFC, 0xC6, 0xC6, 0xFC, 0x00],
        3 => [0xFE, 0xC0, 0xC0, 0xC0, 0xC0, 0xC0, 0xC0, 0x00],
        4 => [0x3C, 0x66, 0x66, 0x66, 0x66, 0xFF, 0xC3, 0x00],
        5 => [0xFE, 0xC0, 0xC0, 0xF8, 0xC0, 0xC0, 0xFE, 0x00],
        6 => [0xD6, 0xD6, 0x7C, 0x38, 0x7C, 0xD6, 0xD6, 0x00],
        7 => [0x7C, 0xC6, 0x06, 0x3C, 0x06, 0xC6, 0x7C, 0x00],
        8 => [0xC6, 0xCE, 0xDE, 0xFE, 0xF6, 0xE6, 0xC6, 0x00],
        9 => [0x38, 0x00, 0xCE, 0xDE, 0xF6, 0xE6, 0xC6, 0x00],
        10 => [0xC6, 0xCC, 0xD8, 0xF0, 0xD8, 0xCC, 0xC6, 0x00],
        11 => [0x3E, 0x66, 0x66, 0x66, 0x66, 0x66, 0xE6, 0x00],
        12 => [0xC6, 0xEE, 0xFE, 0xD6, 0xC6, 0xC6, 0xC6, 0x00],
        13 => [0xC6, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0xC6, 0x00],
        14 => [0x7C, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x7C, 0x00],
        15 => [0xFE, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0x00],
        16 => [0xFC, 0xC6, 0xC6, 0xFC, 0xC0, 0xC0, 0xC0, 0x00],
        17 => [0x7C, 0xC6, 0xC0, 0xC0, 0xC0, 0xC6, 0x7C, 0x00],
        18 => [0xFE, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        19 => [0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0xC6, 0x7C, 0x00],
        20 => [0x38, 0x7C, 0xD6, 0xD6, 0xD6, 0x7C, 0x38, 0x00],
        21 => [0xC6, 0x6C, 0x38, 0x10, 0x38, 0x6C, 0xC6, 0x00],
        22 => [0xC6, 0xC6, 0xC6, 0xC6, 0xC6, 0xFF, 0x03, 0x00],
        23 => [0xC6, 0xC6, 0xC6, 0x7E, 0x06, 0x06, 0x06, 0x00],
        24 => [0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xFE, 0x00],
        25 => [0xD6, 0xD6, 0xD6, 0xD6, 0xD6, 0xFF, 0x03, 0x00],
        26 => [0xF0, 0x30, 0x30, 0x3C, 0x36, 0x36, 0x3C, 0x00],
        27 => [0xC6, 0xC6, 0xC6, 0xF6, 0xCE, 0xCE, 0xF6, 0x00],
        28 => [0xC0, 0xC0, 0xC0, 0xFC, 0xC6, 0xC6, 0xFC, 0x00],
        29 => [0x78, 0xCC, 0x06, 0x3E, 0x06, 0xCC, 0x78, 0x00],
        30 => [0xCE, 0xDB, 0xDB, 0xFB, 0xDB, 0xDB, 0xCE, 0x00],
        31 => [0x7E, 0xC6, 0xC6, 0x7E, 0x36, 0x66, 0xC6, 0x00],
        _ => [0x00; 8],
    }
}

fn cyrillic_lower_glyph(index: u32) -> [u8; 8] {
    match index {
        0 => [0x00, 0x00, 0x7C, 0x06, 0x7E, 0xC6, 0x7E, 0x00],
        1 => [0x0E, 0x70, 0xC0, 0xFC, 0xC6, 0xC6, 0x7C, 0x00],
        2 => [0x00, 0x00, 0xFC, 0xC6, 0xFC, 0xC6, 0xFC, 0x00],
        3 => [0x00, 0x00, 0xFE, 0xC0, 0xC0, 0xC0, 0xC0, 0x00],
        4 => [0x00, 0x00, 0x3C, 0x66, 0x66, 0xFF, 0xC3, 0x00],
        5 => [0x00, 0x00, 0x7C, 0xC6, 0xFE, 0xC0, 0x7C, 0x00],
        6 => [0x00, 0x00, 0xD6, 0x7C, 0x38, 0x7C, 0xD6, 0x00],
        7 => [0x00, 0x00, 0x7C, 0x06, 0x3C, 0x06, 0x7C, 0x00],
        8 => [0x00, 0x00, 0xC6, 0xCE, 0xDE, 0xF6, 0xC6, 0x00],
        9 => [0x00, 0x38, 0x00, 0xCE, 0xDE, 0xF6, 0xC6, 0x00],
        10 => [0x00, 0x00, 0xC6, 0xCC, 0xF8, 0xCC, 0xC6, 0x00],
        11 => [0x00, 0x00, 0x3E, 0x66, 0x66, 0x66, 0xE6, 0x00],
        12 => [0x00, 0x00, 0xC6, 0xEE, 0xFE, 0xD6, 0xC6, 0x00],
        13 => [0x00, 0x00, 0xC6, 0xC6, 0xFE, 0xC6, 0xC6, 0x00],
        14 => [0x00, 0x00, 0x7C, 0xC6, 0xC6, 0xC6, 0x7C, 0x00],
        15 => [0x00, 0x00, 0xFE, 0xC6, 0xC6, 0xC6, 0xC6, 0x00],
        16 => [0x00, 0x00, 0xFC, 0xC6, 0xC6, 0xFC, 0xC0, 0xC0],
        17 => [0x00, 0x00, 0x7C, 0xC6, 0xC0, 0xC6, 0x7C, 0x00],
        18 => [0x00, 0x00, 0xFE, 0x18, 0x18, 0x18, 0x18, 0x00],
        19 => [0x00, 0x00, 0xC6, 0xC6, 0x7E, 0x06, 0x7C, 0x00],
        20 => [0x18, 0x7E, 0xDB, 0xDB, 0x7E, 0x18, 0x18, 0x00],
        21 => [0x00, 0x00, 0xC6, 0x6C, 0x38, 0x6C, 0xC6, 0x00],
        22 => [0x00, 0x00, 0xC6, 0xC6, 0xC6, 0xFF, 0x03, 0x00],
        23 => [0x00, 0x00, 0xC6, 0xC6, 0x7E, 0x06, 0x06, 0x00],
        24 => [0x00, 0x00, 0xD6, 0xD6, 0xD6, 0xD6, 0xFE, 0x00],
        25 => [0x00, 0x00, 0xD6, 0xD6, 0xD6, 0xFF, 0x03, 0x00],
        26 => [0x00, 0x00, 0xF0, 0x30, 0x3C, 0x36, 0x3C, 0x00],
        27 => [0x00, 0x00, 0xC6, 0xF6, 0xCE, 0xCE, 0xF6, 0x00],
        28 => [0x00, 0x00, 0xC0, 0xFC, 0xC6, 0xC6, 0xFC, 0x00],
        29 => [0x00, 0x00, 0x78, 0x0C, 0x3C, 0x0C, 0x78, 0x00],
        30 => [0x00, 0x00, 0xCE, 0xDB, 0xFB, 0xDB, 0xCE, 0x00],
        31 => [0x00, 0x00, 0x7E, 0xC6, 0x7E, 0x66, 0xC6, 0x00],
        _ => [0x00; 8],
    }
}
