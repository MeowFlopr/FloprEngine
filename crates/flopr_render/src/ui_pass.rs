use crate::batch2d::push_quad_uv;
use crate::font::{self, TtfFontAtlas};
use crate::types::{GpuTtfFont, UiBatch, UiBatchTex, Vertex};
use flopr_core::{EngineWorld, EntityMeta, UiElement, UiKind, UiTextAlign, parse_rich_text};
use glam::Vec3;
use std::collections::HashMap;

pub(crate) fn resolve_ttf_font<'a>(
    world: &EngineWorld,
    ttf_fonts: &'a mut HashMap<String, GpuTtfFont>,
    font_opt: Option<&str>,
) -> Option<(String, &'a mut TtfFontAtlas)> {
    let key = font_opt
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| world.default_ui_font())?
        .to_string();
    if !ttf_fonts.contains_key(&key) {
        let atlas = if key.eq_ignore_ascii_case("system") {
            TtfFontAtlas::load_system_default()?
        } else {
            let bytes = world.read_project_bytes(&key).ok()?;
            TtfFontAtlas::from_bytes(bytes)?
        };
        ttf_fonts.insert(
            key.clone(),
            GpuTtfFont {
                atlas,
                texture: None,
                bind_group: None,
            },
        );
    }
    let gf = ttf_fonts.get_mut(&key)?;
    Some((key, &mut gf.atlas))
}

pub(crate) fn build_ui_geometry(
    world: &EngineWorld,
    viewport_w: f32,
    viewport_h: f32,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
) -> (Vec<Vertex>, Vec<u32>, Vec<UiBatch>) {
    let resolved = world.resolve_all_ui_rects(viewport_w, viewport_h);
    let clip_rects = world.resolve_ui_clip_rects(&resolved);
    let mut elements: Vec<(i32, u64, UiElement)> = Vec::new();
    for (meta, ui) in world.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
        if ui.visible && world.is_entity_active_in_hierarchy(meta.id) {
            elements.push((ui.layer, meta.id, ui.clone()));
        }
    }
    elements.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut batches: Vec<UiBatch> = Vec::new();

    let mx = world.input.mouse_pos[0];
    let my = world.input.mouse_pos[1];
    let ref_size = world.ui_reference_size();

    for (idx, (_, eid, ui)) in elements.iter().enumerate() {
        let ([x, y, w, h], ui_scale) = resolved
            .get(eid)
            .copied()
            .unwrap_or_else(|| ui.resolve_rect_scaled(viewport_w, viewport_h, ref_size));
        let clip_rect = clip_rects.get(eid).copied();
        let z = (idx as f32) * 0.1 - 50.0;

        match &ui.kind {
            UiKind::Panel {
                color,
                border_color,
                border_width,
            } => {
                let start = indices.len() as u32;
                let bw = *border_width * ui_scale;
                if bw > 0.0 {
                    push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *border_color);
                    let iw = (w - bw * 2.0).max(0.0);
                    let ih = (h - bw * 2.0).max(0.0);
                    push_ui_rect(
                        &mut vertices,
                        &mut indices,
                        x + bw,
                        y + bw,
                        iw,
                        ih,
                        z + 0.01,
                        *color,
                    );
                } else {
                    push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *color);
                }
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    UiBatchTex::White,
                    clip_rect,
                );
            }
            UiKind::HBox { bg_color, .. }
            | UiKind::VBox { bg_color, .. }
            | UiKind::Margin { bg_color, .. }
            | UiKind::ScrollContainer { bg_color, .. }
            | UiKind::GridContainer { bg_color, .. } => {
                if bg_color[3] > 0.004 {
                    let start = indices.len() as u32;
                    push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *bg_color);
                    push_ui_batch(
                        &mut batches,
                        start,
                        indices.len() as u32 - start,
                        UiBatchTex::White,
                        clip_rect,
                    );
                }
            }
            UiKind::Slider {
                value,
                min,
                max,
                track_color,
                fill_color,
                knob_color,
                ..
            } => {
                let start = indices.len() as u32;
                let lo = (*min).min(*max);
                let hi = (*min).max(*max);
                let frac = ((*value - lo) / (hi - lo).max(1e-5)).clamp(0.0, 1.0);
                let track_h = (h * 0.30).max(4.0 * ui_scale);
                let track_y = y + (h - track_h) * 0.5;
                push_ui_rect(
                    &mut vertices,
                    &mut indices,
                    x,
                    track_y,
                    w,
                    track_h,
                    z,
                    *track_color,
                );
                if frac > 0.0 {
                    push_ui_rect(
                        &mut vertices,
                        &mut indices,
                        x,
                        track_y,
                        w * frac,
                        track_h,
                        z + 0.01,
                        *fill_color,
                    );
                }
                let knob_sz = (h * 0.78).clamp(6.0, 24.0 * ui_scale);
                let kx = (x + w * frac - knob_sz * 0.5).clamp(x, (x + w - knob_sz).max(x));
                let ky = y + (h - knob_sz) * 0.5;
                push_ui_rect(
                    &mut vertices,
                    &mut indices,
                    kx,
                    ky,
                    knob_sz,
                    knob_sz,
                    z + 0.02,
                    *knob_color,
                );
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    UiBatchTex::White,
                    clip_rect,
                );
            }
            UiKind::Toggle {
                checked,
                label,
                font_size,
                box_color,
                check_color,
                text_color,
                font,
                ..
            } => {
                let box_sz = (h * 0.72).clamp(10.0 * ui_scale, 32.0 * ui_scale);
                let bx = x;
                let by = y + (h - box_sz) * 0.5;
                let start = indices.len() as u32;
                push_ui_rect(
                    &mut vertices,
                    &mut indices,
                    bx,
                    by,
                    box_sz,
                    box_sz,
                    z,
                    *box_color,
                );
                if *checked {
                    let pad = (box_sz * 0.22).max(2.0);
                    push_ui_rect(
                        &mut vertices,
                        &mut indices,
                        bx + pad,
                        by + pad,
                        (box_sz - pad * 2.0).max(2.0),
                        (box_sz - pad * 2.0).max(2.0),
                        z + 0.02,
                        *check_color,
                    );
                }
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    UiBatchTex::White,
                    clip_rect,
                );
                if !label.is_empty() {
                    let scaled_font = *font_size * ui_scale;
                    let tx = bx + box_sz + 8.0 * ui_scale;
                    if let Some((font_key, atlas)) =
                        resolve_ttf_font(world, ttf_fonts, font.as_deref())
                    {
                        let [_, th] = atlas.measure_text(label, scaled_font);
                        let ty = y + (h - th) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ttf_text(
                            &mut vertices,
                            &mut indices,
                            atlas,
                            tx,
                            ty,
                            z + 0.03,
                            label,
                            scaled_font,
                            *text_color,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::TtfFont(font_key),
                            clip_rect,
                        );
                    } else {
                        let scale = (scaled_font / 8.0).max(0.5);
                        let ty = y + (h - 8.0 * scale) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ui_text(
                            &mut vertices,
                            &mut indices,
                            tx,
                            ty,
                            z + 0.03,
                            label,
                            scaled_font,
                            *text_color,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::Font,
                            clip_rect,
                        );
                    }
                }
            }
            UiKind::TextInput {
                text,
                placeholder,
                font_size,
                bg_color,
                border_color,
                text_color,
                font,
                ..
            } => {
                let start = indices.len() as u32;
                let bw = 2.0 * ui_scale;
                push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *border_color);
                push_ui_rect(
                    &mut vertices,
                    &mut indices,
                    x + bw,
                    y + bw,
                    (w - bw * 2.0).max(1.0),
                    (h - bw * 2.0).max(1.0),
                    z + 0.01,
                    *bg_color,
                );
                let is_empty = text.is_empty();
                let display = if is_empty { placeholder } else { text };
                let col = if is_empty {
                    [text_color[0], text_color[1], text_color[2], text_color[3] * 0.45]
                } else {
                    *text_color
                };
                let scaled_font = *font_size * ui_scale;
                let pad_x = 6.0 * ui_scale;
                let mut caret_x = x + pad_x;
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    UiBatchTex::White,
                    clip_rect,
                );
                if !display.is_empty() {
                    if let Some((font_key, atlas)) =
                        resolve_ttf_font(world, ttf_fonts, font.as_deref())
                    {
                        let [tw, th] = atlas.measure_text(display, scaled_font);
                        if !is_empty {
                            caret_x = (x + pad_x + tw + 1.0).min(x + w - pad_x);
                        }
                        let ty = y + (h - th) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ttf_text(
                            &mut vertices,
                            &mut indices,
                            atlas,
                            x + pad_x,
                            ty,
                            z + 0.03,
                            display,
                            scaled_font,
                            col,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::TtfFont(font_key),
                            clip_rect,
                        );
                    } else {
                        let scale = (scaled_font / 8.0).max(0.5);
                        let tw = display.chars().count() as f32 * 8.0 * scale;
                        if !is_empty {
                            caret_x = (x + pad_x + tw + 1.0).min(x + w - pad_x);
                        }
                        let ty = y + (h - 8.0 * scale) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ui_text(
                            &mut vertices,
                            &mut indices,
                            x + pad_x,
                            ty,
                            z + 0.03,
                            display,
                            scaled_font,
                            col,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::Font,
                            clip_rect,
                        );
                    }
                }
                if world.focused_ui_id == Some(*eid) {
                    let c_start = indices.len() as u32;
                    let ch = (h * 0.65).max(8.0);
                    push_ui_rect(
                        &mut vertices,
                        &mut indices,
                        caret_x,
                        y + (h - ch) * 0.5,
                        (2.0 * ui_scale).max(1.0),
                        ch,
                        z + 0.04,
                        *text_color,
                    );
                    push_ui_batch(
                        &mut batches,
                        c_start,
                        indices.len() as u32 - c_start,
                        UiBatchTex::White,
                        clip_rect,
                    );
                }
            }
            UiKind::ProgressBar {
                value,
                max,
                fill_color,
                bg_color,
            } => {
                let start = indices.len() as u32;
                let pad = 2.0 * ui_scale;
                push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *bg_color);
                let frac = if *max > 0.0 {
                    (*value / *max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if frac > 0.0 {
                    push_ui_rect(
                        &mut vertices,
                        &mut indices,
                        x + pad,
                        y + pad,
                        ((w - pad * 2.0) * frac).max(0.0),
                        (h - pad * 2.0).max(0.0),
                        z + 0.02,
                        *fill_color,
                    );
                }
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    UiBatchTex::White,
                    clip_rect,
                );
            }
            UiKind::Button {
                text,
                font_size,
                color,
                hover_color,
                text_color,
                font,
                texture,
                pixel_art,
                nine_slice,
                ..
            } => {
                let hovered = world.playing && mx >= x && mx <= x + w && my >= y && my <= y + h;
                let bg = if hovered || world.focused_ui_id == Some(*eid) {
                    *hover_color
                } else {
                    *color
                };
                let bg_start = indices.len() as u32;
                let tex = if let Some(tp) = texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some(slice) = nine_slice {
                        push_ui_nine_slice(
                            &mut vertices,
                            &mut indices,
                            x,
                            y,
                            w,
                            h,
                            z,
                            *slice,
                            [0.0, 1.0, 0.0, 1.0],
                            bg,
                            ui_scale,
                        );
                    } else {
                        push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, bg);
                    }
                    UiBatchTex::Image(tp.to_string(), *pixel_art)
                } else {
                    push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, bg);
                    UiBatchTex::White
                };
                push_ui_batch(
                    &mut batches,
                    bg_start,
                    indices.len() as u32 - bg_start,
                    tex,
                    clip_rect,
                );

                if !text.is_empty() {
                    let scaled_font = *font_size * ui_scale;
                    if let Some((font_key, atlas)) =
                        resolve_ttf_font(world, ttf_fonts, font.as_deref())
                    {
                        let [tw, th] = atlas.measure_text(text, scaled_font);
                        let tx = x + (w - tw) * 0.5;
                        let ty = y + (h - th) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ttf_text(
                            &mut vertices,
                            &mut indices,
                            atlas,
                            tx,
                            ty,
                            z + 0.03,
                            text,
                            scaled_font,
                            *text_color,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::TtfFont(font_key),
                            clip_rect,
                        );
                    } else {
                        let scale = (scaled_font / 8.0).max(0.5);
                        let tw = text.chars().count() as f32 * 8.0 * scale;
                        let th = 8.0 * scale;
                        let tx = x + (w - tw) * 0.5;
                        let ty = y + (h - th) * 0.5;
                        let txt_start = indices.len() as u32;
                        push_ui_text(
                            &mut vertices,
                            &mut indices,
                            tx,
                            ty,
                            z + 0.03,
                            text,
                            scaled_font,
                            *text_color,
                        );
                        push_ui_batch(
                            &mut batches,
                            txt_start,
                            indices.len() as u32 - txt_start,
                            UiBatchTex::Font,
                            clip_rect,
                        );
                    }
                }
            }
            UiKind::Label {
                text,
                font_size,
                color,
                font,
                align,
                wrap,
                visible_chars,
            } => {
                if !text.is_empty() && *visible_chars != Some(0) {
                    let scaled_font = *font_size * ui_scale;
                    if text.contains("[color=") {
                        let spans = parse_rich_text(text, *color);
                        if let Some((font_key, atlas)) =
                            resolve_ttf_font(world, ttf_fonts, font.as_deref())
                        {
                            let start = indices.len() as u32;
                            push_ttf_rich_spans(
                                &mut vertices,
                                &mut indices,
                                atlas,
                                x,
                                y,
                                z,
                                w,
                                &spans,
                                scaled_font,
                                *align,
                                *wrap,
                                *visible_chars,
                            );
                            push_ui_batch(
                                &mut batches,
                                start,
                                indices.len() as u32 - start,
                                UiBatchTex::TtfFont(font_key),
                                clip_rect,
                            );
                        } else {
                            let start = indices.len() as u32;
                            push_bitmap_rich_spans(
                                &mut vertices,
                                &mut indices,
                                x,
                                y,
                                z,
                                w,
                                &spans,
                                scaled_font,
                                *align,
                                *wrap,
                                *visible_chars,
                            );
                            push_ui_batch(
                                &mut batches,
                                start,
                                indices.len() as u32 - start,
                                UiBatchTex::Font,
                                clip_rect,
                            );
                        }
                    } else if let Some((font_key, atlas)) =
                        resolve_ttf_font(world, ttf_fonts, font.as_deref())
                    {
                        let start = indices.len() as u32;
                        push_ttf_text_aligned(
                            &mut vertices,
                            &mut indices,
                            atlas,
                            x,
                            y,
                            z,
                            w,
                            text,
                            scaled_font,
                            *color,
                            *align,
                            *wrap,
                            *visible_chars,
                        );
                        push_ui_batch(
                            &mut batches,
                            start,
                            indices.len() as u32 - start,
                            UiBatchTex::TtfFont(font_key),
                            clip_rect,
                        );
                    } else {
                        let start = indices.len() as u32;
                        push_ui_text_aligned(
                            &mut vertices,
                            &mut indices,
                            x,
                            y,
                            z,
                            w,
                            text,
                            scaled_font,
                            *color,
                            *align,
                            *wrap,
                            *visible_chars,
                        );
                        push_ui_batch(
                            &mut batches,
                            start,
                            indices.len() as u32 - start,
                            UiBatchTex::Font,
                            clip_rect,
                        );
                    }
                }
            }
            UiKind::Image {
                texture,
                color,
                pixel_art,
                sheet_grid,
                frame,
                nine_slice,
            } => {
                let start = indices.len() as u32;
                let cols = sheet_grid[0].max(1);
                let rows = sheet_grid[1].max(1);
                let uv_bounds = if cols == 1 && rows == 1 {
                    [0.0, 1.0, 0.0, 1.0]
                } else {
                    let total = cols * rows;
                    let f = *frame % total;
                    let col = f % cols;
                    let row = f / cols;
                    let du = 1.0 / cols as f32;
                    let dv = 1.0 / rows as f32;
                    let u0 = col as f32 * du;
                    let v0 = row as f32 * dv;
                    [u0, u0 + du, v0, v0 + dv]
                };
                if let Some(slice) = nine_slice {
                    push_ui_nine_slice(
                        &mut vertices,
                        &mut indices,
                        x,
                        y,
                        w,
                        h,
                        z,
                        *slice,
                        uv_bounds,
                        *color,
                        ui_scale,
                    );
                } else {
                    let [u0, u1, v0, v1] = uv_bounds;
                    let p = [
                        Vec3::new(x, y, z),
                        Vec3::new(x + w, y, z),
                        Vec3::new(x + w, y + h, z),
                        Vec3::new(x, y + h, z),
                    ];
                    let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                    push_quad_uv(&mut vertices, &mut indices, p, uvs, Vec3::Z, *color, 0.0);
                }
                let tex = if texture.trim().is_empty() {
                    UiBatchTex::White
                } else {
                    UiBatchTex::Image(texture.clone(), *pixel_art)
                };
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    tex,
                    clip_rect,
                );
            }
        }
        if world.focused_ui_id == Some(*eid) {
            let f_start = indices.len() as u32;
            let t = (2.0 * ui_scale).max(1.5);
            let fc = [1.0, 0.88, 0.25, 0.95];
            push_ui_rect(&mut vertices, &mut indices, x - t, y - t, w + t * 2.0, t, z + 0.05, fc);
            push_ui_rect(&mut vertices, &mut indices, x - t, y + h, w + t * 2.0, t, z + 0.05, fc);
            push_ui_rect(&mut vertices, &mut indices, x - t, y, t, h, z + 0.05, fc);
            push_ui_rect(&mut vertices, &mut indices, x + w, y, t, h, z + 0.05, fc);
            push_ui_batch(
                &mut batches,
                f_start,
                indices.len() as u32 - f_start,
                UiBatchTex::White,
                clip_rect,
            );
        }
    }

    (vertices, indices, batches)
}

#[allow(clippy::too_many_arguments)]
fn push_ttf_rich_spans(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    atlas: &mut TtfFontAtlas,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    spans: &[flopr_core::RichTextSpan],
    font_size: f32,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
) {
    let glyphs = atlas.layout_rich_spans_aligned(
        spans,
        font_size,
        x,
        y,
        max_width,
        align,
        wrap,
        visible_chars,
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
fn push_bitmap_rich_spans(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    z: f32,
    max_width: f32,
    spans: &[flopr_core::RichTextSpan],
    font_size: f32,
    align: UiTextAlign,
    wrap: bool,
    visible_chars: Option<u32>,
) {
    let scale = (font_size / 8.0).max(0.5);
    let adv = 8.0 * scale;
    let line_h = 10.0 * scale;
    let max_cols = if wrap && max_width > 0.0 {
        ((max_width / adv).floor() as usize).max(1)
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
        let line_w = line.len() as f32 * adv;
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
            cx += adv;
        }
        cy += line_h;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ttf_text(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    atlas: &mut TtfFontAtlas,
    x: f32,
    y: f32,
    z: f32,
    text: &str,
    font_size: f32,
    color: [f32; 4],
) {
    push_ttf_text_aligned(
        vertices,
        indices,
        atlas,
        x,
        y,
        z,
        0.0,
        text,
        font_size,
        color,
        UiTextAlign::Left,
        false,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_ttf_text_aligned(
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
) {
    let glyphs =
        atlas.layout_text_aligned(text, font_size, x, y, max_width, align, wrap, visible_chars);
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

fn push_ui_batch(
    batches: &mut Vec<UiBatch>,
    index_start: u32,
    index_count: u32,
    tex: UiBatchTex,
    clip_rect: Option<[f32; 4]>,
) {
    if index_count == 0 {
        return;
    }
    if let Some(last) = batches.last_mut() {
        if last.tex == tex
            && last.clip_rect == clip_rect
            && last.index_start + last.index_count == index_start
        {
            last.index_count += index_count;
            return;
        }
    }
    batches.push(UiBatch {
        index_start,
        index_count,
        tex,
        clip_rect,
    });
}

#[allow(clippy::too_many_arguments)]
fn push_ui_nine_slice(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    slice: [f32; 4],
    uv_bounds: [f32; 4],
    color: [f32; 4],
    ui_scale: f32,
) {
    let cw = w.abs().max(0.01);
    let ch = h.abs().max(0.01);
    let hw = cw * 0.5;
    let hh = ch * 0.5;
    let sl = (slice[0] * ui_scale).max(0.0).min(hw);
    let st = (slice[1] * ui_scale).max(0.0).min(hh);
    let sr = (slice[2] * ui_scale).max(0.0).min(hw);
    let sb = (slice[3] * ui_scale).max(0.0).min(hh);

    let xs = [x, x + sl, x + cw - sr, x + cw];
    let ys = [y, y + st, y + ch - sb, y + ch];

    let [u0, u1, v0, v1] = uv_bounds;
    let du = u1 - u0;
    let dv = v1 - v0;
    let u_l = (sl / cw).clamp(0.0, 0.5);
    let u_r = (sr / cw).clamp(0.0, 0.5);
    let v_t = (st / ch).clamp(0.0, 0.5);
    let v_b = (sb / ch).clamp(0.0, 0.5);

    let us = [u0, u0 + du * u_l, u1 - du * u_r, u1];
    let vs = [v0, v0 + dv * v_t, v1 - dv * v_b, v1];

    for row in 0..3 {
        if (ys[row + 1] - ys[row]).abs() < 1e-4 {
            continue;
        }
        for col in 0..3 {
            if (xs[col + 1] - xs[col]).abs() < 1e-4 {
                continue;
            }
            let p = [
                Vec3::new(xs[col], ys[row], z),
                Vec3::new(xs[col + 1], ys[row], z),
                Vec3::new(xs[col + 1], ys[row + 1], z),
                Vec3::new(xs[col], ys[row + 1], z),
            ];
            let uvs = [
                [us[col], vs[row]],
                [us[col + 1], vs[row]],
                [us[col + 1], vs[row + 1]],
                [us[col], vs[row + 1]],
            ];
            push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ui_rect(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    color: [f32; 4],
) {
    let p = [
        Vec3::new(x, y, z),
        Vec3::new(x + w, y, z),
        Vec3::new(x + w, y + h, z),
        Vec3::new(x, y + h, z),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    push_quad_uv(vertices, indices, p, uvs, Vec3::Z, color, 0.0);
}

#[allow(clippy::too_many_arguments)]
fn push_ui_text(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    z: f32,
    text: &str,
    font_size: f32,
    color: [f32; 4],
) {
    push_ui_text_aligned(
        vertices,
        indices,
        x,
        y,
        z,
        0.0,
        text,
        font_size,
        color,
        UiTextAlign::Left,
        false,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_ui_text_aligned(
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
) {
    let scale = (font_size / 8.0).max(0.5);
    let adv = 8.0 * scale;
    let line_h = 10.0 * scale;
    let max_cols = if wrap && max_width > 0.0 {
        ((max_width / adv).floor() as usize).max(1)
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
        let line_w = line.chars().count() as f32 * adv;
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
            cx += adv;
        }
        cy += line_h;
    }
}
