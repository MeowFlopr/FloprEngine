use crate::batch2d::{compute_nine_slice_splits, push_quad_uv};
use crate::font::{self, TtfFontAtlas};
use crate::texture::TextureCache;
use crate::types::{GpuTtfFont, LoadingOverlayState, UiBatch, UiBatchTex, Vertex};
use flopr_core::{
    EngineWorld, EntityMeta, StartupLogoMode, UiElement, UiKind, UiTextAlign, parse_rich_text,
};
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
    textures: &mut TextureCache,
) -> (Vec<Vertex>, Vec<u32>, Vec<UiBatch>) {
    let resolved = world.resolve_all_ui_rects(viewport_w, viewport_h);
    let clip_rects = world.resolve_ui_clip_rects(&resolved);
    let mut elements: Vec<(i32, u64, UiElement)> = Vec::new();
    for (meta, ui) in world.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
        let exiting = world.ui_motion(meta.id).is_some_and(|m| m.opacity() > 0.0 && m.last_rect.is_some());
        if resolved.contains_key(&meta.id) || (exiting && world.is_entity_active_in_hierarchy(meta.id)) {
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
        let motion = world.ui_motion(*eid);
        let vertex_start = vertices.len();
        let ([rx, ry, rw, rh], ui_scale) = resolved
            .get(eid)
            .copied()
            .or_else(|| motion.and_then(|m| m.last_rect))
            .unwrap_or_else(|| ui.resolve_rect_scaled(viewport_w, viewport_h, ref_size));
        let elem_scale = ui.ui_scale.max(0.01);
        let (x, y, w, h) = if (elem_scale - 1.0).abs() > 1e-4 {
            let cx = rx + rw * 0.5;
            let cy = ry + rh * 0.5;
            let sw = rw * elem_scale;
            let sh = rh * elem_scale;
            (cx - sw * 0.5, cy - sh * 0.5, sw, sh)
        } else {
            (rx, ry, rw, rh)
        };
        let clip_rect = clip_rects.get(eid).copied();
        let z = (idx as f32) * 0.1 - 50.0;

        match &ui.kind {
            UiKind::Panel {
                color,
                border_color,
                border_width,
                corner_radius,
                texture,
                pixel_art,
                nine_slice,
                shadow_color,
                shadow_offset,
                gradient_bottom_color,
                chamfer,
            } => {
                if let Some(sc) = shadow_color
                    && sc[3] > 0.004
                {
                    let sh_start = indices.len() as u32;
                    let sx = x + shadow_offset[0] * ui_scale;
                    let sy = y + shadow_offset[1] * ui_scale;
                    if *chamfer > 0.5 {
                        push_ui_chamfered_rect(
                            &mut vertices,
                            &mut indices,
                            sx,
                            sy,
                            w,
                            h,
                            z - 0.005,
                            *chamfer * ui_scale,
                            *sc,
                            None,
                        );
                    } else {
                        push_ui_rounded_rect(
                            &mut vertices,
                            &mut indices,
                            sx,
                            sy,
                            w,
                            h,
                            z - 0.005,
                            *corner_radius * ui_scale,
                            *sc,
                        );
                    }
                    push_ui_batch(
                        &mut batches,
                        sh_start,
                        indices.len() as u32 - sh_start,
                        UiBatchTex::White,
                        clip_rect,
                    );
                }
                let start = indices.len() as u32;
                let tex = if let Some(tp) = texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some(slice) = nine_slice {
                        let tex_size = textures.texture_dimensions(
                            world.project_root.as_deref(),
                            world.asset_pack.as_deref(),
                            tp,
                        );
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
                            tex_size,
                            *color,
                            ui_scale,
                        );
                    } else {
                        push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, *color);
                    }
                    UiBatchTex::Image(tp.to_string(), *pixel_art)
                } else {
                    let bw = *border_width * ui_scale;
                    let ch = *chamfer * ui_scale;
                    let cr = *corner_radius * ui_scale;
                    let bot = *gradient_bottom_color;
                    if ch > 0.5 {
                        if bw > 0.0 {
                            push_ui_chamfered_rect(
                                &mut vertices,
                                &mut indices,
                                x,
                                y,
                                w,
                                h,
                                z,
                                ch,
                                *border_color,
                                None,
                            );
                            let iw = (w - bw * 2.0).max(0.0);
                            let ih = (h - bw * 2.0).max(0.0);
                            push_ui_chamfered_rect(
                                &mut vertices,
                                &mut indices,
                                x + bw,
                                y + bw,
                                iw,
                                ih,
                                z + 0.01,
                                (ch - bw * 0.7).max(0.0),
                                *color,
                                bot,
                            );
                        } else {
                            push_ui_chamfered_rect(
                                &mut vertices,
                                &mut indices,
                                x,
                                y,
                                w,
                                h,
                                z,
                                ch,
                                *color,
                                bot,
                            );
                        }
                    } else if bw > 0.0 {
                        push_ui_rounded_rect(
                            &mut vertices,
                            &mut indices,
                            x,
                            y,
                            w,
                            h,
                            z,
                            cr,
                            *border_color,
                        );
                        let iw = (w - bw * 2.0).max(0.0);
                        let ih = (h - bw * 2.0).max(0.0);
                        push_ui_rounded_rect_grad(
                            &mut vertices,
                            &mut indices,
                            x + bw,
                            y + bw,
                            iw,
                            ih,
                            z + 0.01,
                            (cr - bw).max(0.0),
                            *color,
                            bot,
                        );
                    } else {
                        push_ui_rounded_rect_grad(
                            &mut vertices,
                            &mut indices,
                            x,
                            y,
                            w,
                            h,
                            z,
                            cr,
                            *color,
                            bot,
                        );
                    }
                    UiBatchTex::White
                };
                push_ui_batch(
                    &mut batches,
                    start,
                    indices.len() as u32 - start,
                    tex,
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
                corner_radius,
                border_color,
                border_width,
                pressed_color,
                ..
            } => {
                let hovered = world.playing && mx >= x && mx <= x + w && my >= y && my <= y + h;
                let pressed = hovered && world.input.is_mouse_down("left");
                let bg = if let Some(m) = motion {
                    let highlight = lerp_lin_rgba(*color, *hover_color, m.highlight());
                    lerp_lin_rgba(highlight, pressed_color.unwrap_or(*hover_color), m.press())
                } else if pressed {
                    pressed_color.unwrap_or(*hover_color)
                } else if hovered || world.focused_ui_id == Some(*eid) {
                    *hover_color
                } else {
                    *color
                };
                let bg_start = indices.len() as u32;
                let tex = if let Some(tp) = texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    if let Some(slice) = nine_slice {
                        let tex_size = textures.texture_dimensions(
                            world.project_root.as_deref(),
                            world.asset_pack.as_deref(),
                            tp,
                        );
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
                            tex_size,
                            bg,
                            ui_scale,
                        );
                    } else {
                        push_ui_rect(&mut vertices, &mut indices, x, y, w, h, z, bg);
                    }
                    UiBatchTex::Image(tp.to_string(), *pixel_art)
                } else {
                    let bw = *border_width * ui_scale;
                    let cr = *corner_radius * ui_scale;
                    if bw > 0.0 {
                        push_ui_rounded_rect(
                            &mut vertices,
                            &mut indices,
                            x,
                            y,
                            w,
                            h,
                            z,
                            cr,
                            *border_color,
                        );
                        push_ui_rounded_rect(
                            &mut vertices,
                            &mut indices,
                            x + bw,
                            y + bw,
                            (w - bw * 2.0).max(0.0),
                            (h - bw * 2.0).max(0.0),
                            z + 0.01,
                            (cr - bw).max(0.0),
                            bg,
                        );
                    } else {
                        push_ui_rounded_rect(&mut vertices, &mut indices, x, y, w, h, z, cr, bg);
                    }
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
                shadow_color,
                shadow_offset,
                outline_color,
                outline_width,
            } => {
                if !text.is_empty() && *visible_chars != Some(0) {
                    let scaled_font = *font_size * ui_scale;
                    let sx = shadow_offset[0] * ui_scale;
                    let sy = shadow_offset[1] * ui_scale;
                    let ow = (*outline_width * ui_scale).clamp(0.0, 8.0);
                    let outline_dirs: [(f32, f32); 8] = [
                        (1.0, 0.0),
                        (-1.0, 0.0),
                        (0.0, 1.0),
                        (0.0, -1.0),
                        (0.707, 0.707),
                        (-0.707, 0.707),
                        (0.707, -0.707),
                        (-0.707, -0.707),
                    ];
                    if text.contains("[color=") {
                        let spans = parse_rich_text(text, *color);
                        if let Some(sc) = shadow_color
                            && sc[3] > 0.004
                        {
                            let shadow_spans: Vec<flopr_core::RichTextSpan> = spans
                                .iter()
                                .map(|sp| flopr_core::RichTextSpan {
                                    text: sp.text.clone(),
                                    color: *sc,
                                })
                                .collect();
                            if let Some((font_key, atlas)) =
                                resolve_ttf_font(world, ttf_fonts, font.as_deref())
                            {
                                let start = indices.len() as u32;
                                push_ttf_rich_spans(
                                    &mut vertices,
                                    &mut indices,
                                    atlas,
                                    x + sx,
                                    y + sy,
                                    z - 0.005,
                                    w,
                                    &shadow_spans,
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
                                    x + sx,
                                    y + sy,
                                    z - 0.005,
                                    w,
                                    &shadow_spans,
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
                        }
                        if let Some(oc) = outline_color
                            && oc[3] > 0.004
                            && ow > 0.05
                        {
                            let outline_spans: Vec<flopr_core::RichTextSpan> = spans
                                .iter()
                                .map(|sp| flopr_core::RichTextSpan {
                                    text: sp.text.clone(),
                                    color: *oc,
                                })
                                .collect();
                            if let Some((font_key, atlas)) =
                                resolve_ttf_font(world, ttf_fonts, font.as_deref())
                            {
                                let start = indices.len() as u32;
                                for (dx, dy) in outline_dirs {
                                    push_ttf_rich_spans(
                                        &mut vertices,
                                        &mut indices,
                                        atlas,
                                        x + dx * ow,
                                        y + dy * ow,
                                        z - 0.003,
                                        w,
                                        &outline_spans,
                                        scaled_font,
                                        *align,
                                        *wrap,
                                        *visible_chars,
                                    );
                                }
                                push_ui_batch(
                                    &mut batches,
                                    start,
                                    indices.len() as u32 - start,
                                    UiBatchTex::TtfFont(font_key),
                                    clip_rect,
                                );
                            } else {
                                let start = indices.len() as u32;
                                for (dx, dy) in outline_dirs {
                                    push_bitmap_rich_spans(
                                        &mut vertices,
                                        &mut indices,
                                        x + dx * ow,
                                        y + dy * ow,
                                        z - 0.003,
                                        w,
                                        &outline_spans,
                                        scaled_font,
                                        *align,
                                        *wrap,
                                        *visible_chars,
                                    );
                                }
                                push_ui_batch(
                                    &mut batches,
                                    start,
                                    indices.len() as u32 - start,
                                    UiBatchTex::Font,
                                    clip_rect,
                                );
                            }
                        }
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
                        if let Some(sc) = shadow_color
                            && sc[3] > 0.004
                        {
                            let sh_start = indices.len() as u32;
                            push_ttf_text_aligned(
                                &mut vertices,
                                &mut indices,
                                atlas,
                                x + sx,
                                y + sy,
                                z - 0.005,
                                w,
                                text,
                                scaled_font,
                                *sc,
                                *align,
                                *wrap,
                                *visible_chars,
                            );
                            push_ui_batch(
                                &mut batches,
                                sh_start,
                                indices.len() as u32 - sh_start,
                                UiBatchTex::TtfFont(font_key.clone()),
                                clip_rect,
                            );
                        }
                        if let Some(oc) = outline_color
                            && oc[3] > 0.004
                            && ow > 0.05
                        {
                            let ol_start = indices.len() as u32;
                            for (dx, dy) in outline_dirs {
                                push_ttf_text_aligned(
                                    &mut vertices,
                                    &mut indices,
                                    atlas,
                                    x + dx * ow,
                                    y + dy * ow,
                                    z - 0.003,
                                    w,
                                    text,
                                    scaled_font,
                                    *oc,
                                    *align,
                                    *wrap,
                                    *visible_chars,
                                );
                            }
                            push_ui_batch(
                                &mut batches,
                                ol_start,
                                indices.len() as u32 - ol_start,
                                UiBatchTex::TtfFont(font_key.clone()),
                                clip_rect,
                            );
                        }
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
                        if let Some(sc) = shadow_color
                            && sc[3] > 0.004
                        {
                            let sh_start = indices.len() as u32;
                            push_ui_text_aligned(
                                &mut vertices,
                                &mut indices,
                                x + sx,
                                y + sy,
                                z - 0.005,
                                w,
                                text,
                                scaled_font,
                                *sc,
                                *align,
                                *wrap,
                                *visible_chars,
                            );
                            push_ui_batch(
                                &mut batches,
                                sh_start,
                                indices.len() as u32 - sh_start,
                                UiBatchTex::Font,
                                clip_rect,
                            );
                        }
                        if let Some(oc) = outline_color
                            && oc[3] > 0.004
                            && ow > 0.05
                        {
                            let ol_start = indices.len() as u32;
                            for (dx, dy) in outline_dirs {
                                push_ui_text_aligned(
                                    &mut vertices,
                                    &mut indices,
                                    x + dx * ow,
                                    y + dy * ow,
                                    z - 0.003,
                                    w,
                                    text,
                                    scaled_font,
                                    *oc,
                                    *align,
                                    *wrap,
                                    *visible_chars,
                                );
                            }
                            push_ui_batch(
                                &mut batches,
                                ol_start,
                                indices.len() as u32 - ol_start,
                                UiBatchTex::Font,
                                clip_rect,
                            );
                        }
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
                    let tex_size = textures.texture_dimensions(
                        world.project_root.as_deref(),
                        world.asset_pack.as_deref(),
                        texture,
                    );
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
                        tex_size,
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
        if world.focused_ui_id == Some(*eid) && ui.show_focus_ring && resolved.contains_key(eid) {
            let f_start = indices.len() as u32;
            let t = (2.0 * ui_scale).max(1.5);
            let fc = ui.focus_color.unwrap_or([1.0, 0.88, 0.25, 0.95]);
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
        if let Some(m) = motion {
            let opacity = m.opacity();
            let press = if matches!(ui.kind, UiKind::Button { .. }) { m.press() } else { 0.0 };
            if opacity < 1.0 || press > 0.0 {
                let center = [x + w * 0.5, y + h * 0.5];
                for vertex in &mut vertices[vertex_start..] {
                    vertex.color[3] *= opacity;
                    for (coord, pivot) in vertex.position[..2].iter_mut().zip(center) {
                        *coord += (pivot - *coord) * 0.035 * press;
                    }
                }
            }
        }
    }

    if let Some((mut col, alpha)) = world.scene_transition_overlay()
        && alpha > 0.001
    {
        col[3] = (col[3] * alpha).clamp(0.0, 1.0);
        let t_start = indices.len() as u32;
        push_ui_rect(
            &mut vertices,
            &mut indices,
            0.0,
            0.0,
            viewport_w,
            viewport_h,
            99.0,
            col,
        );
        push_ui_batch(
            &mut batches,
            t_start,
            indices.len() as u32 - t_start,
            UiBatchTex::White,
            None,
        );
    }

    let ov = &world.screen_overlay;
    if ov.letterbox_height > 0.001 {
        let bar_h = (viewport_h * ov.letterbox_height.clamp(0.0, 0.25)).round();
        let lb_start = indices.len() as u32;
        push_ui_rect(
            &mut vertices,
            &mut indices,
            0.0,
            0.0,
            viewport_w,
            bar_h,
            97.0,
            ov.letterbox_color,
        );
        push_ui_rect(
            &mut vertices,
            &mut indices,
            0.0,
            (viewport_h - bar_h).max(0.0),
            viewport_w,
            bar_h,
            97.0,
            ov.letterbox_color,
        );
        push_ui_batch(
            &mut batches,
            lb_start,
            indices.len() as u32 - lb_start,
            UiBatchTex::White,
            None,
        );
    }
    if ov.wipe_progress > 0.001 {
        let p = ov.wipe_progress.clamp(0.0, 1.0);
        let (wx, wy, ww, wh) = match ov.wipe_direction % 4 {
            1 => (viewport_w * (1.0 - p), 0.0, viewport_w * p, viewport_h),
            2 => (0.0, 0.0, viewport_w, viewport_h * p),
            3 => (0.0, viewport_h * (1.0 - p), viewport_w, viewport_h * p),
            _ => (0.0, 0.0, viewport_w * p, viewport_h),
        };
        let w_start = indices.len() as u32;
        push_ui_rect(&mut vertices, &mut indices, wx, wy, ww, wh, 98.0, ov.wipe_color);
        push_ui_batch(
            &mut batches,
            w_start,
            indices.len() as u32 - w_start,
            UiBatchTex::White,
            None,
        );
    }
    if ov.fade_alpha > 0.001 {
        let mut fcol = ov.fade_color;
        fcol[3] = (fcol[3] * ov.fade_alpha).clamp(0.0, 1.0);
        let f_start = indices.len() as u32;
        push_ui_rect(
            &mut vertices,
            &mut indices,
            0.0,
            0.0,
            viewport_w,
            viewport_h,
            98.5,
            fcol,
        );
        push_ui_batch(
            &mut batches,
            f_start,
            indices.len() as u32 - f_start,
            UiBatchTex::White,
            None,
        );
    }

    (vertices, indices, batches)
}

fn lerp_lin_rgba(top: [f32; 4], bot: [f32; 4], t: f32) -> [f32; 4] {
    let u = t.clamp(0.0, 1.0);
    [
        top[0] + (bot[0] - top[0]) * u,
        top[1] + (bot[1] - top[1]) * u,
        top[2] + (bot[2] - top[2]) * u,
        top[3] + (bot[3] - top[3]) * u,
    ]
}

#[allow(clippy::too_many_arguments)]
fn push_ui_rounded_rect(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    radius: f32,
    color: [f32; 4],
) {
    push_ui_rounded_rect_grad(vertices, indices, x, y, w, h, z, radius, color, None);
}

#[allow(clippy::too_many_arguments)]
fn push_ui_rounded_rect_grad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    radius: f32,
    color: [f32; 4],
    bottom_color: Option<[f32; 4]>,
) {
    if radius <= 0.5 && bottom_color.is_none() || w <= 1.0 || h <= 1.0 {
        push_ui_rect(vertices, indices, x, y, w, h, z, color);
        return;
    }
    let top_lin = crate::types::srgb_rgba_to_linear(color);
    let bot_lin = bottom_color.map(crate::types::srgb_rgba_to_linear).unwrap_or(top_lin);
    if radius <= 0.5 {
        let base = vertices.len() as u32;
        for (px, py, u, v, c) in [
            (x, y, 0.0, 0.0, top_lin),
            (x + w, y, 1.0, 0.0, top_lin),
            (x + w, y + h, 1.0, 1.0, bot_lin),
            (x, y + h, 0.0, 1.0, bot_lin),
        ] {
            vertices.push(Vertex {
                position: [px, py, z],
                normal: [0.0, 0.0, 1.0],
                color: c,
                lit: 0.0,
                uv: [u, v],
                shader_params: [0.0; 4],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    let segs = 6usize;
    let mut ring: Vec<[f32; 2]> = Vec::with_capacity(segs * 4 + 4);
    let corners = [
        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0),
        (x + w - r, y + h - r, 0.0, std::f32::consts::FRAC_PI_2),
        (x + r, y + h - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (x + r, y + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    for (cx, cy, a0, a1) in corners {
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            ring.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
    }
    let center_idx = vertices.len() as u32;
    let mid_lin = lerp_lin_rgba(top_lin, bot_lin, 0.5);
    vertices.push(Vertex {
        position: [x + w * 0.5, y + h * 0.5, z],
        normal: [0.0, 0.0, 1.0],
        color: mid_lin,
        lit: 0.0,
        uv: [0.5, 0.5],
        shader_params: [0.0; 4],
    });
    for pt in &ring {
        let vy = ((pt[1] - y) / h.max(1.0)).clamp(0.0, 1.0);
        vertices.push(Vertex {
            position: [pt[0], pt[1], z],
            normal: [0.0, 0.0, 1.0],
            color: lerp_lin_rgba(top_lin, bot_lin, vy),
            lit: 0.0,
            uv: [0.5, 0.5],
            shader_params: [0.0; 4],
        });
    }
    let n = ring.len() as u32;
    for i in 0..n {
        let next = (i + 1) % n;
        indices.extend_from_slice(&[center_idx, center_idx + 1 + i, center_idx + 1 + next]);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ui_chamfered_rect(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    chamfer: f32,
    color: [f32; 4],
    bottom_color: Option<[f32; 4]>,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let c = chamfer.min(w * 0.45).min(h * 0.45).max(0.0);
    let top_lin = crate::types::srgb_rgba_to_linear(color);
    let bot_lin = bottom_color.map(crate::types::srgb_rgba_to_linear).unwrap_or(top_lin);
    let mid_lin = lerp_lin_rgba(top_lin, bot_lin, 0.5);
    let pts = [
        [x + c, y],
        [x + w - c, y],
        [x + w, y + c],
        [x + w, y + h - c],
        [x + w - c, y + h],
        [x + c, y + h],
        [x, y + h - c],
        [x, y + c],
    ];
    let center_idx = vertices.len() as u32;
    vertices.push(Vertex {
        position: [x + w * 0.5, y + h * 0.5, z],
        normal: [0.0, 0.0, 1.0],
        color: mid_lin,
        lit: 0.0,
        uv: [0.5, 0.5],
        shader_params: [0.0; 4],
    });
    for pt in &pts {
        let vy = ((pt[1] - y) / h.max(1.0)).clamp(0.0, 1.0);
        vertices.push(Vertex {
            position: [pt[0], pt[1], z],
            normal: [0.0, 0.0, 1.0],
            color: lerp_lin_rgba(top_lin, bot_lin, vy),
            lit: 0.0,
            uv: [0.5, 0.5],
            shader_params: [0.0; 4],
        });
    }
    for i in 0..8u32 {
        let next = (i + 1) % 8;
        indices.extend_from_slice(&[center_idx, center_idx + 1 + i, center_idx + 1 + next]);
    }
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
    tex_size: Option<[u32; 2]>,
    color: [f32; 4],
    ui_scale: f32,
) {
    let cw = w.abs().max(0.01);
    let ch = h.abs().max(0.01);
    let ([sl, st, sr, sb], [u_l, v_t, u_r, v_b]) =
        compute_nine_slice_splits(slice, [cw, ch], ui_scale, uv_bounds, tex_size);

    let xs = [x, x + sl, x + cw - sr, x + cw];
    let ys = [y, y + st, y + ch - sb, y + ch];

    let [u0, u1, v0, v1] = uv_bounds;
    let du = u1 - u0;
    let dv = v1 - v0;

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

pub(crate) fn build_loading_overlay_geometry(
    world: &EngineWorld,
    viewport_w: f32,
    viewport_h: f32,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    state: &LoadingOverlayState<'_>,
) -> (Vec<Vertex>, Vec<u32>, Vec<UiBatch>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut batches = Vec::new();

    let alpha = state.overlay_alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return (vertices, indices, batches);
    }
    let cfg = state.config;
    let vw = viewport_w.max(1.0);
    let vh = viewport_h.max(1.0);
    let cx = vw * 0.5;
    let cy = vh * 0.5;

    if !state.clear_background {
        let start = indices.len() as u32;
        let mut bg = cfg.background_color;
        bg[3] = (bg[3] * alpha).clamp(0.0, 1.0);
        push_ui_rect(&mut vertices, &mut indices, 0.0, 0.0, vw, vh, -60.0, bg);
        push_ui_batch(
            &mut batches,
            start,
            indices.len() as u32 - start,
            UiBatchTex::White,
            None,
        );
    }

    let min_dim = vw.min(vh);
    let base_logo = (min_dim * 0.22).clamp(72.0, 168.0);
    let t_in = (state.elapsed / 0.28).clamp(0.0, 1.0);
    let ease_in = 1.0 - (1.0 - t_in).powi(3);
    let scale = 0.86 + 0.14 * ease_in;
    let logo_size = base_logo * scale;
    let float_y = (state.elapsed * 2.6).sin() * 2.5;
    let has_logo = match cfg.logo_mode {
        StartupLogoMode::EngineLogo => true,
        StartupLogoMode::CustomImage => cfg
            .custom_logo_path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty()),
        StartupLogoMode::None => false,
    };

    let content_offset_y = if has_logo { -48.0 } else { -12.0 };
    let logo_cx = cx;
    let logo_cy = cy + content_offset_y + float_y;

    let pulse = 0.5 + 0.5 * (state.elapsed * 2.5).sin();
    let accent = cfg.accent_color;

    if has_logo {
        let halo_start = indices.len() as u32;
        for step in 0..7 {
            let frac = step as f32 / 6.0;
            let r = logo_size * (0.48 + 0.42 * frac + 0.04 * pulse);
            let a = (1.0 - frac * 0.72) * 0.028 * alpha * ease_in;
            push_ui_rounded_rect(
                &mut vertices,
                &mut indices,
                logo_cx - r,
                logo_cy - r,
                r * 2.0,
                r * 2.0,
                -56.0 + frac,
                r,
                [accent[0], accent[1], accent[2], a],
            );
        }
        push_ui_batch(
            &mut batches,
            halo_start,
            indices.len() as u32 - halo_start,
            UiBatchTex::White,
            None,
        );

        let logo_tex = match cfg.logo_mode {
            StartupLogoMode::EngineLogo => UiBatchTex::BrandLogo,
            StartupLogoMode::CustomImage => UiBatchTex::Image(
                cfg.custom_logo_path.clone().unwrap_or_default(),
                false,
            ),
            StartupLogoMode::None => UiBatchTex::White,
        };
        let logo_start = indices.len() as u32;
        let logo_col = [1.0, 1.0, 1.0, alpha * ease_in];
        push_ui_rect(
            &mut vertices,
            &mut indices,
            logo_cx - logo_size * 0.5,
            logo_cy - logo_size * 0.5,
            logo_size,
            logo_size,
            -50.0,
            logo_col,
        );
        push_ui_batch(
            &mut batches,
            logo_start,
            indices.len() as u32 - logo_start,
            logo_tex,
            None,
        );
    }

    let mut cursor_y = if has_logo {
        cy + content_offset_y + base_logo * 0.5 + 18.0
    } else {
        cy - 28.0
    };

    let ttf_key = resolve_ttf_font(world, ttf_fonts, Some("system")).map(|(k, _)| k);

    if cfg.show_title && !state.title.trim().is_empty() {
        let title_col = [0.93, 0.94, 0.98, alpha];
        let text_start = indices.len() as u32;
        let box_w = (vw * 0.8).max(200.0);
        let box_x = cx - box_w * 0.5;
        let batch_tex = if let Some(key) = ttf_key.as_deref()
            && let Some(gf) = ttf_fonts.get_mut(key)
        {
            push_ttf_text_aligned(
                &mut vertices,
                &mut indices,
                &mut gf.atlas,
                box_x,
                cursor_y,
                -45.0,
                box_w,
                state.title,
                26.0,
                title_col,
                UiTextAlign::Center,
                false,
                None,
            );
            UiBatchTex::TtfFont(key.to_string())
        } else {
            push_ui_text_aligned(
                &mut vertices,
                &mut indices,
                box_x,
                cursor_y,
                -45.0,
                box_w,
                state.title,
                20.0,
                title_col,
                UiTextAlign::Center,
                false,
                None,
            );
            UiBatchTex::Font
        };
        push_ui_batch(
            &mut batches,
            text_start,
            indices.len() as u32 - text_start,
            batch_tex,
            None,
        );
        cursor_y += 34.0;
    }

    let status_text = cfg
        .subtitle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(state.stage_label);
    if !status_text.trim().is_empty() {
        let sub_col = [0.63, 0.67, 0.77, alpha * 0.92];
        let text_start = indices.len() as u32;
        let box_w = (vw * 0.8).max(200.0);
        let box_x = cx - box_w * 0.5;
        let batch_tex = if let Some(key) = ttf_key.as_deref()
            && let Some(gf) = ttf_fonts.get_mut(key)
        {
            push_ttf_text_aligned(
                &mut vertices,
                &mut indices,
                &mut gf.atlas,
                box_x,
                cursor_y,
                -45.0,
                box_w,
                status_text,
                14.0,
                sub_col,
                UiTextAlign::Center,
                false,
                None,
            );
            UiBatchTex::TtfFont(key.to_string())
        } else {
            push_ui_text_aligned(
                &mut vertices,
                &mut indices,
                box_x,
                cursor_y,
                -45.0,
                box_w,
                status_text,
                12.0,
                sub_col,
                UiTextAlign::Center,
                false,
                None,
            );
            UiBatchTex::Font
        };
        push_ui_batch(
            &mut batches,
            text_start,
            indices.len() as u32 - text_start,
            batch_tex,
            None,
        );
        cursor_y += 26.0;
    }

    if cfg.show_progress_bar {
        let bar_w = (vw * 0.42).clamp(180.0, 300.0);
        let bar_h = 6.0;
        let bar_x = cx - bar_w * 0.5;
        let bar_y = cursor_y + 4.0;
        let prog = state.progress.clamp(0.0, 1.0);

        let bar_start = indices.len() as u32;
        push_ui_rounded_rect(
            &mut vertices,
            &mut indices,
            bar_x - 1.0,
            bar_y - 1.0,
            bar_w + 2.0,
            bar_h + 2.0,
            -46.0,
            4.0,
            [0.24, 0.28, 0.38, 0.7 * alpha],
        );
        push_ui_rounded_rect(
            &mut vertices,
            &mut indices,
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            -45.5,
            3.0,
            [0.10, 0.12, 0.18, 0.92 * alpha],
        );
        let fill_w = (bar_w * prog).max(if prog > 0.0 { 8.0 } else { 0.0 });
        if fill_w > 0.5 {
            push_ui_rounded_rect(
                &mut vertices,
                &mut indices,
                bar_x,
                bar_y,
                fill_w,
                bar_h,
                -45.0,
                3.0,
                [accent[0], accent[1], accent[2], accent[3] * alpha],
            );
            if prog < 0.995 && fill_w > 24.0 {
                let sweep = ((state.elapsed * 1.4).fract() * (fill_w - 18.0)).max(0.0);
                push_ui_rounded_rect(
                    &mut vertices,
                    &mut indices,
                    bar_x + sweep,
                    bar_y + 0.5,
                    18.0,
                    bar_h - 1.0,
                    -44.5,
                    2.5,
                    [0.95, 0.97, 1.0, 0.45 * alpha],
                );
            }
        }
        push_ui_batch(
            &mut batches,
            bar_start,
            indices.len() as u32 - bar_start,
            UiBatchTex::White,
            None,
        );
    }

    (vertices, indices, batches)
}
