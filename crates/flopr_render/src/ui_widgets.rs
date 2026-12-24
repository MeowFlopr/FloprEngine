//! Styled UI widgets (`Keycap`, slanted/segmented/trail `ProgressBar`, tracked/shadowed/outlined/tabular text, and motion FX).

use crate::batch2d::push_quad_uv;
use crate::font::{self, TtfFontAtlas};
use crate::types::{GpuTtfFont, UiBatch, UiBatchTex, Vertex, srgb_rgba_to_linear};
use crate::ui_pass::{push_ui_batch, push_ui_rect, resolve_ttf_font};
use flopr_core::{
    EngineWorld, RichTextSpan, UiElement, UiKind, UiTextAlign, parse_rich_text, ui_motion::UiMotion,
};
use glam::Vec3;
use std::collections::HashMap;

const OUTLINE_DIRS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.707, 0.707),
    (-0.707, 0.707),
    (0.707, -0.707),
    (-0.707, -0.707),
];

fn push_slanted_rect(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    shear_top_x: f32,
    color: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let p = [
        Vec3::new(x + shear_top_x, y, z),
        Vec3::new(x + w + shear_top_x, y, z),
        Vec3::new(x + w - shear_top_x, y + h, z),
        Vec3::new(x - shear_top_x, y + h, z),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_progress_bar_widget(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    ui_scale: f32,
    value: f32,
    max: f32,
    fill_color: [f32; 4],
    bg_color: [f32; 4],
    trail_value: Option<f32>,
    trail_color: [f32; 4],
    segments: u16,
    slant_deg: f32,
) {
    let start = indices.len() as u32;
    let clamped_deg = slant_deg.clamp(-35.0, 35.0);
    let tan_slant = clamped_deg.to_radians().tan();
    let shear_outer = tan_slant * (h * 0.5);
    let pad = 2.0 * ui_scale;
    let inner_w = (w - pad * 2.0).max(0.0);
    let inner_h = (h - pad * 2.0).max(0.0);
    let shear_inner = tan_slant * (inner_h * 0.5);

    push_slanted_rect(vertices, indices, x, y, w, h, z, shear_outer, bg_color);

    let frac = if max > 0.0 {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    };

    if let Some(tv) = trail_value {
        let t_frac = tv.clamp(0.0, 1.0);
        if t_frac > frac && trail_color[3] > 0.004 {
            let tx = x + pad + inner_w * frac;
            let tw = (inner_w * (t_frac - frac)).max(0.0);
            push_slanted_rect(
                vertices,
                indices,
                tx,
                y + pad,
                tw,
                inner_h,
                z + 0.015,
                shear_inner,
                trail_color,
            );
        }
    }

    if frac > 0.0 {
        push_slanted_rect(
            vertices,
            indices,
            x + pad,
            y + pad,
            inner_w * frac,
            inner_h,
            z + 0.02,
            shear_inner,
            fill_color,
        );
    }

    if segments > 1 && inner_w > 4.0 {
        let seg_count = segments.min(64) as usize;
        let div_w = (2.0 * ui_scale).max(1.0).min(inner_w / (seg_count as f32 * 2.0));
        for k in 1..seg_count {
            let dx = x + pad + inner_w * (k as f32 / seg_count as f32) - div_w * 0.5;
            push_slanted_rect(
                vertices,
                indices,
                dx,
                y + pad,
                div_w,
                inner_h,
                z + 0.03,
                shear_inner,
                bg_color,
            );
        }
    }

    push_ui_batch(
        batches,
        start,
        indices.len() as u32 - start,
        UiBatchTex::White,
        clip_rect,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_keycap_widget(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    ui: &UiElement,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    ui_scale: f32,
    key: &str,
    label: Option<&str>,
    bg_color: [f32; 4],
    border_color: [f32; 4],
    text_color: [f32; 4],
    font_size: f32,
) {
    let scaled_font = font_size * ui_scale;
    let tracking = ui.letter_spacing * ui_scale;
    let pad_x = 9.0 * ui_scale;
    let lip_h = (3.0 * ui_scale).max(1.5).min(h * 0.25);
    let bw = (1.5 * ui_scale).max(1.0);

    let key_width = if let Some((_, atlas)) = resolve_ttf_font(world, ttf_fonts, None) {
        atlas.measure_text_styled(key, scaled_font, tracking, ui.tabular_nums)[0]
    } else {
        measure_bitmap_width(key, scaled_font, tracking)
    };
    let cap_w = if label.is_some_and(|s| !s.trim().is_empty()) {
        (key_width + pad_x * 2.0).max(h).min(w)
    } else {
        (key_width + pad_x * 2.0).max(h).min(w)
    };
    let cap_x = if label.is_some_and(|s| !s.trim().is_empty()) {
        x
    } else {
        x + (w - cap_w) * 0.5
    };

    let lip_color = [
        (bg_color[0] * 0.48).clamp(0.0, 1.0),
        (bg_color[1] * 0.48).clamp(0.0, 1.0),
        (bg_color[2] * 0.52).clamp(0.0, 1.0),
        bg_color[3],
    ];
    let bg_start = indices.len() as u32;
    push_ui_rect(vertices, indices, cap_x, y, cap_w, h, z, border_color);
    let inner_w = (cap_w - bw * 2.0).max(1.0);
    let inner_h = (h - bw * 2.0).max(1.0);
    let face_h = (inner_h - lip_h).max(1.0);
    push_ui_rect(
        vertices,
        indices,
        cap_x + bw,
        y + bw + face_h,
        inner_w,
        lip_h,
        z + 0.01,
        lip_color,
    );
    push_ui_rect(
        vertices,
        indices,
        cap_x + bw,
        y + bw,
        inner_w,
        face_h,
        z + 0.02,
        bg_color,
    );
    push_ui_batch(
        batches,
        bg_start,
        indices.len() as u32 - bg_start,
        UiBatchTex::White,
        clip_rect,
    );

    if !key.is_empty() {
        let th = if let Some((_, atlas)) = resolve_ttf_font(world, ttf_fonts, None) {
            atlas.measure_text_styled(key, scaled_font, tracking, ui.tabular_nums)[1]
        } else {
            8.0 * (scaled_font / 8.0).max(0.5)
        };
        let ky = y + bw + (face_h - th) * 0.5;
        push_styled_label(
            world,
            ttf_fonts,
            vertices,
            indices,
            batches,
            clip_rect,
            cap_x + bw,
            ky,
            z + 0.04,
            inner_w,
            ui_scale,
            key,
            scaled_font,
            text_color,
            None,
            UiTextAlign::Center,
            false,
            None,
            ui.text_shadow.map(|s| (s.color, s.offset)),
            ui.text_outline.map(|o| (o.color, o.width)),
            ui.letter_spacing,
            ui.tabular_nums,
        );
    }

    if let Some(caption) = label.map(str::trim).filter(|s| !s.is_empty()) {
        let gap = 8.0 * ui_scale;
        let lx = cap_x + cap_w + gap;
        let lw = (x + w - lx).max(1.0);
        let th = if let Some((_, atlas)) = resolve_ttf_font(world, ttf_fonts, None) {
            atlas.measure_text_styled(caption, scaled_font, tracking, ui.tabular_nums)[1]
        } else {
            8.0 * (scaled_font / 8.0).max(0.5)
        };
        let ly = y + (h - th) * 0.5;
        push_styled_label(
            world,
            ttf_fonts,
            vertices,
            indices,
            batches,
            clip_rect,
            lx,
            ly,
            z + 0.04,
            lw,
            ui_scale,
            caption,
            scaled_font,
            text_color,
            None,
            UiTextAlign::Left,
            false,
            None,
            ui.text_shadow.map(|s| (s.color, s.offset)),
            ui.text_outline.map(|o| (o.color, o.width)),
            ui.letter_spacing,
            ui.tabular_nums,
        );
    }
}

fn measure_bitmap_width(text: &str, font_size: f32, letter_spacing: f32) -> f32 {
    let scale = (font_size / 8.0).max(0.5);
    let adv = 8.0 * scale;
    let n = text.chars().count();
    if n == 0 {
        0.0
    } else {
        n as f32 * adv + (n.saturating_sub(1)) as f32 * letter_spacing
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_styled_label(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    ui_scale: f32,
    text: &str,
    scaled_font: f32,
    color: [f32; 4],
    font: Option<&str>,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    shadow: Option<([f32; 4], [f32; 2])>,
    outline: Option<([f32; 4], f32)>,
    letter_spacing: f32,
    tabular_nums: bool,
) {
    if text.is_empty() || visible_chars == Some(0) {
        return;
    }
    let tracking = letter_spacing * ui_scale;
    let shadow_eff = shadow
        .filter(|(c, _)| c[3] > 0.004)
        .map(|(c, off)| (c, off[0] * ui_scale, off[1] * ui_scale));
    let outline_eff = outline
        .map(|(c, width)| (c, (width * ui_scale).clamp(0.0, 8.0)))
        .filter(|(c, width)| c[3] > 0.004 && *width > 0.05);

    if text.contains("[color=") {
        let spans = parse_rich_text(text, color);
        if let Some((sc, sx, sy)) = shadow_eff {
            let shadow_spans: Vec<RichTextSpan> = spans
                .iter()
                .map(|sp| RichTextSpan {
                    text: sp.text.clone(),
                    color: sc,
                })
                .collect();
            emit_rich(
                world, ttf_fonts, vertices, indices, batches, clip_rect,
                x + sx, y + sy, z - 0.005, w, &shadow_spans, scaled_font,
                font, align, wrap, visible_chars, tracking, tabular_nums,
            );
        }
        if let Some((oc, ow)) = outline_eff {
            let outline_spans: Vec<RichTextSpan> = spans
                .iter()
                .map(|sp| RichTextSpan {
                    text: sp.text.clone(),
                    color: oc,
                })
                .collect();
            emit_rich_dirs(
                world, ttf_fonts, vertices, indices, batches, clip_rect,
                x, y, z - 0.003, w, ow, &outline_spans, scaled_font,
                font, align, wrap, visible_chars, tracking, tabular_nums,
            );
        }
        emit_rich(
            world, ttf_fonts, vertices, indices, batches, clip_rect,
            x, y, z, w, &spans, scaled_font,
            font, align, wrap, visible_chars, tracking, tabular_nums,
        );
        return;
    }

    if let Some((sc, sx, sy)) = shadow_eff {
        emit_plain(
            world, ttf_fonts, vertices, indices, batches, clip_rect,
            x + sx, y + sy, z - 0.005, w, text, scaled_font, sc,
            font, align, wrap, visible_chars, tracking, tabular_nums,
        );
    }
    if let Some((oc, ow)) = outline_eff {
        emit_plain_dirs(
            world, ttf_fonts, vertices, indices, batches, clip_rect,
            x, y, z - 0.003, w, ow, text, scaled_font, oc,
            font, align, wrap, visible_chars, tracking, tabular_nums,
        );
    }
    emit_plain(
        world, ttf_fonts, vertices, indices, batches, clip_rect,
        x, y, z, w, text, scaled_font, color,
        font, align, wrap, visible_chars, tracking, tabular_nums,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_plain(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    text: &str,
    scaled_font: f32,
    color: [f32; 4],
    font: Option<&str>,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    tracking: f32,
    tabular_nums: bool,
) {
    let start = indices.len() as u32;
    let tex = if let Some((font_key, atlas)) = resolve_ttf_font(world, ttf_fonts, font) {
        push_ttf_styled(
            vertices, indices, atlas, x, y, z, w, text, scaled_font, color,
            align, wrap, visible_chars, tracking, tabular_nums,
        );
        UiBatchTex::TtfFont(font_key)
    } else {
        push_bitmap_styled(
            vertices, indices, x, y, z, w, text, scaled_font, color,
            align, wrap, visible_chars, tracking,
        );
        UiBatchTex::Font
    };
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, clip_rect);
}

#[allow(clippy::too_many_arguments)]
fn emit_plain_dirs(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    ow: f32,
    text: &str,
    scaled_font: f32,
    color: [f32; 4],
    font: Option<&str>,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    tracking: f32,
    tabular_nums: bool,
) {
    let start = indices.len() as u32;
    let tex = if let Some((font_key, atlas)) = resolve_ttf_font(world, ttf_fonts, font) {
        for (dx, dy) in OUTLINE_DIRS {
            push_ttf_styled(
                vertices, indices, atlas, x + dx * ow, y + dy * ow, z, w, text,
                scaled_font, color, align, wrap, visible_chars, tracking, tabular_nums,
            );
        }
        UiBatchTex::TtfFont(font_key)
    } else {
        for (dx, dy) in OUTLINE_DIRS {
            push_bitmap_styled(
                vertices, indices, x + dx * ow, y + dy * ow, z, w, text,
                scaled_font, color, align, wrap, visible_chars, tracking,
            );
        }
        UiBatchTex::Font
    };
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, clip_rect);
}

#[allow(clippy::too_many_arguments)]
fn emit_rich(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    spans: &[RichTextSpan],
    scaled_font: f32,
    font: Option<&str>,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    tracking: f32,
    tabular_nums: bool,
) {
    let start = indices.len() as u32;
    let tex = if let Some((font_key, atlas)) = resolve_ttf_font(world, ttf_fonts, font) {
        push_ttf_rich_styled(
            vertices, indices, atlas, x, y, z, w, spans, scaled_font,
            align, wrap, visible_chars, tracking, tabular_nums,
        );
        UiBatchTex::TtfFont(font_key)
    } else {
        push_bitmap_rich_styled(
            vertices, indices, x, y, z, w, spans, scaled_font,
            align, wrap, visible_chars, tracking,
        );
        UiBatchTex::Font
    };
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, clip_rect);
}

#[allow(clippy::too_many_arguments)]
fn emit_rich_dirs(
    world: &EngineWorld,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    clip_rect: Option<[f32; 4]>,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
    ow: f32,
    spans: &[RichTextSpan],
    scaled_font: f32,
    font: Option<&str>,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    tracking: f32,
    tabular_nums: bool,
) {
    let start = indices.len() as u32;
    let tex = if let Some((font_key, atlas)) = resolve_ttf_font(world, ttf_fonts, font) {
        for (dx, dy) in OUTLINE_DIRS {
            push_ttf_rich_styled(
                vertices, indices, atlas, x + dx * ow, y + dy * ow, z, w, spans,
                scaled_font, align, wrap, visible_chars, tracking, tabular_nums,
            );
        }
        UiBatchTex::TtfFont(font_key)
    } else {
        for (dx, dy) in OUTLINE_DIRS {
            push_bitmap_rich_styled(
                vertices, indices, x + dx * ow, y + dy * ow, z, w, spans,
                scaled_font, align, wrap, visible_chars, tracking,
            );
        }
        UiBatchTex::Font
    };
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, clip_rect);
}

#[allow(clippy::too_many_arguments)]
fn push_ttf_styled(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    atlas: &mut TtfFontAtlas,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    text: &str,
    font_size: f32,
    color: [f32; 4],
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    letter_spacing: f32,
    tabular_nums: bool,
) {
    let glyphs = atlas.layout_text_styled(
        text,
        font_size,
        x,
        y,
        max_width,
        align,
        wrap,
        visible_chars,
        letter_spacing,
        tabular_nums,
    );
    for g in glyphs {
        let p = [
            Vec3::new(g.x, g.y, z),
            Vec3::new(g.x + g.w, g.y, z),
            Vec3::new(g.x + g.w, g.y + g.h, z),
            Vec3::new(g.x, g.y + g.h, z),
        ];
        let uvs = [
            [g.uv[0], g.uv[1]],
            [g.uv[2], g.uv[1]],
            [g.uv[2], g.uv[3]],
            [g.uv[0], g.uv[3]],
        ];
        push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ttf_rich_styled(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    atlas: &mut TtfFontAtlas,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    spans: &[RichTextSpan],
    font_size: f32,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    letter_spacing: f32,
    tabular_nums: bool,
) {
    let glyphs = atlas.layout_rich_spans_styled(
        spans,
        font_size,
        x,
        y,
        max_width,
        align,
        wrap,
        visible_chars,
        letter_spacing,
        tabular_nums,
    );
    for (g, color) in glyphs {
        let p = [
            Vec3::new(g.x, g.y, z),
            Vec3::new(g.x + g.w, g.y, z),
            Vec3::new(g.x + g.w, g.y + g.h, z),
            Vec3::new(g.x, g.y + g.h, z),
        ];
        let uvs = [
            [g.uv[0], g.uv[1]],
            [g.uv[2], g.uv[1]],
            [g.uv[2], g.uv[3]],
            [g.uv[0], g.uv[3]],
        ];
        push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_bitmap_styled(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    text: &str,
    font_size: f32,
    color: [f32; 4],
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    letter_spacing: f32,
) {
    let scale = (font_size / 8.0).max(0.5);
    let adv = 8.0 * scale;
    let step = (adv + letter_spacing).max(0.5);
    let line_h = 10.0 * scale;
    let max_cols = if wrap && max_width > 0.0 {
        ((max_width / step).floor() as usize).max(1)
    } else {
        usize::MAX
    };

    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        if !wrap || max_width <= 0.0 {
            lines.push(paragraph.to_string());
            continue;
        }
        let mut cur_line = String::new();
        let mut cur_chars = 0usize;
        for (word_idx, word) in paragraph.split(' ').enumerate() {
            let word_chars = word.chars().count();
            let need_space = word_idx > 0 && cur_chars > 0;
            let extra = word_chars + usize::from(need_space);
            if cur_chars > 0 && cur_chars + extra > max_cols {
                lines.push(cur_line);
                cur_line = String::new();
                cur_chars = 0;
            }
            if word_chars > max_cols && cur_chars == 0 {
                for ch in word.chars() {
                    if cur_chars >= max_cols {
                        lines.push(cur_line);
                        cur_line = String::new();
                        cur_chars = 0;
                    }
                    cur_line.push(ch);
                    cur_chars += 1;
                }
            } else {
                if cur_chars > 0 {
                    cur_line.push(' ');
                    cur_chars += 1;
                }
                cur_line.push_str(word);
                cur_chars += word_chars;
            }
        }
        lines.push(cur_line);
    }

    let mut remaining = visible_chars.map(|n| n as usize);
    let mut cy = y;
    for line in lines {
        if remaining == Some(0) {
            break;
        }
        let count = line.chars().count();
        let line_w = if count == 0 {
            0.0
        } else {
            count as f32 * adv + (count - 1) as f32 * letter_spacing
        };
        let start_x = match align {
            UiTextAlign::Left => x,
            UiTextAlign::Center => x + (max_width - line_w) * 0.5,
            UiTextAlign::Right => x + (max_width - line_w),
        };
        let mut cx = start_x;
        for ch in line.chars() {
            if let Some(ref mut rem) = remaining {
                if *rem == 0 {
                    break;
                }
                *rem -= 1;
            }
            if ch != ' ' {
                let [u0, v0, u1, v1] = font::glyph_uv(ch);
                let p = [
                    Vec3::new(cx, cy, z),
                    Vec3::new(cx + adv, cy, z),
                    Vec3::new(cx + adv, cy + adv, z),
                    Vec3::new(cx, cy + adv, z),
                ];
                let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
            }
            cx += adv + letter_spacing;
        }
        cy += line_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_bitmap_rich_styled(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    spans: &[RichTextSpan],
    font_size: f32,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
    letter_spacing: f32,
) {
    let scale = (font_size / 8.0).max(0.5);
    let adv = 8.0 * scale;
    let step = (adv + letter_spacing).max(0.5);
    let line_h = 10.0 * scale;
    let max_cols = if wrap && max_width > 0.0 {
        ((max_width / step).floor() as usize).max(1)
    } else {
        usize::MAX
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

    let mut lines: Vec<Vec<(char, [f32; 4])>> = Vec::new();
    for para in paragraphs {
        if !wrap || max_width <= 0.0 {
            lines.push(para);
            continue;
        }
        let mut cur_line: Vec<(char, [f32; 4])> = Vec::new();
        for (word_idx, word) in para.split(|&(ch, _)| ch == ' ').enumerate() {
            let word_chars = word.len();
            let need_space = word_idx > 0 && !cur_line.is_empty();
            let extra = word_chars + usize::from(need_space);
            if !cur_line.is_empty() && cur_line.len() + extra > max_cols {
                lines.push(cur_line);
                cur_line = Vec::new();
            }
            if word_chars > max_cols && cur_line.is_empty() {
                for &(ch, col) in word {
                    if cur_line.len() >= max_cols {
                        lines.push(cur_line);
                        cur_line = Vec::new();
                    }
                    cur_line.push((ch, col));
                }
            } else {
                if !cur_line.is_empty() {
                    cur_line.push((' ', [1.0; 4]));
                }
                cur_line.extend_from_slice(word);
            }
        }
        lines.push(cur_line);
    }

    let mut remaining = visible_chars.map(|n| n as usize);
    let mut cy = y;
    for line in lines {
        if remaining == Some(0) {
            break;
        }
        let count = line.len();
        let line_w = if count == 0 {
            0.0
        } else {
            count as f32 * adv + (count - 1) as f32 * letter_spacing
        };
        let start_x = match align {
            UiTextAlign::Left => x,
            UiTextAlign::Center => x + (max_width - line_w) * 0.5,
            UiTextAlign::Right => x + (max_width - line_w),
        };
        let mut cx = start_x;
        for (ch, col) in line {
            if let Some(ref mut rem) = remaining {
                if *rem == 0 {
                    break;
                }
                *rem -= 1;
            }
            if ch != ' ' {
                let [u0, v0, u1, v1] = font::glyph_uv(ch);
                let p = [
                    Vec3::new(cx, cy, z),
                    Vec3::new(cx + adv, cy, z),
                    Vec3::new(cx + adv, cy + adv, z),
                    Vec3::new(cx, cy + adv, z),
                ];
                let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                push_quad_uv(vertices, indices, p, uvs, Vec3::Z, col, 0.0);
            }
            cx += adv + letter_spacing;
        }
        cy += line_h;
    }
}

pub(crate) fn apply_ui_motion_fx(
    vertices: &mut [Vertex],
    ui: &UiElement,
    motion: UiMotion,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ui_scale: f32,
) {
    let opacity = if ui.transition_ms == 0 {
        1.0
    } else {
        motion.opacity()
    };
    let press = if matches!(ui.kind, UiKind::Button { .. }) {
        motion.press()
    } else {
        0.0
    };
    let scale = motion.scale_multiplier() * (1.0 - 0.035 * press);
    let shake = motion.shake_offset();
    let sx = shake[0] * ui_scale;
    let sy = shake[1] * ui_scale;
    let flash = motion.flash_tint().map(|(c, strength)| {
        // INVARIANT: `vertices` already hold linear RGB, so convert flash sRGB once here.
        let lin = srgb_rgba_to_linear(c);
        let k = (strength * c[3]).clamp(0.0, 1.0);
        (lin, k)
    });

    if opacity >= 0.9999
        && (scale - 1.0).abs() < 1e-4
        && sx.abs() < 1e-4
        && sy.abs() < 1e-4
        && flash.is_none()
    {
        return;
    }

    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    for vertex in vertices {
        vertex.color[3] *= opacity;
        if (scale - 1.0).abs() >= 1e-4 || sx.abs() >= 1e-4 || sy.abs() >= 1e-4 {
            vertex.position[0] = cx + (vertex.position[0] - cx) * scale + sx;
            vertex.position[1] = cy + (vertex.position[1] - cy) * scale + sy;
        }
        if let Some((fl, k)) = flash {
            vertex.color[0] += (fl[0] - vertex.color[0]) * k;
            vertex.color[1] += (fl[1] - vertex.color[1]) * k;
            vertex.color[2] += (fl[2] - vertex.color[2]) * k;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_pass::build_ui_geometry;
    use crate::{RenderOptions, SceneRenderer};
    use flopr_core::{
        Camera, CameraMode, EntityData, UiAnchor, UiTextOutline, UiTextShadow, ViewMode,
    };

    #[test]
    fn keycap_slanted_progress_bar_and_styled_labels_build_and_render_headless() {
        let mut world = EngineWorld::new();
        let mut cam = EntityData::new_empty(0, "Cam");
        cam.camera = Some(Camera::default());
        world.spawn_from_data(cam);

        let mut kc = EntityData::new_empty(0, "InteractKey");
        kc.ui = Some(UiElement {
            anchor: UiAnchor::BottomCenter,
            offset: [0.0, -24.0],
            size: [140.0, 32.0],
            kind: UiKind::Keycap {
                key: "E".into(),
                label: Some("Open".into()),
                bg_color: [0.16, 0.17, 0.20, 0.96],
                border_color: [0.78, 0.74, 0.62, 1.0],
                text_color: [0.96, 0.95, 0.90, 1.0],
                font_size: 14.0,
            },
            ..Default::default()
        });
        world.spawn_from_data(kc);

        let mut bar = EntityData::new_empty(0, "HpBar");
        bar.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 16.0],
            size: [180.0, 16.0],
            kind: UiKind::ProgressBar {
                value: 45.0,
                max: 100.0,
                fill_color: [0.85, 0.22, 0.20, 1.0],
                bg_color: [0.10, 0.10, 0.12, 0.92],
                trail_value: Some(0.80),
                trail_color: [0.96, 0.91, 0.78, 0.9],
                segments: 5,
                slant_deg: 18.0,
            },
            ..Default::default()
        });
        world.spawn_from_data(bar);

        let mut lbl = EntityData::new_empty(0, "Ammo");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopRight,
            offset: [-16.0, 16.0],
            size: [140.0, 32.0],
            letter_spacing: 2.0,
            tabular_nums: true,
            text_shadow: Some(UiTextShadow {
                offset: [2.0, 2.0],
                color: [0.0, 0.0, 0.0, 0.8],
            }),
            text_outline: Some(UiTextOutline {
                width: 1.5,
                color: [0.05, 0.05, 0.08, 0.95],
            }),
            kind: UiKind::Label {
                text: "01/12".into(),
                font_size: 16.0,
                color: [0.96, 0.94, 0.88, 1.0],
                font: None,
                align: UiTextAlign::Right,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut ttf = HashMap::new();
        let mut tex = crate::texture::TextureCache::new(&device, &queue);
        let (verts, idxs, batches) = build_ui_geometry(&world, 320.0, 180.0, &mut ttf, &mut tex);
        assert!(verts.len() > 40);
        assert!(!idxs.is_empty());
        assert!(!batches.is_empty());

        let has_slanted = verts
            .windows(4)
            .any(|q| (q[0].position[0] - q[3].position[0]).abs() > 1.0);
        assert!(has_slanted, "expected slanted ProgressBar vertices");

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                320,
                180,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(png.len() > 200);
    }

    #[test]
    fn world_anchor_3d_projects_in_front_and_culls_behind_camera() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        let mut cam = EntityData::new_empty(0, "Cam3D");
        cam.transform.position = [0.0, 2.0, 6.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0, 1.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut front = EntityData::new_empty(0, "FrontPrompt");
        front.ui = Some(UiElement {
            offset: [0.0, 0.0],
            size: [80.0, 28.0],
            world_anchor_3d: Some([0.0, 1.0, 0.0]),
            kind: UiKind::Keycap {
                key: "F".into(),
                label: Some("Use".into()),
                bg_color: [0.16, 0.17, 0.20, 0.96],
                border_color: [0.7, 0.7, 0.7, 1.0],
                text_color: [1.0; 4],
                font_size: 13.0,
            },
            ..Default::default()
        });
        let front_id = world.spawn_from_data(front);

        let mut behind = EntityData::new_empty(0, "BehindPrompt");
        behind.ui = Some(UiElement {
            size: [80.0, 28.0],
            world_anchor_3d: Some([0.0, 1.0, 20.0]),
            kind: UiKind::Keycap {
                key: "E".into(),
                label: None,
                bg_color: [0.16, 0.17, 0.20, 0.96],
                border_color: [0.7, 0.7, 0.7, 1.0],
                text_color: [1.0; 4],
                font_size: 13.0,
            },
            ..Default::default()
        });
        let behind_id = world.spawn_from_data(behind);

        let resolved = world.resolve_all_ui_rects(640.0, 360.0);
        assert!(resolved.contains_key(&front_id));
        assert!(!resolved.contains_key(&behind_id));
        let ([fx, fy, fw, fh], _) = resolved[&front_id];
        assert!((fx + fw * 0.5 - 320.0).abs() < 4.0);
        assert!((fy + fh * 0.5 - 180.0).abs() < 4.0);

        let Ok((device, queue, _)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut ttf = HashMap::new();
        let mut tex = crate::texture::TextureCache::new(&device, &queue);
        let (verts, _, _) = build_ui_geometry(&world, 640.0, 360.0, &mut ttf, &mut tex);
        assert!(!verts.is_empty());
    }

    #[test]
    fn ttf_tabular_nums_and_letter_spacing_align_digits_uniformly() {
        let Some(mut atlas) = TtfFontAtlas::load_system_default() else {
            return;
        };
        let w1 = atlas.measure_text_styled("111", 20.0, 0.0, true)[0];
        let w8 = atlas.measure_text_styled("888", 20.0, 0.0, true)[0];
        assert!((w1 - w8).abs() < 0.01, "tabular digits must share advance: {w1} vs {w8}");
        let w_spaced = atlas.measure_text_styled("111", 20.0, 4.0, true)[0];
        assert!((w_spaced - (w1 + 8.0)).abs() < 0.01);
    }

    #[test]
    fn ui_motion_fx_applies_punch_shake_and_linear_flash() {
        let mut world = EngineWorld::new();
        world.playing = true;
        let mut e = EntityData::new_empty(0, "Card");
        e.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 10.0],
            size: [100.0, 40.0],
            kind: UiKind::Panel {
                color: [0.2, 0.2, 0.2, 1.0],
                border_color: [0.5, 0.5, 0.5, 1.0],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            ..Default::default()
        });
        world.spawn_from_data(e);

        let Ok((device, queue, _)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut ttf = HashMap::new();
        let mut tex = crate::texture::TextureCache::new(&device, &queue);
        let (base_v, _, _) = build_ui_geometry(&world, 320.0, 180.0, &mut ttf, &mut tex);

        assert!(world.ui_punch_scale_by_name("Card", 1.5, 0.3));
        assert!(world.ui_shake_by_name("Card", 5.0, 0.3));
        assert!(world.ui_flash_by_name("Card", [1.0, 0.0, 0.0, 1.0], 0.3));
        world.step_physics(0.05);

        let (fx_v, _, _) = build_ui_geometry(&world, 320.0, 180.0, &mut ttf, &mut tex);
        assert_eq!(base_v.len(), fx_v.len());
        let base_w = (base_v[1].position[0] - base_v[0].position[0]).abs();
        let fx_w = (fx_v[1].position[0] - fx_v[0].position[0]).abs();
        assert!(fx_w > base_w * 1.2, "punch scale must widen quad: {fx_w} vs {base_w}");
        assert!(fx_v[0].color[0] > base_v[0].color[0] + 0.3, "flash must tint linear red channel");
    }
}
