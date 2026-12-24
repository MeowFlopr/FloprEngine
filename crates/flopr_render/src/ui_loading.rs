//! Startup and scene-transition loading overlay geometry with anti-banded animations.

use crate::types::{GpuTtfFont, LoadingOverlayState, UiBatch, UiBatchTex, Vertex, srgb_rgba_to_linear};
use crate::ui_pass::{
    push_ttf_text_aligned, push_ui_batch, push_ui_rect, push_ui_rounded_rect, push_ui_text_aligned,
    resolve_ttf_font,
};
use flopr_core::{EngineWorld, StartupAnimationStyle, StartupLogoMode, UiTextAlign};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

const MORPH_SEGMENTS: usize = 96;
const GLOW_SEGMENTS: usize = 64;

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

#[inline]
fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

#[inline]
fn srgb_luminance(c: [f32; 4]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[inline]
fn mix_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        a[3] + (b[3] - a[3]) * k,
    ]
}

#[inline]
fn with_alpha(c: [f32; 4], alpha: f32) -> [f32; 4] {
    [c[0], c[1], c[2], (c[3] * alpha).clamp(0.0, 1.0)]
}

#[inline]
fn push_vert_srgb(vertices: &mut Vec<Vertex>, x: f32, y: f32, z: f32, srgb: [f32; 4]) {
    // INVARIANT: Direct vertex writes bypass `push_ui_*` helpers, so convert sRGB -> linear once here.
    vertices.push(Vertex {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        color: srgb_rgba_to_linear(srgb),
        lit: 0.0,
        uv: [0.0, 0.0],
        shader_params: [0.0; 4],
    });
}

fn has_display_logo(state: &LoadingOverlayState<'_>) -> bool {
    match state.config.logo_mode {
        StartupLogoMode::EngineLogo => true,
        StartupLogoMode::CustomImage => state
            .config
            .custom_logo_path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty()),
        StartupLogoMode::None => false,
    }
}

fn push_smooth_radial_glow(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    cx: f32,
    cy: f32,
    z: f32,
    radius: f32,
    srgb: [f32; 4],
    peak_alpha: f32,
) {
    if radius <= 1.0 || peak_alpha <= 0.001 {
        return;
    }
    let stops = [
        (0.0_f32, peak_alpha),
        (0.32, peak_alpha * 0.56),
        (0.68, peak_alpha * 0.16),
        (1.0, 0.0),
    ];

    let center_idx = vertices.len() as u32;
    push_vert_srgb(vertices, cx, cy, z, [srgb[0], srgb[1], srgb[2], stops[0].1]);

    let mut ring_starts = [0u32; 3];
    for (ring_i, &(frac, a)) in stops[1..].iter().enumerate() {
        ring_starts[ring_i] = vertices.len() as u32;
        let r = radius * frac;
        let col = [srgb[0], srgb[1], srgb[2], a];
        for i in 0..GLOW_SEGMENTS {
            let theta = (i as f32 / GLOW_SEGMENTS as f32) * TAU;
            push_vert_srgb(
                vertices,
                cx + theta.cos() * r,
                cy + theta.sin() * r,
                z,
                col,
            );
        }
    }

    for i in 0..GLOW_SEGMENTS {
        let next = (i + 1) % GLOW_SEGMENTS;
        indices.extend_from_slice(&[
            center_idx,
            ring_starts[0] + i as u32,
            ring_starts[0] + next as u32,
        ]);
    }
    for ring_i in 0..2 {
        let r0 = ring_starts[ring_i];
        let r1 = ring_starts[ring_i + 1];
        for i in 0..GLOW_SEGMENTS {
            let next = (i + 1) % GLOW_SEGMENTS;
            let i0 = r0 + i as u32;
            let i1 = r0 + next as u32;
            let o0 = r1 + i as u32;
            let o1 = r1 + next as u32;
            indices.extend_from_slice(&[i0, o0, o1, i0, o1, i1]);
        }
    }
}

fn superellipse_r(theta: f32, power: f32) -> f32 {
    let c = theta.cos().abs().powf(power);
    let s = theta.sin().abs().powf(power);
    let sum = (c + s).max(1e-5);
    sum.powf(-1.0 / power)
}

fn shape_radius(shape_idx: usize, theta: f32) -> f32 {
    match shape_idx & 3 {
        0 => superellipse_r(theta, 4.2) * 0.94,
        1 => 0.88 + 0.14 * (theta * 4.0).cos(),
        2 => 0.95 + 0.045 * (theta * 8.0 + PI / 8.0).cos(),
        _ => superellipse_r(theta - FRAC_PI_4, 2.8) * 1.0,
    }
}

fn morph_radius(theta: f32, phase: f32) -> f32 {
    let wrapped = phase.rem_euclid(4.0);
    let idx = wrapped.floor() as usize;
    let frac = wrapped - wrapped.floor();
    // Hold briefly near each canonical form before gliding smoothly to the next.
    let hold_blend = if frac < 0.25 {
        0.0
    } else {
        ease_in_out_cubic((frac - 0.25) / 0.75)
    };
    let r0 = shape_radius(idx, theta);
    let r1 = shape_radius(idx + 1, theta);
    r0 + (r1 - r0) * hold_blend
}

#[allow(clippy::too_many_arguments)]
fn push_morph_polygon_filled(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    cx: f32,
    cy: f32,
    z: f32,
    radius: f32,
    phase: f32,
    rotation: f32,
    center_srgb: [f32; 4],
    edge_srgb: [f32; 4],
) {
    if radius <= 1.0 || (center_srgb[3] <= 0.001 && edge_srgb[3] <= 0.001) {
        return;
    }
    let aa_px = 1.6;
    let center_idx = vertices.len() as u32;
    push_vert_srgb(vertices, cx, cy, z, center_srgb);

    let inner_start = vertices.len() as u32;
    for i in 0..MORPH_SEGMENTS {
        let theta = (i as f32 / MORPH_SEGMENTS as f32) * TAU;
        let r = morph_radius(theta, phase) * radius;
        let ang = theta + rotation;
        push_vert_srgb(vertices, cx + ang.cos() * r, cy + ang.sin() * r, z, edge_srgb);
    }

    let aa_start = vertices.len() as u32;
    let aa_col = [edge_srgb[0], edge_srgb[1], edge_srgb[2], 0.0];
    for i in 0..MORPH_SEGMENTS {
        let theta = (i as f32 / MORPH_SEGMENTS as f32) * TAU;
        let r = morph_radius(theta, phase) * radius + aa_px;
        let ang = theta + rotation;
        push_vert_srgb(vertices, cx + ang.cos() * r, cy + ang.sin() * r, z, aa_col);
    }

    for i in 0..MORPH_SEGMENTS {
        let next = (i + 1) % MORPH_SEGMENTS;
        let i0 = inner_start + i as u32;
        let i1 = inner_start + next as u32;
        let a0 = aa_start + i as u32;
        let a1 = aa_start + next as u32;
        indices.extend_from_slice(&[center_idx, i0, i1, i0, a0, a1, i0, a1, i1]);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_morph_polygon_stroke(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    cx: f32,
    cy: f32,
    z: f32,
    radius: f32,
    thickness: f32,
    phase: f32,
    rotation: f32,
    base_srgb: [f32; 4],
    highlight_srgb: [f32; 4],
    highlight_angle: f32,
) {
    if radius <= 1.0 || thickness <= 0.25 || (base_srgb[3] <= 0.001 && highlight_srgb[3] <= 0.001)
    {
        return;
    }
    let half_t = thickness * 0.5;
    let aa = 1.0;
    let ring_offsets = [-(half_t + aa), -half_t, half_t, half_t + aa];
    let ring_alpha_scale = [0.0_f32, 1.0, 1.0, 0.0];

    let mut starts = [0u32; 4];
    for (ring_i, (&dr, &a_scale)) in ring_offsets.iter().zip(ring_alpha_scale.iter()).enumerate() {
        starts[ring_i] = vertices.len() as u32;
        for i in 0..MORPH_SEGMENTS {
            let theta = (i as f32 / MORPH_SEGMENTS as f32) * TAU;
            let r = (morph_radius(theta, phase) * radius + dr).max(0.5);
            let ang = theta + rotation;
            let spec = (0.5 + 0.5 * (ang - highlight_angle).cos()).powi(6);
            let col = mix_rgba(base_srgb, highlight_srgb, spec);
            push_vert_srgb(
                vertices,
                cx + ang.cos() * r,
                cy + ang.sin() * r,
                z,
                [col[0], col[1], col[2], col[3] * a_scale],
            );
        }
    }

    for ring_i in 0..3 {
        let r0 = starts[ring_i];
        let r1 = starts[ring_i + 1];
        for i in 0..MORPH_SEGMENTS {
            let next = (i + 1) % MORPH_SEGMENTS;
            let a0 = r0 + i as u32;
            let a1 = r0 + next as u32;
            let b0 = r1 + i as u32;
            let b1 = r1 + next as u32;
            indices.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
    }
}

fn push_horizontal_gradient_quad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    left_srgb: [f32; 4],
    right_srgb: [f32; 4],
) {
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let base = vertices.len() as u32;
    push_vert_srgb(vertices, x0, y0, z, left_srgb);
    push_vert_srgb(vertices, x1, y0, z, right_srgb);
    push_vert_srgb(vertices, x1, y1, z, right_srgb);
    push_vert_srgb(vertices, x0, y1, z, left_srgb);
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_vertical_gradient_quad(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z: f32,
    top_srgb: [f32; 4],
    bottom_srgb: [f32; 4],
) {
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let base = vertices.len() as u32;
    push_vert_srgb(vertices, x0, y0, z, top_srgb);
    push_vert_srgb(vertices, x1, y0, z, top_srgb);
    push_vert_srgb(vertices, x1, y1, z, bottom_srgb);
    push_vert_srgb(vertices, x0, y1, z, bottom_srgb);
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_vignette(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    vw: f32,
    vh: f32,
    z: f32,
    edge_alpha: f32,
) {
    if edge_alpha <= 0.002 {
        return;
    }
    let dark = [0.0, 0.0, 0.0, edge_alpha];
    let clear = [0.0, 0.0, 0.0, 0.0];
    let vy = (vh * 0.34).max(32.0);
    let vx = (vw * 0.28).max(32.0);

    push_vertical_gradient_quad(vertices, indices, 0.0, vw, 0.0, vy, z, dark, clear);
    push_vertical_gradient_quad(vertices, indices, 0.0, vw, vh - vy, vh, z, clear, dark);
    push_horizontal_gradient_quad(vertices, indices, 0.0, vx, 0.0, vh, z, dark, clear);
    push_horizontal_gradient_quad(vertices, indices, vw - vx, vw, 0.0, vh, z, clear, dark);
}

#[allow(clippy::too_many_arguments)]
fn push_shimmer_progress_bar(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    z: f32,
    progress: f32,
    elapsed: f32,
    track_srgb: [f32; 4],
    accent_srgb: [f32; 4],
    alpha: f32,
    animate_shimmer: bool,
) {
    let radius = h * 0.5;
    push_ui_rounded_rect(vertices, indices, x, y, w, h, z, radius, with_alpha(track_srgb, alpha));

    let prog = progress.clamp(0.0, 1.0);
    let bright = mix_rgba(accent_srgb, [1.0, 1.0, 1.0, accent_srgb[3]], 0.38);

    if prog > 0.002 {
        let fill_w = (w * prog).clamp(h, w);
        let fill_z = z + 0.2;
        push_ui_rounded_rect(
            vertices,
            indices,
            x,
            y,
            fill_w,
            h,
            fill_z,
            radius,
            with_alpha(accent_srgb, alpha),
        );

        let inset = (h * 0.25).clamp(0.5, 1.5);
        if fill_w > inset * 4.0 {
            let fx0 = x + inset;
            let fx1 = x + fill_w - inset;
            let fy0 = y + inset * 0.5;
            let fy1 = y + h - inset * 0.5;
            push_horizontal_gradient_quad(
                vertices,
                indices,
                fx0,
                fx1,
                fy0,
                fy1,
                fill_z + 0.1,
                with_alpha(accent_srgb, 0.0),
                with_alpha(bright, alpha * 0.36),
            );
        }

        if animate_shimmer && prog < 0.996 && fill_w > 18.0 {
            let pulse_w = (fill_w * 0.36).clamp(18.0, 72.0);
            let travel = (elapsed * 0.95).fract();
            let center = x + travel * (fill_w + pulse_w) - pulse_w * 0.5;
            let s0 = (center - pulse_w * 0.5).max(x + 1.0);
            let s1 = (center).clamp(x + 1.0, x + fill_w - 1.0);
            let s2 = (center + pulse_w * 0.5).min(x + fill_w - 1.0);
            let peak = with_alpha(mix_rgba(bright, [1.0, 1.0, 1.0, 1.0], 0.45), alpha * 0.55);
            let zero = with_alpha(bright, 0.0);
            if s1 > s0 {
                push_horizontal_gradient_quad(vertices, indices, s0, s1, y, y + h, fill_z + 0.25, zero, peak);
            }
            if s2 > s1 {
                push_horizontal_gradient_quad(vertices, indices, s1, s2, y, y + h, fill_z + 0.25, peak, zero);
            }
        }
    } else if animate_shimmer {
        let pulse_w = (w * 0.28).clamp(32.0, 96.0);
        let travel = (elapsed * 0.72).fract();
        let center = x + travel * (w + pulse_w) - pulse_w * 0.5;
        let s0 = (center - pulse_w * 0.5).max(x);
        let s1 = center.clamp(x, x + w);
        let s2 = (center + pulse_w * 0.5).min(x + w);
        let peak = with_alpha(bright, alpha * 0.78);
        let zero = with_alpha(accent_srgb, 0.0);
        if s1 > s0 {
            push_horizontal_gradient_quad(vertices, indices, s0, s1, y, y + h, z + 0.25, zero, peak);
        }
        if s2 > s1 {
            push_horizontal_gradient_quad(vertices, indices, s1, s2, y, y + h, z + 0.25, peak, zero);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_logo(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    logo_mode: StartupLogoMode,
    custom_logo_path: Option<&str>,
    cx: f32,
    cy: f32,
    size: f32,
    z: f32,
    alpha: f32,
) {
    if alpha <= 0.002 || size <= 1.0 {
        return;
    }
    let tex = match logo_mode {
        StartupLogoMode::EngineLogo => UiBatchTex::BrandLogo,
        StartupLogoMode::CustomImage => {
            UiBatchTex::Image(custom_logo_path.unwrap_or_default().to_string(), false)
        }
        StartupLogoMode::None => return,
    };
    let start = indices.len() as u32;
    push_ui_rect(
        vertices,
        indices,
        cx - size * 0.5,
        cy - size * 0.5,
        size,
        size,
        z,
        [1.0, 1.0, 1.0, alpha],
    );
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, None);
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_text(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    batches: &mut Vec<UiBatch>,
    ttf_fonts: &mut HashMap<String, GpuTtfFont>,
    ttf_key: Option<&str>,
    cx: f32,
    y: f32,
    z: f32,
    max_w: f32,
    text: &str,
    ttf_size: f32,
    fallback_size: f32,
    color: [f32; 4],
) {
    if text.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    let start = indices.len() as u32;
    let box_x = cx - max_w * 0.5;
    let tex = if let Some(key) = ttf_key
        && let Some(gf) = ttf_fonts.get_mut(key)
    {
        push_ttf_text_aligned(
            vertices,
            indices,
            &mut gf.atlas,
            box_x,
            y,
            z,
            max_w,
            text,
            ttf_size,
            color,
            UiTextAlign::Center,
            false,
            None,
        );
        UiBatchTex::TtfFont(key.to_string())
    } else {
        push_ui_text_aligned(
            vertices,
            indices,
            box_x,
            y,
            z,
            max_w,
            text,
            fallback_size,
            color,
            UiTextAlign::Center,
            false,
            None,
        );
        UiBatchTex::Font
    };
    push_ui_batch(batches, start, indices.len() as u32 - start, tex, None);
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
    let min_dim = vw.min(vh);

    if !state.clear_background {
        let start = indices.len() as u32;
        let bg = with_alpha(cfg.background_color, alpha);
        push_ui_rect(&mut vertices, &mut indices, 0.0, 0.0, vw, vh, -60.0, bg);
        push_ui_batch(
            &mut batches,
            start,
            indices.len() as u32 - start,
            UiBatchTex::White,
            None,
        );
    }

    let accent = cfg.accent_color;
    let bg_is_light = srgb_luminance(cfg.background_color) > 0.52;
    let title_base = if bg_is_light {
        [0.09, 0.10, 0.14, 1.0]
    } else {
        [0.94, 0.95, 0.98, 1.0]
    };
    let sub_base = if bg_is_light {
        [0.34, 0.37, 0.46, 1.0]
    } else {
        [0.64, 0.68, 0.78, 1.0]
    };
    let track_base = if bg_is_light {
        [0.10, 0.12, 0.18, 0.14]
    } else {
        [0.90, 0.92, 0.98, 0.12]
    };

    let has_logo = has_display_logo(state);
    let ttf_key = resolve_ttf_font(world, ttf_fonts, Some("system")).map(|(k, _)| k);
    let box_w = (vw * 0.82).max(200.0);
    let status_text = cfg
        .subtitle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(state.stage_label);

    match cfg.animation_style {
        StartupAnimationStyle::MorphingEmblem => {
            let t_in = ease_out_cubic(state.elapsed / 0.34);
            let breathe = 1.0 + 0.022 * (state.elapsed * 2.1).sin();
            let morph_phase = state.elapsed * 0.46;
            let morph_rot = state.elapsed * 0.24;
            let highlight_angle = state.elapsed * 1.45;
            let base_logo = (min_dim * 0.20).clamp(64.0, 152.0);
            let emblem_radius = if has_logo {
                base_logo * 0.78 * (0.90 + 0.10 * t_in) * breathe
            } else {
                (min_dim * 0.105).clamp(32.0, 62.0) * (0.88 + 0.12 * t_in) * breathe
            };
            let content_offset_y = if has_logo { -46.0 } else { -54.0 };
            let emblem_cy = cy + content_offset_y;

            let shape_start = indices.len() as u32;
            push_smooth_radial_glow(
                &mut vertices,
                &mut indices,
                cx,
                emblem_cy,
                -57.0,
                emblem_radius * 2.25,
                accent,
                0.15 * alpha * t_in,
            );

            let poly_center = with_alpha(
                mix_rgba(accent, [1.0, 1.0, 1.0, 1.0], 0.18),
                (if has_logo { 0.16 } else { 0.34 }) * alpha * t_in,
            );
            let poly_edge = with_alpha(
                accent,
                (if has_logo { 0.07 } else { 0.18 }) * alpha * t_in,
            );
            push_morph_polygon_filled(
                &mut vertices,
                &mut indices,
                cx,
                emblem_cy,
                -54.0,
                emblem_radius,
                morph_phase,
                morph_rot,
                poly_center,
                poly_edge,
            );

            let stroke_hi = mix_rgba(accent, [1.0, 1.0, 1.0, 1.0], 0.65);
            push_morph_polygon_stroke(
                &mut vertices,
                &mut indices,
                cx,
                emblem_cy,
                -52.0,
                emblem_radius,
                if has_logo { 2.0 } else { 2.4 },
                morph_phase,
                morph_rot,
                with_alpha(accent, 0.52 * alpha * t_in),
                with_alpha(stroke_hi, 0.94 * alpha * t_in),
                highlight_angle,
            );

            if !has_logo {
                push_morph_polygon_stroke(
                    &mut vertices,
                    &mut indices,
                    cx,
                    emblem_cy,
                    -51.5,
                    emblem_radius * 0.58,
                    1.5,
                    morph_phase + 1.5,
                    -morph_rot * 1.4,
                    with_alpha(accent, 0.32 * alpha * t_in),
                    with_alpha(stroke_hi, 0.80 * alpha * t_in),
                    -highlight_angle * 1.2,
                );
            }
            push_ui_batch(
                &mut batches,
                shape_start,
                indices.len() as u32 - shape_start,
                UiBatchTex::White,
                None,
            );

            if has_logo {
                let logo_size = base_logo * (0.90 + 0.10 * t_in);
                draw_logo(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    cfg.logo_mode,
                    cfg.custom_logo_path.as_deref(),
                    cx,
                    emblem_cy,
                    logo_size,
                    -49.0,
                    alpha * t_in,
                );
            }

            let text_shift = (1.0 - ease_out_cubic(state.elapsed / 0.38)) * 7.0;
            let mut cursor_y = emblem_cy + emblem_radius + 20.0 + text_shift;
            if cfg.show_title && !state.title.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    state.title,
                    26.0,
                    20.0,
                    with_alpha(title_base, alpha * t_in),
                );
                cursor_y += 33.0;
            }
            if !status_text.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    status_text,
                    14.0,
                    12.0,
                    with_alpha(sub_base, alpha * t_in * 0.92),
                );
                cursor_y += 26.0;
            }
            if cfg.show_progress_bar {
                let bar_w = (vw * 0.38).clamp(168.0, 290.0);
                let bar_start = indices.len() as u32;
                push_shimmer_progress_bar(
                    &mut vertices,
                    &mut indices,
                    cx - bar_w * 0.5,
                    cursor_y + 4.0,
                    bar_w,
                    5.0,
                    -45.0,
                    state.progress,
                    state.elapsed,
                    track_base,
                    accent,
                    alpha,
                    true,
                );
                push_ui_batch(
                    &mut batches,
                    bar_start,
                    indices.len() as u32 - bar_start,
                    UiBatchTex::White,
                    None,
                );
            }
        }
        StartupAnimationStyle::MinimalSweep => {
            let t_in = ease_out_cubic(state.elapsed / 0.24);
            let logo_size = (min_dim * 0.16).clamp(52.0, 118.0);
            let mut cursor_y = if has_logo { cy - 68.0 } else { cy - 32.0 };

            if has_logo {
                let logo_cy = cursor_y + logo_size * 0.5;
                draw_logo(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    cfg.logo_mode,
                    cfg.custom_logo_path.as_deref(),
                    cx,
                    logo_cy,
                    logo_size,
                    -49.0,
                    alpha * t_in,
                );
                cursor_y += logo_size + 18.0;
            }

            if cfg.show_title && !state.title.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    state.title,
                    24.0,
                    18.0,
                    with_alpha(title_base, alpha * t_in),
                );
                cursor_y += 30.0;
            }

            let rule_w = (vw * 0.28).clamp(120.0, 240.0);
            let rule_start = indices.len() as u32;
            push_shimmer_progress_bar(
                &mut vertices,
                &mut indices,
                cx - rule_w * 0.5,
                cursor_y + 2.0,
                rule_w,
                if cfg.show_progress_bar { 2.5 } else { 1.0 },
                -45.0,
                if cfg.show_progress_bar {
                    state.progress
                } else {
                    0.0
                },
                state.elapsed,
                track_base,
                accent,
                alpha * t_in,
                true,
            );
            push_ui_batch(
                &mut batches,
                rule_start,
                indices.len() as u32 - rule_start,
                UiBatchTex::White,
                None,
            );
            cursor_y += 14.0;

            if !status_text.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    status_text,
                    13.0,
                    11.0,
                    with_alpha(sub_base, alpha * t_in * 0.88),
                );
            }
        }
        StartupAnimationStyle::CinematicFade => {
            let t_in = ease_in_out_cubic(state.elapsed / 0.58);
            let drift_x = (state.elapsed * 0.42).sin() * 2.2;
            let drift_y = (state.elapsed * 0.31).cos() * 1.6;
            let bar_h = (vh * 0.068).clamp(14.0, 52.0);

            let frame_start = indices.len() as u32;
            push_vignette(&mut vertices, &mut indices, vw, vh, -58.0, 0.48 * alpha);
            let letterbox = [0.0, 0.0, 0.0, 0.42 * alpha * (0.4 + 0.6 * t_in)];
            push_ui_rect(&mut vertices, &mut indices, 0.0, 0.0, vw, bar_h, -56.0, letterbox);
            push_ui_rect(&mut vertices, &mut indices, 0.0, vh - bar_h, vw, bar_h, -56.0, letterbox);
            let rule_col = with_alpha(accent, 0.22 * alpha * t_in);
            push_ui_rect(&mut vertices, &mut indices, 0.0, bar_h, vw, 1.0, -55.0, rule_col);
            push_ui_rect(&mut vertices, &mut indices, 0.0, vh - bar_h - 1.0, vw, 1.0, -55.0, rule_col);
            push_ui_batch(
                &mut batches,
                frame_start,
                indices.len() as u32 - frame_start,
                UiBatchTex::White,
                None,
            );

            let base_logo = (min_dim * 0.20).clamp(64.0, 152.0);
            let logo_size = base_logo * (0.96 + 0.04 * t_in);
            let mut cursor_y = if has_logo { cy - 52.0 } else { cy - 28.0 };

            if has_logo {
                let logo_cx = cx + drift_x;
                let logo_cy = cursor_y + drift_y;
                let glow_start = indices.len() as u32;
                push_smooth_radial_glow(
                    &mut vertices,
                    &mut indices,
                    logo_cx,
                    logo_cy,
                    -54.0,
                    logo_size * 1.4,
                    accent,
                    0.12 * alpha * t_in,
                );
                push_ui_batch(
                    &mut batches,
                    glow_start,
                    indices.len() as u32 - glow_start,
                    UiBatchTex::White,
                    None,
                );
                draw_logo(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    cfg.logo_mode,
                    cfg.custom_logo_path.as_deref(),
                    logo_cx,
                    logo_cy,
                    logo_size,
                    -49.0,
                    alpha * t_in,
                );
                cursor_y += base_logo * 0.5 + 22.0;
            }

            if cfg.show_title && !state.title.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    state.title,
                    26.0,
                    20.0,
                    with_alpha(title_base, alpha * t_in),
                );
                cursor_y += 32.0;
            }

            if !status_text.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    status_text,
                    14.0,
                    12.0,
                    with_alpha(sub_base, alpha * t_in * 0.85),
                );
            }

            if cfg.show_progress_bar {
                let bar_w = (vw * 0.36).clamp(150.0, 280.0);
                let prog_y = (vh - bar_h - 22.0).max(cursor_y + 26.0);
                let bar_start = indices.len() as u32;
                push_shimmer_progress_bar(
                    &mut vertices,
                    &mut indices,
                    cx - bar_w * 0.5,
                    prog_y,
                    bar_w,
                    3.0,
                    -45.0,
                    state.progress,
                    state.elapsed,
                    track_base,
                    accent,
                    alpha * (0.4 + 0.6 * t_in),
                    true,
                );
                push_ui_batch(
                    &mut batches,
                    bar_start,
                    indices.len() as u32 - bar_start,
                    UiBatchTex::White,
                    None,
                );
            }
        }
        StartupAnimationStyle::None => {
            let base_logo = (min_dim * 0.19).clamp(60.0, 144.0);
            let mut cursor_y = if has_logo { cy - 42.0 } else { cy - 24.0 };
            if has_logo {
                draw_logo(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    cfg.logo_mode,
                    cfg.custom_logo_path.as_deref(),
                    cx,
                    cursor_y,
                    base_logo,
                    -49.0,
                    alpha,
                );
                cursor_y += base_logo * 0.5 + 18.0;
            }
            if cfg.show_title && !state.title.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    state.title,
                    24.0,
                    18.0,
                    with_alpha(title_base, alpha),
                );
                cursor_y += 30.0;
            }
            if !status_text.trim().is_empty() {
                draw_centered_text(
                    &mut vertices,
                    &mut indices,
                    &mut batches,
                    ttf_fonts,
                    ttf_key.as_deref(),
                    cx,
                    cursor_y,
                    -45.0,
                    box_w,
                    status_text,
                    13.0,
                    11.0,
                    with_alpha(sub_base, alpha * 0.9),
                );
                cursor_y += 22.0;
            }
            if cfg.show_progress_bar {
                let bar_w = (vw * 0.36).clamp(150.0, 260.0);
                let bar_start = indices.len() as u32;
                push_shimmer_progress_bar(
                    &mut vertices,
                    &mut indices,
                    cx - bar_w * 0.5,
                    cursor_y + 4.0,
                    bar_w,
                    3.0,
                    -45.0,
                    state.progress,
                    state.elapsed,
                    track_base,
                    accent,
                    alpha,
                    false,
                );
                push_ui_batch(
                    &mut batches,
                    bar_start,
                    indices.len() as u32 - bar_start,
                    UiBatchTex::White,
                    None,
                );
            }
        }
    }

    (vertices, indices, batches)
}
