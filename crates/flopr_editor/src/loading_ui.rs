//! Style-aware editor startup intro and project loading overlays.

use crate::config::UiThemeStyle;
use crate::icon;
use crate::loading::ProjectOpenTask;
use crate::locale::tr;
use crate::theme::{self, lerp_color, spring_scalar, with_alpha};
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use std::f32::consts::TAU;

pub const STARTUP_INTRO_DURATION: f32 = 0.64;
pub const STARTUP_REVEAL_AT: f32 = 0.36;
const MORPH_SAMPLES: usize = 64;

/// Evaluates a smooth normalized radial profile in `[0.42, 1.0]` for 5 expressive polygon shapes:
/// 0=squircle, 1=rounded clover, 2=soft octagon, 3=pill, 4=rounded diamond.
pub fn morph_shape_radius(angle: f32, shape_idx: usize) -> f32 {
    match shape_idx % 5 {
        0 => {
            let c = angle.cos().abs();
            let s = angle.sin().abs();
            let p = (c.powf(4.0) + s.powf(4.0)).powf(-0.25);
            (p * 0.86).clamp(0.42, 1.0)
        }
        1 => (0.80 + 0.16 * (angle * 4.0).cos()).clamp(0.42, 1.0),
        2 => (0.88 + 0.08 * (angle * 8.0).cos()).clamp(0.42, 1.0),
        3 => {
            let c = angle.cos();
            let s = angle.sin();
            let rx = 1.0;
            let ry = 0.68;
            let denom = (c * c / (rx * rx) + s * s / (ry * ry)).sqrt();
            (0.96 / denom.max(0.5)).clamp(0.42, 1.0)
        }
        _ => {
            let c = angle.cos().abs();
            let s = angle.sin().abs();
            let diamond = (c.powf(1.5) + s.powf(1.5)).powf(-1.0 / 1.5);
            (diamond * 0.86).clamp(0.42, 1.0)
        }
    }
}

pub fn sample_morph_polygon(center: Pos2, radius: f32, phase: f32, rotation: f32) -> Vec<Pos2> {
    let wrapped = phase.rem_euclid(5.0);
    let idx_a = wrapped.floor() as usize % 5;
    let idx_b = (idx_a + 1) % 5;
    let frac = wrapped.fract();
    let blend = theme::ease_in_out(frac);
    let mut pts = Vec::with_capacity(MORPH_SAMPLES);
    for i in 0..MORPH_SAMPLES {
        let theta = (i as f32 / MORPH_SAMPLES as f32) * TAU;
        let ra = morph_shape_radius(theta, idx_a);
        let rb = morph_shape_radius(theta, idx_b);
        let r = radius * (ra + (rb - ra) * blend);
        let a = theta + rotation;
        pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    pts
}

pub fn draw_overlays(
    ui: &mut egui::Ui,
    lang_transition: Option<theme::LangTransition>,
    startup_intro_elapsed: &mut Option<f32>,
    pending_project_open: Option<&ProjectOpenTask>,
    project_fade_elapsed: &mut Option<f32>,
) {
    if let Some(tr_state) = lang_transition {
        let fg_lang = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            ui.make_persistent_id("flopr_lang_shimmer_layer"),
        ));
        theme::paint_lang_shimmer(&fg_lang, ui.max_rect(), tr_state.elapsed);
    }
    if startup_intro_elapsed.is_none()
        && pending_project_open.is_none()
        && project_fade_elapsed.is_none()
    {
        return;
    }

    let allow_skip = startup_intro_elapsed.is_none_or(|t| t > 0.08);
    if allow_skip
        && ui.input(|i| {
            i.pointer.any_pressed()
                || i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        })
    {
        *startup_intro_elapsed = None;
        *project_fade_elapsed = None;
        return;
    }

    let rect = ui.max_rect();
    let fg = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        ui.make_persistent_id("flopr_editor_overlay"),
    ));
    let p = theme::palette();

    if let Some(t) = *startup_intro_elapsed {
        let dissolve_t = ((t - STARTUP_REVEAL_AT) / (STARTUP_INTRO_DURATION - STARTUP_REVEAL_AT))
            .clamp(0.0, 1.0);
        let dissolve_e = theme::ease_in_out(dissolve_t);
        let veil = 1.0 - dissolve_e;

        match p.style {
            UiThemeStyle::Material3Expressive => draw_m3e_intro(&fg, rect, t, veil, p),
            UiThemeStyle::LiquidGlass => draw_glass_intro(&fg, rect, t, veil, p),
            UiThemeStyle::ProStudio => draw_pro_studio_intro(&fg, rect, t, veil, p),
        }

        ui.ctx().request_repaint();
        return;
    }

    if let Some(pending) = pending_project_open {
        let smooth_p = spring_scalar(
            ui.ctx(),
            egui::Id::unique("flopr_open_progress"),
            pending.progress,
            320.0,
            28.0,
        )
        .clamp(0.04, 1.0);
        let time = ui.input(|i| i.time) as f32;

        match p.style {
            UiThemeStyle::Material3Expressive => {
                draw_m3e_loading(&fg, rect, pending, smooth_p, time, p);
            }
            UiThemeStyle::LiquidGlass => {
                draw_glass_loading(&fg, rect, pending, smooth_p, time, p);
            }
            UiThemeStyle::ProStudio => {
                draw_pro_studio_loading(&fg, rect, pending, smooth_p, time, p);
            }
        }
        ui.ctx().request_repaint();
    } else if let Some(t) = *project_fade_elapsed {
        let fade = 1.0 - theme::ease_in_out(t / 0.16);
        fg.rect_filled(rect, 0.0, with_alpha(p.shell, (fade * 210.0) as u8));
        ui.ctx().request_repaint();
    }
}

fn draw_m3e_intro(fg: &egui::Painter, rect: Rect, t: f32, veil: f32, p: theme::ThemePalette) {
    fg.rect_filled(rect, 0.0, with_alpha(p.surface_lowest, (veil * 244.0).round() as u8));
    let center = rect.center() + Vec2::new(0.0, -18.0 - (1.0 - veil) * 10.0);
    let container_r = (rect.width().min(rect.height()) * 0.11).clamp(52.0, 82.0);
    let entry_u = (t / 0.24).clamp(0.0, 1.0);
    let entry_e = 1.0 - (1.0 - entry_u).powi(3);

    let pts = sample_morph_polygon(center, container_r * (0.76 + 0.24 * entry_e), t * 3.4, t * 0.9);
    fg.add(Shape::convex_polygon(
        pts,
        with_alpha(p.primary_container, (veil * 235.0).round() as u8),
        Stroke::new(1.2, with_alpha(p.accent, (veil * 140.0).round() as u8)),
    ));

    let logo_rect = Rect::from_center_size(center, Vec2::splat(container_r * 0.92));
    icon::paint_flopr_logo_styled_alpha(
        fg,
        logo_rect,
        entry_e,
        -0.12 * (1.0 - entry_e),
        0.88 + 0.12 * entry_e,
        p.accent,
        veil,
    );

    let text_a = (entry_e * veil * 255.0).round() as u8;
    fg.text(
        center + Vec2::new(0.0, container_r + 22.0),
        egui::Align2::CENTER_TOP,
        "Flopr",
        egui::FontId::new(26.0, egui::FontFamily::Name("editor heading".into())),
        with_alpha(p.text, text_a),
    );
}

fn draw_glass_intro(fg: &egui::Painter, rect: Rect, t: f32, veil: f32, p: theme::ThemePalette) {
    fg.rect_filled(rect, 0.0, with_alpha(p.shell, (veil * 218.0).round() as u8));
    let entry_u = (t / 0.26).clamp(0.0, 1.0);
    let entry_e = 1.0 - (1.0 - entry_u).powi(3);
    let cap_size = Vec2::new(236.0, 82.0) * (0.94 + 0.06 * entry_e);
    let capsule = Rect::from_center_size(rect.center() + Vec2::new(0.0, (1.0 - veil) * -8.0), cap_size);

    fg.rect_filled(
        capsule,
        CornerRadius::same(41),
        with_alpha(Color32::from_rgb(20, 27, 38), (veil * 212.0).round() as u8),
    );
    fg.rect_stroke(
        capsule,
        CornerRadius::same(41),
        Stroke::new(1.2, with_alpha(Color32::WHITE, (veil * 96.0).round() as u8)),
        StrokeKind::Inside,
    );

    let sweep_u = (t / STARTUP_INTRO_DURATION).clamp(0.0, 1.0);
    let sx = capsule.left() + 30.0 + (capsule.width() - 60.0) * sweep_u;
    fg.line_segment(
        [Pos2::new((sx - 28.0).max(capsule.left() + 26.0), capsule.top() + 1.5),
         Pos2::new((sx + 28.0).min(capsule.right() - 26.0), capsule.top() + 1.5)],
        Stroke::new(2.0, with_alpha(Color32::WHITE, (veil * 185.0).round() as u8)),
    );

    let logo_rect = Rect::from_center_size(capsule.left_center() + Vec2::new(42.0, 0.0), Vec2::splat(40.0));
    icon::paint_flopr_logo_styled_alpha(fg, logo_rect, entry_e, 0.0, 0.92 + 0.08 * entry_e, p.accent, veil);
    fg.text(
        logo_rect.right_center() + Vec2::new(14.0, -9.0),
        egui::Align2::LEFT_CENTER,
        "Flopr",
        egui::FontId::new(22.0, egui::FontFamily::Name("editor heading".into())),
        with_alpha(p.text, (veil * 255.0).round() as u8),
    );
    fg.text(
        logo_rect.right_center() + Vec2::new(14.0, 11.0),
        egui::Align2::LEFT_CENTER,
        tr("2D / 3D Engine"),
        egui::FontId::proportional(11.5),
        with_alpha(p.muted, (veil * 225.0).round() as u8),
    );
}

fn draw_pro_studio_intro(fg: &egui::Painter, rect: Rect, t: f32, veil: f32, p: theme::ThemePalette) {
    fg.rect_filled(rect, 0.0, with_alpha(p.shell, (veil * 248.0).round() as u8));
    let entry_u = (t / 0.30).clamp(0.0, 1.0);
    let draw_e = 1.0 - (1.0 - entry_u).powi(3);
    let center = rect.center() + Vec2::new(0.0, -10.0);

    let logo_rect = Rect::from_center_size(center, Vec2::splat(52.0));
    icon::paint_flopr_logo_styled_alpha(fg, logo_rect, draw_e, 0.0, 1.0, p.accent, veil);

    let bar_w = 148.0;
    let bar = Rect::from_center_size(center + Vec2::new(0.0, 44.0), Vec2::new(bar_w, 2.0));
    fg.rect_filled(bar, 1.0, with_alpha(p.border, (veil * 220.0).round() as u8));
    fg.rect_filled(
        Rect::from_min_size(bar.min, Vec2::new(bar.width() * draw_e, 2.0)),
        1.0,
        with_alpha(p.accent, (veil * 255.0).round() as u8),
    );
    fg.text(
        center + Vec2::new(0.0, 56.0),
        egui::Align2::CENTER_TOP,
        "FLOPR",
        egui::FontId::new(12.5, egui::FontFamily::Monospace),
        with_alpha(p.muted, (veil * 230.0).round() as u8),
    );
}

fn draw_m3e_loading(
    fg: &egui::Painter,
    rect: Rect,
    pending: &ProjectOpenTask,
    progress: f32,
    time: f32,
    p: theme::ThemePalette,
) {
    fg.rect_filled(rect, 0.0, with_alpha(p.surface_lowest, 236));
    let card = Rect::from_center_size(rect.center(), Vec2::new(356.0, 212.0));
    fg.rect_filled(card, 24.0, p.surface);
    fg.rect_stroke(card, 24.0, Stroke::new(1.0, with_alpha(p.border, 120)), StrokeKind::Inside);

    let morph_center = card.center_top() + Vec2::new(0.0, 52.0);
    let pts = sample_morph_polygon(morph_center, 30.0, time * 1.45, time * 0.45);
    fg.add(Shape::convex_polygon(
        pts,
        p.primary_container,
        Stroke::new(1.2, with_alpha(p.accent, 145)),
    ));
    let logo_rect = Rect::from_center_size(morph_center, Vec2::splat(28.0));
    icon::paint_flopr_logo_styled(fg, logo_rect, 1.0, 0.0, 1.0, p.accent);

    fg.text(
        card.center_top() + Vec2::new(0.0, 96.0),
        egui::Align2::CENTER_TOP,
        format!("{} {}", tr("Opening"), pending.label),
        egui::FontId::new(16.0, egui::FontFamily::Name("editor heading".into())),
        p.text,
    );
    fg.text(
        card.center_top() + Vec2::new(0.0, 122.0),
        egui::Align2::CENTER_TOP,
        pending.stage_label(),
        egui::FontId::proportional(12.0),
        p.muted,
    );

    let bar = Rect::from_center_size(card.center_top() + Vec2::new(0.0, 154.0), Vec2::new(240.0, 8.0));
    fg.rect_filled(bar, 4.0, p.surface_highest);
    let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress, bar.height()));
    fg.rect_filled(fill, 4.0, p.accent);

    let stages = ["Scene", "Scripts", "GPU"];
    for (idx, lbl) in stages.iter().enumerate() {
        let frac = (idx as f32 + 0.5) / stages.len() as f32;
        let done = progress >= (idx as f32) * 0.34;
        let dot_pos = Pos2::new(bar.left() + bar.width() * frac, bar.bottom() + 20.0);
        fg.circle_filled(dot_pos + Vec2::new(-22.0, 0.0), 3.2, if done { p.accent } else { p.surface_highest });
        fg.text(
            dot_pos + Vec2::new(-14.0, 0.0),
            egui::Align2::LEFT_CENTER,
            *lbl,
            egui::FontId::proportional(10.5),
            if done { p.text } else { p.muted },
        );
    }
}

fn draw_glass_loading(
    fg: &egui::Painter,
    rect: Rect,
    pending: &ProjectOpenTask,
    progress: f32,
    time: f32,
    p: theme::ThemePalette,
) {
    fg.rect_filled(rect, 0.0, with_alpha(p.shell, 212));
    let cap = Rect::from_center_size(rect.center(), Vec2::new(348.0, 128.0));
    fg.rect_filled(cap, 34.0, Color32::from_rgba_unmultiplied(18, 24, 34, 218));
    fg.rect_stroke(cap, 34.0, Stroke::new(1.2, with_alpha(Color32::WHITE, 88)), StrokeKind::Inside);

    let sweep = (time * 0.75).fract();
    let sx = cap.left() + 34.0 + (cap.width() - 68.0) * sweep;
    fg.line_segment(
        [Pos2::new((sx - 36.0).max(cap.left() + 30.0), cap.top() + 1.5),
         Pos2::new((sx + 36.0).min(cap.right() - 30.0), cap.top() + 1.5)],
        Stroke::new(2.0, with_alpha(Color32::WHITE, 175)),
    );

    let logo_rect = Rect::from_center_size(cap.left_center() + Vec2::new(42.0, -10.0), Vec2::splat(36.0));
    icon::paint_flopr_logo_styled(fg, logo_rect, 1.0, 0.0, 1.0, p.accent);
    fg.text(
        logo_rect.right_center() + Vec2::new(14.0, -8.0),
        egui::Align2::LEFT_CENTER,
        format!("{} {}", tr("Opening"), pending.label),
        egui::FontId::new(15.5, egui::FontFamily::Name("editor heading".into())),
        p.text,
    );
    fg.text(
        logo_rect.right_center() + Vec2::new(14.0, 11.0),
        egui::Align2::LEFT_CENTER,
        pending.stage_label(),
        egui::FontId::proportional(11.5),
        p.muted,
    );

    let pill = Rect::from_center_size(cap.center_bottom() + Vec2::new(0.0, -24.0), Vec2::new(280.0, 7.0));
    fg.rect_filled(pill, 3.5, with_alpha(Color32::WHITE, 32));
    fg.rect_filled(
        Rect::from_min_size(pill.min, Vec2::new(pill.width() * progress, pill.height())),
        3.5,
        lerp_color(p.accent, Color32::WHITE, 0.18),
    );
}

fn draw_pro_studio_loading(
    fg: &egui::Painter,
    rect: Rect,
    pending: &ProjectOpenTask,
    progress: f32,
    _time: f32,
    p: theme::ThemePalette,
) {
    fg.rect_filled(rect, 0.0, with_alpha(p.shell, 240));
    let card = Rect::from_center_size(rect.center(), Vec2::new(360.0, 152.0));
    fg.rect_filled(card, 8.0, p.content_surface);
    fg.rect_stroke(card, 8.0, Stroke::new(1.0, p.border), StrokeKind::Inside);

    let logo_rect = Rect::from_min_size(card.min + Vec2::new(20.0, 22.0), Vec2::splat(28.0));
    icon::paint_flopr_logo_styled(fg, logo_rect, 1.0, 0.0, 1.0, p.accent);
    fg.text(
        logo_rect.right_center() + Vec2::new(12.0, -5.0),
        egui::Align2::LEFT_CENTER,
        format!("{} {}", tr("Opening"), pending.label),
        egui::FontId::new(15.0, egui::FontFamily::Name("editor heading".into())),
        p.text,
    );
    fg.text(
        logo_rect.right_center() + Vec2::new(12.0, 12.0),
        egui::Align2::LEFT_CENTER,
        pending.stage_label(),
        egui::FontId::new(11.0, egui::FontFamily::Monospace),
        p.muted,
    );

    let bar = Rect::from_min_size(card.min + Vec2::new(20.0, 108.0), Vec2::new(card.width() - 40.0, 2.0));
    fg.rect_filled(bar, 1.0, p.border);
    fg.rect_filled(
        Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress, 2.0)),
        1.0,
        p.accent,
    );
    fg.text(
        Pos2::new(card.right() - 20.0, 122.0 + card.top()),
        egui::Align2::RIGHT_CENTER,
        format!("{:>3.0}%", progress * 100.0),
        egui::FontId::new(11.0, egui::FontFamily::Monospace),
        p.muted,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morph_polygon_vertices_stay_bounded_and_continuous() {
        let center = Pos2::new(100.0, 100.0);
        let radius = 40.0;
        for step in 0..50 {
            let phase = step as f32 * 0.1;
            let pts = sample_morph_polygon(center, radius, phase, 0.0);
            assert_eq!(pts.len(), MORPH_SAMPLES);
            for pt in &pts {
                let d = pt.distance(center);
                assert!(
                    d >= radius * 0.40 && d <= radius * 1.02,
                    "out-of-bounds radius {d} at phase {phase}"
                );
            }
        }
        let a = sample_morph_polygon(center, radius, 1.0, 0.0);
        let b = sample_morph_polygon(center, radius, 1.001, 0.0);
        let max_delta = a
            .iter()
            .zip(b.iter())
            .map(|(p0, p1)| p0.distance(*p1))
            .fold(0.0_f32, f32::max);
        assert!(max_delta < 0.2, "discontinuous morph step: {max_delta}");
    }

    #[test]
    fn startup_intro_duration_within_target_budget() {
        assert!(STARTUP_INTRO_DURATION <= 0.65);
        assert!(STARTUP_REVEAL_AT < STARTUP_INTRO_DURATION);
    }
}
