//! Embedded Flopr brand logo, window icon, and license text.

use crate::widgets::{active_accent, lerp_color, with_alpha};
use egui::{Color32, Painter, Rect, Shape, Stroke, Vec2};

pub const LICENSE_TEXT: &str = include_str!("../../../LICENSE");
const LOGO_256_PNG: &[u8] = include_bytes!("../../../assets/brand/flopr_logo_256.png");

pub fn window_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(LOGO_256_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    winit::window::Icon::from_rgba(rgba.into_raw(), w, h).ok()
}

pub fn paint_flopr_logo(painter: &Painter, rect: Rect, spin_rad: f32, bounce: f32) {
    paint_flopr_logo_intro(painter, rect, 1.0, spin_rad, bounce, 1.0);
}

pub fn paint_flopr_logo_intro(
    painter: &Painter,
    rect: Rect,
    progress: f32,
    spin_rad: f32,
    bounce: f32,
    alpha: f32,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.01 {
        return;
    }
    let p = progress.clamp(0.0, 1.0);
    let ease = |start: f32, end: f32| -> f32 {
        let t = ((p - start) / (end - start).max(0.001)).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    };
    let tint = |c: Color32, a: f32| -> Color32 {
        let byte_a = (c.a() as f32 * (a * alpha).clamp(0.0, 1.0)).round() as u8;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), byte_a)
    };

    let t_shell = ease(0.0, 0.35);
    let t_cavity = ease(0.18, 0.58);
    let t_cube = ease(0.28, 0.72);
    let t_front = ease(0.45, 0.95);

    let accent = active_accent();
    let base_scale = rect.width().min(rect.height()) * 0.44 * bounce.clamp(0.7, 1.35);
    let scale = base_scale * (0.86 + 0.14 * t_shell);
    let center = rect.center();
    let origin = center + Vec2::new(0.0, scale);
    let (sin_a, cos_a) = spin_rad.sin_cos();
    let iso = |u: f32, v: f32, h: f32| -> egui::Pos2 {
        let c = 0.866_025_4 * scale;
        let s = 0.5 * scale;
        let px = origin.x + (u - v) * c;
        let py = origin.y - (u + v) * s - h * scale;
        if spin_rad.abs() < 0.0005 {
            egui::pos2(px, py)
        } else {
            let dx = px - center.x;
            let dy = py - center.y;
            egui::pos2(
                center.x + dx * cos_a - dy * sin_a,
                center.y + dx * sin_a + dy * cos_a,
            )
        }
    };
    let poly = |pts: Vec<egui::Pos2>, fill: Color32, stroke: Stroke| {
        painter.add(Shape::convex_polygon(pts, fill, stroke));
    };

    let shell_fill = lerp_color(Color32::from_rgb(16, 20, 26), accent, 0.08);
    let wall_col = lerp_color(Color32::from_rgb(20, 32, 42), accent, 0.54);
    let shelf_col = lerp_color(Color32::from_rgb(64, 156, 224), accent, 0.52);
    let roof_col = lerp_color(accent, Color32::WHITE, 0.24);
    let front_col = lerp_color(Color32::WHITE, accent, 0.10);
    let arm_col = lerp_color(Color32::WHITE, accent, 0.26);

    if t_shell > 0.01 {
        poly(
            vec![
                iso(1.0, 1.0, 1.0),
                iso(1.0, 0.0, 1.0),
                iso(1.0, 0.0, 0.0),
                iso(0.0, 0.0, 0.0),
                iso(0.0, 1.0, 0.0),
                iso(0.0, 1.0, 1.0),
            ],
            tint(shell_fill, t_shell),
            Stroke::new(
                (scale * 0.055).max(1.0),
                tint(accent, 0.82 * t_shell),
            ),
        );
    }
    if t_cavity > 0.01 {
        painter.circle_filled(
            iso(0.65, 0.25, 0.36),
            scale * 0.34 * t_cavity,
            tint(with_alpha(accent, 76), t_cavity),
        );
        poly(
            vec![
                iso(0.84, 0.92, 0.56),
                iso(0.84, 0.04, 0.56),
                iso(0.34, 0.04, 0.56),
                iso(0.34, 0.92, 0.56),
            ],
            tint(shelf_col, t_cavity),
            Stroke::NONE,
        );
    }
    if t_cube > 0.01 {
        poly(
            vec![
                iso(0.04, 0.92, 0.96),
                iso(0.04, 0.04, 0.96),
                iso(0.04, 0.04, 0.04),
                iso(0.04, 0.92, 0.04),
            ],
            tint(wall_col, t_cube),
            Stroke::NONE,
        );
        poly(
            vec![
                iso(0.96, 0.92, 0.96),
                iso(0.96, 0.04, 0.96),
                iso(0.04, 0.04, 0.96),
                iso(0.04, 0.92, 0.96),
            ],
            tint(roof_col, t_cube),
            Stroke::NONE,
        );
    }
    if t_front > 0.01 {
        let lift = (1.0 - t_front) * 0.08;
        let v = 0.04;
        poly(
            vec![
                iso(0.34, v, 0.72 + lift),
                iso(0.34, v, 0.96 + lift),
                iso(0.96, v, 0.96 + lift),
                iso(0.96, v, 0.72 + lift),
            ],
            tint(arm_col, t_front),
            Stroke::NONE,
        );
        poly(
            vec![
                iso(0.34, v, 0.34 + lift),
                iso(0.34, v, 0.56 + lift),
                iso(0.84, v, 0.56 + lift),
                iso(0.84, v, 0.34 + lift),
            ],
            tint(arm_col, t_front),
            Stroke::NONE,
        );
        poly(
            vec![
                iso(0.04, v, 0.04 + lift),
                iso(0.04, v, 0.96 + lift),
                iso(0.34, v, 0.96 + lift),
                iso(0.34, v, 0.04 + lift),
            ],
            tint(front_col, t_front),
            Stroke::NONE,
        );
    }
}
