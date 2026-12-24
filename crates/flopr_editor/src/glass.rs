//! High-level Liquid Glass surface facade backed by `glass_gpu` shaders and `sheen` rim accents.

use crate::glass_gpu::{self, SurfaceParams};
use crate::theme::{self, ThemePalette, lerp_color, with_alpha};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Context, Id, Painter, Pos2, Rect, Shape, Ui, Vec2, vec2};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
pub(crate) enum GlassVariant {
    FloatingPill,
    Preview,
}

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Backdrop(Rect),
    Viewport(Rect),
    Preview(Rect),
}

impl Source {
    pub(crate) fn viewport(rect: Rect) -> Self {
        Self::Viewport(rect)
    }

    fn rect(self) -> Rect {
        match self {
            Self::Backdrop(r) | Self::Viewport(r) | Self::Preview(r) => r,
        }
    }

    fn mode(self) -> u8 {
        match self {
            Self::Backdrop(_) => 0,
            Self::Viewport(_) => 1,
            Self::Preview(_) => 2,
        }
    }
}

pub(crate) fn paint_backdrop(painter: &Painter, rect: Rect, _palette: ThemePalette) {
    if !rect.is_positive() {
        return;
    }
    painter.ctx().data_mut(|data| {
        data.insert_temp(Id::unique("glass_backdrop_source"), Source::Backdrop(rect));
    });
    painter.add(Shape::Callback(glass_gpu::backdrop_callback(rect)));
}

pub(crate) fn concentric_radius(outer_r: f32, padding: f32) -> f32 {
    (outer_r - padding).max(4.0)
}

pub(crate) fn paint_preview(painter: &Painter, rect: Rect, accent: Color32) {
    if rect.width() < 24.0 || rect.height() < 18.0 {
        return;
    }
    let p = ThemePalette::from_parts(
        crate::config::UiThemeStyle::LiquidGlass,
        [accent.r(), accent.g(), accent.b()],
        false,
    );
    let src = Source::Preview(rect);
    painter.add(surface_shape(
        painter,
        rect,
        10.0,
        GlassVariant::Preview,
        src,
        p,
    ));

    let side = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(28.0, rect.height() - 8.0));
    painter.rect_filled(side, 6.0, p.content_surface);
    painter.rect_stroke(
        side,
        6.0,
        egui::Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    for row in 0..3 {
        let r = Rect::from_min_size(
            side.min + vec2(4.0, 6.0 + row as f32 * 9.5),
            vec2(20.0, 4.5),
        );
        painter.rect_filled(r, 2.0, with_alpha(p.muted, 90));
    }

    let floating_pill = Rect::from_center_size(
        egui::pos2(side.right() + (rect.right() - side.right()) * 0.5, rect.bottom() - 12.0),
        vec2((rect.width() - 48.0).clamp(28.0, 74.0), 14.0),
    );
    painter.add(surface_shape(
        painter,
        floating_pill,
        concentric_radius(10.0, 3.0),
        GlassVariant::FloatingPill,
        src,
        p,
    ));
    painter.circle_filled(floating_pill.left_center() + vec2(8.0, 0.0), 2.8, accent);
    let bar = Rect::from_min_size(
        floating_pill.left_center() + vec2(15.0, -1.8),
        vec2((floating_pill.width() - 23.0).max(8.0), 3.6),
    );
    painter.rect_filled(bar, 1.8, with_alpha(Color32::WHITE, 190));
}

pub(crate) fn frosted_contents<R>(
    ui: &mut Ui,
    frame: egui::Frame,
    full_panel: bool,
    variant: GlassVariant,
    source: Option<Source>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let p = theme::palette();
    let resolved_source = p.is_glass().then(|| {
        source.unwrap_or_else(|| {
            ui.ctx()
                .data(|data| data.get_temp::<Source>(Id::unique("glass_backdrop_source")))
                .unwrap_or_else(|| Source::Backdrop(ui.ctx().content_rect()))
        })
    });
    let background = resolved_source.map(|_| ui.painter().add(Shape::Noop));
    let response = add_contents(ui);
    if let Some((src, slot)) = resolved_source.zip(background) {
        let inner = if full_panel {
            ui.max_rect()
        } else {
            ui.min_rect()
        };
        let rect = frame.widget_rect(inner);
        let radius = f32::from(frame.corner_radius.nw);
        if rect.width().min(rect.height()) >= 8.0 && ui.is_rect_visible(rect) {
            ui.painter()
                .set(slot, surface_shape(ui.painter(), rect, radius, variant, src, p));
        }
    }
    response
}

fn surface_shape(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    variant: GlassVariant,
    source: Source,
    p: ThemePalette,
) -> Shape {
    let (tint, tint_alpha, refraction_px, dispersion, blur_mix) = match variant {
        GlassVariant::FloatingPill => {
            let live = matches!(source, Source::Viewport(_));
            (
                lerp_color(p.shell, p.accent, if live { 0.07 } else { 0.05 }),
                if live { 0.30 } else { 0.24 },
                if live { 15.0 } else { 13.0 },
                0.32,
                if live { 0.78 } else { 0.84 },
            )
        }
        GlassVariant::Preview => (lerp_color(p.shell, p.accent, 0.03), 0.08, 8.0, 0.16, 0.25),
    };

    let focus = p
        .playful_motion
        .then(|| reflection(painter.ctx()))
        .flatten();
    let time = painter.ctx().input(|i| i.time) as f32;

    Shape::Callback(glass_gpu::surface_callback(SurfaceParams {
        rect,
        source_rect: source.rect(),
        radius,
        pointer_pos: focus.map(|f| f.point),
        pointer_weight: focus.map_or(0.0, |f| f.weight),
        time,
        tint,
        tint_alpha,
        accent: p.accent,
        shell: p.shell,
        source_mode: source.mode(),
        refraction_px,
        dispersion,
        blur_mix,
    }))
}

#[derive(Clone, Copy)]
struct Reflection {
    point: Pos2,
    weight: f32,
    frame_nr: u64,
}

fn reflection(ctx: &Context) -> Option<Reflection> {
    let id = Id::unique("glass_reflection");
    let dt = theme::frame_dt(ctx);
    let frame_nr = ctx.cumulative_frame_nr();
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let (sample, moving) = ctx.data_mut(|data| {
        let existing = data.get_temp::<Reflection>(id);
        if let Some(state) = existing.filter(|state| state.frame_nr == frame_nr) {
            return (Some(state), false);
        }
        let Some(mut state) = existing.or_else(|| {
            pointer.map(|point| Reflection {
                point,
                weight: 0.0,
                frame_nr,
            })
        }) else {
            return (None, false);
        };
        let step = 1.0 - (-20.0 * dt).exp();
        let target = pointer.unwrap_or(state.point);
        let weight = if pointer.is_some() { 1.0 } else { 0.0 };
        state.point = state.point.lerp(target, step);
        state.weight += (weight - state.weight) * step;
        state.frame_nr = frame_nr;
        let moving =
            state.point.distance_sq(target) > 0.25 || (state.weight - weight).abs() > 0.01;
        if !moving {
            state.point = target;
            state.weight = weight;
        }
        data.insert_temp(id, state);
        (Some(state), moving)
    });
    if moving {
        ctx.request_repaint();
    }
    sample.filter(|sample| sample.weight > 0.005)
}

pub(crate) fn sheen(painter: &Painter, rect: Rect, radius: f32, p: ThemePalette) -> Option<Shape> {
    let rect = rect.shrink(0.45);
    let short_side = rect.width().min(rect.height());
    if short_side < 8.0 || !painter.clip_rect().intersects(rect) {
        return None;
    }
    let radius = radius.min(short_side * 0.5);
    let spread = (radius * 0.36).clamp(1.5, 5.5);
    let focus = p
        .playful_motion
        .then(|| reflection(painter.ctx()))
        .flatten();
    let outline = outline(rect, radius);
    let mut mesh = Mesh::default();
    for (inset, scale) in [(0.0, 1.0), (0.85, 0.46), (spread, 0.0)] {
        for &(edge, normal) in &outline {
            let pos = edge - normal * inset;
            let directional = (-0.42 * normal.x - 0.90 * normal.y).max(0.0).powi(2);
            let opposite = (0.42 * normal.x + 0.90 * normal.y).max(0.0).powf(2.4);
            let reflected = focus.map_or(0.0, |f| {
                let offset = f.point - pos;
                let alignment = (0.5 + 0.5 * normal.dot(offset.normalized())).powi(2);
                f.weight * (-offset.length_sq() / 6200.0).exp() * alignment
            });
            let color = lerp_color(Color32::WHITE, p.accent, 0.16 + 0.24 * reflected);
            let alpha = (scale
                * (12.0 + 115.0 * directional + 36.0 * opposite + 80.0 * reflected))
                .min(255.0)
                .round() as u8;
            mesh.vertices.push(Vertex {
                pos,
                uv: WHITE_UV,
                color: with_alpha(color, alpha),
            });
        }
    }
    join_rings(&mut mesh, outline.len() as u32, 2);
    Some(Shape::mesh(mesh))
}

fn outline(rect: Rect, r: f32) -> Vec<(Pos2, Vec2)> {
    const STEPS: usize = 6;
    let corners = [
        rect.right_top() + vec2(-r, r),
        rect.right_bottom() + vec2(-r, -r),
        rect.left_bottom() + vec2(r, -r),
        rect.left_top() + vec2(r, r),
    ];
    let mut points = Vec::with_capacity(64);
    for (corner, center) in corners.into_iter().enumerate() {
        for step in 0..=STEPS {
            let angle = FRAC_PI_2 * (corner as f32 - 1.0 + step as f32 / STEPS as f32);
            let normal = Vec2::angled(angle);
            points.push((center + normal * r, normal));
        }
        let &(start, normal) = points.last().unwrap();
        let end = corners[(corner + 1) % corners.len()] + normal * r;
        let segments = (start.distance(end) / 24.0).ceil().clamp(1.0, 48.0) as usize;
        for i in 1..segments {
            points.push((start.lerp(end, i as f32 / segments as f32), normal));
        }
    }
    points
}

fn join_rings(mesh: &mut Mesh, size: u32, bands: u32) {
    for band in 0..bands {
        for point in 0..size {
            let a = band * size + point;
            let b = band * size + (point + 1) % size;
            mesh.indices.extend([a, b, a + size, a + size, b, b + size]);
        }
    }
}
