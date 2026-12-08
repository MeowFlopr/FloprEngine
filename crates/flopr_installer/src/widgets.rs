//! Monotonic spring animation engine, Liquid Glass cards, vector icons/flags, and custom titlebar.

use crate::glass_gpu;
use crate::logo::paint_flopr_logo;
use egui::{
    Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Shape, Stroke, StrokeKind, Ui,
    Vec2,
};
use std::cell::Cell;
use std::time::Instant;

pub const SHELL: Color32 = Color32::from_rgb(10, 15, 24);
pub const PANEL_TINT: Color32 = Color32::from_rgba_premultiplied(20, 27, 39, 175);
pub const ELEVATED: Color32 = Color32::from_rgba_premultiplied(40, 52, 70, 210);
pub const RIM: Color32 = Color32::from_rgba_premultiplied(235, 246, 255, 76);
pub const TEXT: Color32 = Color32::from_rgb(242, 246, 252);
pub const MUTED: Color32 = Color32::from_rgb(164, 178, 198);
pub const ACCENT: Color32 = Color32::from_rgb(78, 205, 196);
pub const SUCCESS: Color32 = Color32::from_rgb(104, 216, 158);
pub const DANGER: Color32 = Color32::from_rgb(242, 108, 126);

pub const LANG_OUT_STAGGER: f32 = 0.04;
pub const LANG_OUT_DUR: f32 = 0.10;
pub const LANG_SWAP_AT: f32 = 0.145;
pub const LANG_IN_STAGGER: f32 = 0.08;
pub const LANG_IN_DUR: f32 = 0.22;
pub const LANG_TOTAL_DUR: f32 = 0.445;

#[derive(Clone, Copy)]
pub struct LangTransition {
    pub target_russian: bool,
    pub elapsed: f32,
    pub swapped: bool,
}

fn transform_lang_shape(
    shape: &mut Shape,
    screen_size: Vec2,
    elapsed: f32,
    swapped: bool,
    exclude_rect: Option<Rect>,
) {
    match shape {
        Shape::Text(ts) => {
            let bounds = ts.visual_bounding_rect();
            if exclude_rect.is_some_and(|r| r.expand(2.0).contains(bounds.center())) {
                return;
            }
            let wave = ((bounds.center().y / screen_size.y.max(1.0)) * 0.75
                + (bounds.center().x / screen_size.x.max(1.0)) * 0.25)
                .clamp(0.0, 1.0);
            if !swapped {
                let u = ((elapsed - wave * LANG_OUT_STAGGER) / LANG_OUT_DUR).clamp(0.0, 1.0);
                let e = u * u * (3.0 - 2.0 * u);
                ts.opacity_factor *= (1.0 - e).clamp(0.0, 1.0);
                ts.pos.y -= e * 5.0;
            } else {
                let u = ((elapsed - LANG_SWAP_AT - wave * LANG_IN_STAGGER) / LANG_IN_DUR)
                    .clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - u).powi(3);
                ts.opacity_factor *= e.clamp(0.0, 1.0);
                ts.pos.y += (1.0 - e) * 6.0;
            }
        }
        Shape::Vec(shapes) => {
            for child in shapes {
                transform_lang_shape(child, screen_size, elapsed, swapped, exclude_rect);
            }
        }
        _ => {}
    }
}

pub fn apply_lang_text_transition(
    shapes: &mut [egui::epaint::ClippedShape],
    screen_size: Vec2,
    elapsed: f32,
    swapped: bool,
    exclude_rect: Option<Rect>,
) {
    for clipped in shapes {
        transform_lang_shape(&mut clipped.shape, screen_size, elapsed, swapped, exclude_rect);
    }
}

pub fn paint_lang_shimmer(painter: &egui::Painter, rect: Rect, elapsed: f32) {
    let progress = (elapsed / LANG_TOTAL_DUR).clamp(0.0, 1.0);
    let envelope = (progress * std::f32::consts::PI).sin().powf(0.8);
    if envelope <= 0.01 {
        return;
    }
    let band_h = (rect.height() * 0.22).clamp(48.0, 120.0);
    let y_center = rect.top() - band_h * 0.4 + (rect.height() + band_h * 0.8) * progress;
    let band = Rect::from_center_size(
        egui::pos2(rect.center().x, y_center),
        Vec2::new(rect.width(), band_h),
    )
    .intersect(rect);
    if !band.is_positive() {
        return;
    }
    let accent = active_accent();
    painter.rect_filled(
        band,
        CornerRadius::ZERO,
        with_alpha(accent, (envelope * 14.0).round() as u8),
    );
}

thread_local! {
    static ACTIVE_ACCENT: Cell<Color32> = const { Cell::new(ACCENT) };
}

pub fn set_active_accent(color: Color32) {
    ACTIVE_ACCENT.with(|c| c.set(color));
}

pub fn active_accent() -> Color32 {
    ACTIVE_ACCENT.with(Cell::get)
}

pub fn on_accent() -> Color32 {
    let c = active_accent();
    let lum = (0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) / 255.0;
    if lum > 0.36 {
        Color32::from_rgb(10, 20, 26)
    } else {
        Color32::WHITE
    }
}

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [r, g, b, alpha] = std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8
    });
    Color32::from_rgba_premultiplied(r, g, b, alpha)
}

pub fn heading(text: &str, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(
        size,
        egui::FontFamily::Name("installer heading".into()),
    ))
}

#[derive(Clone, Copy)]
struct FrameClock {
    last_instant: Instant,
    frame_nr: u64,
    dt: f32,
}

pub fn frame_dt(ctx: &egui::Context) -> f32 {
    let id = egui::Id::unique("inst_frame_clock");
    let frame_nr = ctx.cumulative_frame_nr();
    let now = Instant::now();
    ctx.data_mut(|data| {
        if let Some(mut clock) = data.get_temp::<FrameClock>(id) {
            if clock.frame_nr == frame_nr {
                return clock.dt;
            }
            let elapsed = now.saturating_duration_since(clock.last_instant).as_secs_f32();
            let dt = if elapsed > 0.25 {
                1.0 / 60.0
            } else {
                elapsed.clamp(1.0 / 240.0, 1.0 / 30.0)
            };
            clock.last_instant = now;
            clock.frame_nr = frame_nr;
            clock.dt = dt;
            data.insert_temp(id, clock);
            dt
        } else {
            let dt = 1.0 / 60.0;
            data.insert_temp(
                id,
                FrameClock {
                    last_instant: now,
                    frame_nr,
                    dt,
                },
            );
            dt
        }
    })
}

#[derive(Clone, Copy)]
struct Motion {
    position: f32,
    velocity: f32,
    frame_nr: u64,
}

pub fn reset_motion(ctx: &egui::Context, id: egui::Id, position: f32) {
    let frame_nr = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            Motion {
                position,
                velocity: 0.0,
                frame_nr,
            },
        );
    });
}

pub fn spring_motion(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    stiffness: f32,
    damping: f32,
) -> (f32, f32) {
    let frame_nr = ctx.cumulative_frame_nr();
    let dt = frame_dt(ctx);
    let (pos, vel, active) = ctx.data_mut(|data| {
        let state = data.get_temp_mut_or(
            id,
            Motion {
                position: target,
                velocity: 0.0,
                frame_nr: frame_nr.wrapping_sub(1),
            },
        );
        if state.frame_nr == frame_nr {
            let scale = target.abs().max(1.0);
            let active = (target - state.position).abs() > 0.0012 * scale
                || state.velocity.abs() > 0.015 * scale;
            return (state.position, state.velocity, active);
        }
        let decay = damping * 0.5;
        let delta = state.position - target;
        let amplitude = (-decay * dt).exp();
        let discriminant = stiffness - decay * decay;
        let (cos, wave) = if discriminant > 0.001 {
            let omega = discriminant.sqrt();
            let (sin, cos) = (omega * dt).sin_cos();
            (amplitude * cos, amplitude * sin / omega)
        } else if discriminant < -0.001 {
            let root = (-discriminant).sqrt();
            let slow = ((root - decay) * dt).exp();
            let fast = (-(root + decay) * dt).exp();
            ((slow + fast) * 0.5, (slow - fast) / (2.0 * root))
        } else {
            (amplitude, amplitude * dt)
        };
        state.position = target + delta * cos + (state.velocity + decay * delta) * wave;
        state.velocity =
            state.velocity * cos - (stiffness * delta + decay * state.velocity) * wave;
        state.frame_nr = frame_nr;
        let scale = target.abs().max(1.0);
        let active = (target - state.position).abs() > 0.0012 * scale
            || state.velocity.abs() > 0.015 * scale;
        if !active {
            state.position = target;
            state.velocity = 0.0;
        }
        (state.position, state.velocity, active)
    });
    if active {
        ctx.request_repaint();
    }
    (pos, vel)
}

pub fn spring_scalar(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    stiffness: f32,
    damping: f32,
) -> f32 {
    spring_motion(ctx, id, target, stiffness, damping).0
}

#[derive(Clone, Copy)]
struct Sparkle {
    pos: Pos2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    mix: f32,
}

pub fn trigger_sparkles(ctx: &egui::Context, origin: Pos2, count: usize) {
    let id = egui::Id::unique("inst_sparkles");
    let seed = (ctx.input(|i| i.time) * 1000.0) as u64;
    ctx.data_mut(|d| {
        let list: &mut Vec<Sparkle> = d.get_temp_mut_or_default(id);
        for idx in 0..count {
            let angle = (idx as f32 / count.max(1) as f32) * std::f32::consts::TAU
                + ((seed.wrapping_add(idx as u64 * 37) % 100) as f32 * 0.01);
            let speed = 65.0 + ((seed.wrapping_mul(13).wrapping_add(idx as u64 * 71)) % 95) as f32;
            list.push(Sparkle {
                pos: origin,
                vel: Vec2::new(angle.cos() * speed, angle.sin() * speed - 30.0),
                life: 0.0,
                max_life: 0.50 + (idx % 4) as f32 * 0.1,
                size: 2.8 + (idx % 3) as f32 * 1.2,
                mix: (idx % 4) as f32 * 0.25,
            });
        }
    });
    ctx.request_repaint();
}

pub fn paint_sparkles(ctx: &egui::Context, painter: &egui::Painter) {
    let id = egui::Id::unique("inst_sparkles");
    let dt = frame_dt(ctx);
    let accent = active_accent();
    let mut alive = false;
    let mut shapes = Vec::new();
    ctx.data_mut(|d| {
        let list: &mut Vec<Sparkle> = d.get_temp_mut_or_default(id);
        if list.is_empty() {
            return;
        }
        list.retain_mut(|sp| {
            sp.life += dt;
            if sp.life >= sp.max_life {
                return false;
            }
            sp.vel.y += 150.0 * dt;
            sp.vel *= 1.0 - (2.8 * dt).min(0.4);
            sp.pos += sp.vel * dt;
            let t = 1.0 - (sp.life / sp.max_life);
            let col = with_alpha(
                lerp_color(accent, Color32::WHITE, sp.mix),
                (t * 235.0).round() as u8,
            );
            let r = sp.size * (0.45 + 0.55 * t);
            shapes.push(Shape::convex_polygon(
                vec![
                    sp.pos + Vec2::new(0.0, -r),
                    sp.pos + Vec2::new(r * 0.72, 0.0),
                    sp.pos + Vec2::new(0.0, r),
                    sp.pos + Vec2::new(-r * 0.72, 0.0),
                ],
                col,
                Stroke::NONE,
            ));
            true
        });
        alive = !list.is_empty();
    });
    if !shapes.is_empty() {
        painter.extend(shapes);
    }
    if alive {
        ctx.request_repaint();
    }
}

/// Full-height Liquid Glass panel container using `ui.max_rect()`.
pub fn show_glass_panel<R>(
    ui: &mut Ui,
    corner_radius: u8,
    inner_margin: i8,
    tint_alpha: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(corner_radius)
        .inner_margin(inner_margin);
    frame.show(ui, |ui| {
        let slot = ui.painter().add(Shape::Noop);
        let res = add_contents(ui);
        let rect = frame.widget_rect(ui.max_rect());
        let shape = glass_gpu::glass_card_shape(
            ui.painter(),
            rect,
            f32::from(corner_radius),
            tint_alpha,
        );
        ui.painter().set(slot, shape);
        res
    })
}

/// Content-hugging Liquid Glass card using `ui.min_rect()` so height never bleeds past its content.
pub fn show_glass_card<R>(
    ui: &mut Ui,
    corner_radius: u8,
    inner_margin: i8,
    tint_alpha: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(corner_radius)
        .inner_margin(inner_margin);
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let slot = ui.painter().add(Shape::Noop);
        let res = add_contents(ui);
        let rect = frame.widget_rect(ui.min_rect());
        let shape = glass_gpu::glass_card_shape(
            ui.painter(),
            rect,
            f32::from(corner_radius),
            tint_alpha,
        );
        ui.painter().set(slot, shape);
        res
    })
}

pub fn draw_flag_ru(painter: &egui::Painter, rect: Rect) {
    let h = rect.height() / 3.0;
    let top = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + h));
    let mid = Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + h),
        egui::pos2(rect.right(), rect.top() + h * 2.0),
    );
    let bot = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + h * 2.0), rect.max);
    let r = (rect.height() * 0.18).round() as u8;
    painter.rect_filled(
        top,
        CornerRadius {
            nw: r,
            ne: r,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(242, 245, 250),
    );
    painter.rect_filled(mid, CornerRadius::ZERO, Color32::from_rgb(28, 92, 224));
    painter.rect_filled(
        bot,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: r,
            se: r,
        },
        Color32::from_rgb(220, 56, 62),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(r),
        Stroke::new(0.8, with_alpha(Color32::WHITE, 70)),
        StrokeKind::Inside,
    );
}

pub fn draw_flag_en(painter: &egui::Painter, rect: Rect) {
    let r = (rect.height() * 0.18).round() as u8;
    let c = rect.center();
    let clipped = painter.with_clip_rect(rect);
    clipped.rect_filled(rect, CornerRadius::same(r), Color32::from_rgb(22, 52, 128));
    let diag_w = (rect.height() * 0.18).max(2.0);
    clipped.line_segment(
        [rect.left_top(), rect.right_bottom()],
        Stroke::new(diag_w, Color32::WHITE),
    );
    clipped.line_segment(
        [rect.right_top(), rect.left_bottom()],
        Stroke::new(diag_w, Color32::WHITE),
    );
    clipped.line_segment(
        [rect.left_top(), rect.right_bottom()],
        Stroke::new((diag_w * 0.5).max(1.0), Color32::from_rgb(214, 48, 56)),
    );
    clipped.line_segment(
        [rect.right_top(), rect.left_bottom()],
        Stroke::new((diag_w * 0.5).max(1.0), Color32::from_rgb(214, 48, 56)),
    );
    let cross_w = (rect.height() * 0.28).max(3.0);
    clipped.line_segment(
        [egui::pos2(rect.left(), c.y), egui::pos2(rect.right(), c.y)],
        Stroke::new(cross_w, Color32::WHITE),
    );
    clipped.line_segment(
        [egui::pos2(c.x, rect.top()), egui::pos2(c.x, rect.bottom())],
        Stroke::new(cross_w, Color32::WHITE),
    );
    let inner_w = (cross_w * 0.56).max(1.5);
    clipped.line_segment(
        [egui::pos2(rect.left(), c.y), egui::pos2(rect.right(), c.y)],
        Stroke::new(inner_w, Color32::from_rgb(214, 48, 56)),
    );
    clipped.line_segment(
        [egui::pos2(c.x, rect.top()), egui::pos2(c.x, rect.bottom())],
        Stroke::new(inner_w, Color32::from_rgb(214, 48, 56)),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(r),
        Stroke::new(0.8, with_alpha(Color32::WHITE, 70)),
        StrokeKind::Inside,
    );
}

pub fn draw_checkmark(painter: &egui::Painter, rect: Rect, color: Color32, width: f32) {
    let p0 = egui::pos2(rect.left() + rect.width() * 0.20, rect.top() + rect.height() * 0.54);
    let p1 = egui::pos2(rect.left() + rect.width() * 0.43, rect.top() + rect.height() * 0.76);
    let p2 = egui::pos2(rect.left() + rect.width() * 0.82, rect.top() + rect.height() * 0.26);
    painter.add(Shape::line(vec![p0, p1, p2], Stroke::new(width, color)));
}

pub fn draw_lang_toggle(ui: &mut Ui, russian: &mut bool) -> bool {
    let accent = active_accent();
    let ink_active = on_accent();
    let font = FontId::new(12.5, egui::FontFamily::Name("installer heading".into()));
    let total_w = ui.available_width().min(196.0).max(128.0);
    let h = 30.0;
    let (container, _) = ui.allocate_exact_size(Vec2::new(total_w, h), egui::Sense::hover());
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("inst_lang_toggle_rect"), container));
    ui.painter().rect(
        container,
        CornerRadius::same(15),
        with_alpha(SHELL, 175),
        Stroke::new(1.0, RIM),
        StrokeKind::Inside,
    );

    let half_w = (total_w - 8.0) * 0.5;
    let rects = [
        Rect::from_min_size(
            egui::pos2(container.left() + 3.0, container.top() + 3.0),
            Vec2::new(half_w, h - 6.0),
        ),
        Rect::from_min_size(
            egui::pos2(container.left() + 5.0 + half_w, container.top() + 3.0),
            Vec2::new(half_w, h - 6.0),
        ),
    ];
    let active_idx = usize::from(!*russian);
    let base_id = ui.scope_id().with("sidebar_lang_flag");
    let (anim_x, vel_x) = spring_motion(
        ui.ctx(),
        base_id.with("x"),
        rects[active_idx].left() - container.left(),
        350.0,
        22.0,
    );
    let stretch = (vel_x.abs() * 0.012).min(6.0);
    let pill = Rect::from_min_size(
        egui::pos2(container.left() + anim_x - stretch * 0.5, container.top() + 3.0),
        Vec2::new((half_w + stretch).max(20.0), h - 6.0),
    )
    .intersect(container.shrink2(Vec2::new(2.0, 3.0)));
    ui.painter().rect(
        pill,
        CornerRadius::same(12),
        accent,
        Stroke::new(1.0, with_alpha(Color32::WHITE, 95)),
        StrokeKind::Inside,
    );

    let mut changed = false;
    for (idx, ((is_ru, label), r)) in [(true, "RU"), (false, "EN")]
        .into_iter()
        .zip(rects.iter())
        .enumerate()
    {
        let resp = ui.interact(*r, base_id.with(idx), egui::Sense::click());
        let active_t = spring_scalar(
            ui.ctx(),
            base_id.with(("a", idx)),
            if idx == active_idx { 1.0 } else { 0.0 },
            420.0,
            26.0,
        )
        .clamp(0.0, 1.0);
        let flag_rect = Rect::from_center_size(
            egui::pos2(r.center().x - 12.0, r.center().y),
            Vec2::new(16.0, 11.0),
        );
        if is_ru {
            draw_flag_ru(ui.painter(), flag_rect);
        } else {
            draw_flag_en(ui.painter(), flag_rect);
        }
        let idle = if resp.hovered() { TEXT } else { MUTED };
        ui.painter().text(
            egui::pos2(flag_rect.right() + 6.0, r.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font.clone(),
            lerp_color(idle, ink_active, active_t),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && *russian != is_ru {
            *russian = is_ru;
            changed = true;
        }
    }
    changed
}

pub fn draw_primary_button(ui: &mut Ui, label: &str, min_size: Vec2, enabled: bool) -> Response {
    let accent = active_accent();
    let ink = on_accent();
    let font = FontId::new(13.5, egui::FontFamily::Name("installer heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), ink);
    let w = (galley.size().x + 32.0).max(min_size.x);
    let h = min_size.y.max(36.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    let hover_raw = spring_scalar(
        ui.ctx(),
        response.id.with("h"),
        if enabled && response.hovered() { 1.0 } else { 0.0 },
        420.0,
        22.0,
    );
    let hover_t = hover_raw.clamp(0.0, 1.0);
    let press_raw = spring_scalar(
        ui.ctx(),
        response.id.with("p"),
        if enabled && response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        560.0,
        26.0,
    );
    let paint_rect = rect.expand(hover_raw * 0.7).shrink(press_raw * 1.4);
    if ui.is_rect_visible(paint_rect) {
        let base = if enabled {
            accent
        } else {
            with_alpha(accent, 85)
        };
        let fill = lerp_color(base, Color32::WHITE, hover_t * 0.16);
        let r = (paint_rect.height() * 0.5).clamp(10.0, 22.0) as u8;
        if hover_t > 0.04 {
            ui.painter().rect_filled(
                paint_rect.expand(hover_t * 2.5),
                CornerRadius::same(r.saturating_add(2)),
                with_alpha(accent, (hover_t * 40.0).round() as u8),
            );
        }
        ui.painter().rect(
            paint_rect,
            CornerRadius::same(r),
            fill,
            Stroke::new(
                1.0,
                with_alpha(Color32::WHITE, (70.0 + hover_t * 60.0).round() as u8),
            ),
            StrokeKind::Inside,
        );
        ui.painter().text(
            paint_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            if enabled { ink } else { MUTED },
        );
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn draw_tonal_button(ui: &mut Ui, label: &str, min_size: Vec2) -> Response {
    let accent = active_accent();
    let font = FontId::new(13.5, egui::FontFamily::Name("installer heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let w = (galley.size().x + 28.0).max(min_size.x);
    let h = min_size.y.max(34.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());
    let hover_raw = spring_scalar(
        ui.ctx(),
        response.id.with("h"),
        if response.hovered() { 1.0 } else { 0.0 },
        400.0,
        22.0,
    );
    let hover_t = hover_raw.clamp(0.0, 1.0);
    let press_raw = spring_scalar(
        ui.ctx(),
        response.id.with("p"),
        if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        540.0,
        26.0,
    );
    let paint_rect = rect.expand(hover_raw * 0.5).shrink(press_raw * 1.1);
    if ui.is_rect_visible(paint_rect) {
        let fill = lerp_color(PANEL_TINT, ELEVATED, hover_t);
        let stroke = lerp_color(RIM, accent, hover_t * 0.55);
        let r = (paint_rect.height() * 0.5).clamp(10.0, 20.0) as u8;
        ui.painter().rect(
            paint_rect,
            CornerRadius::same(r),
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        ui.painter().text(
            paint_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            TEXT,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn draw_pill_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let accent = active_accent();
    let ink = on_accent();
    let font = FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let switch_w = 42.0;
    let switch_h = 22.0;
    let total_w = switch_w + 10.0 + galley.size().x + 4.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(total_w, 26.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let (on_raw, on_vel) = spring_motion(
        ui.ctx(),
        response.id.with("sw_on"),
        if *value { 1.0 } else { 0.0 },
        350.0,
        22.0,
    );
    let on_t = on_raw.clamp(0.0, 1.0);
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("sw_hov"),
        if response.hovered() { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let track = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - switch_h * 0.5),
            Vec2::new(switch_w, switch_h),
        );
        let fill = lerp_color(with_alpha(ELEVATED, 190), accent, on_t);
        let stroke = lerp_color(RIM, with_alpha(Color32::WHITE, 95), on_t.max(hover_t * 0.4));
        ui.painter().rect(
            track,
            CornerRadius::same(11),
            fill,
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
        let knob_r = 6.6 + 1.6 * on_t + 0.7 * hover_t;
        let stretch = (on_vel.abs() * 0.9).min(4.5);
        let x_off = track.left() + 11.0;
        let x_on = track.right() - 11.0;
        let cx = (x_off + (x_on - x_off) * on_raw).clamp(track.left() + 9.0, track.right() - 9.0);
        let knob = Rect::from_center_size(
            egui::pos2(cx, track.center().y),
            Vec2::new(knob_r * 2.0 + stretch, knob_r * 2.0 - stretch * 0.18),
        );
        ui.painter().rect_filled(
            knob,
            CornerRadius::same(10),
            lerp_color(MUTED, ink, on_t),
        );
        ui.painter().text(
            egui::pos2(track.right() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            lerp_color(TEXT, Color32::WHITE, hover_t * 0.25),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn draw_segmented_group<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    if items.is_empty() {
        return false;
    }
    let accent = active_accent();
    let ink = on_accent();
    let font = FontId::new(12.5, egui::FontFamily::Name("installer heading".into()));
    let mut widths = Vec::with_capacity(items.len());
    let mut total_w = 6.0;
    for (_, label) in items {
        let g = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), font.clone(), TEXT);
        let w = (g.size().x + 20.0).max(48.0);
        widths.push(w);
        total_w += w + 2.0;
    }
    total_w += 2.0;
    let h = 30.0;
    let (container, _) = ui.allocate_exact_size(Vec2::new(total_w, h), egui::Sense::hover());
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("inst_lang_toggle_rect"), container));
    ui.painter().rect(
        container,
        CornerRadius::same(15),
        with_alpha(SHELL, 175),
        Stroke::new(1.0, RIM),
        StrokeKind::Inside,
    );

    let active_idx = items.iter().position(|(v, _)| v == current).unwrap_or(0);
    let mut x = container.left() + 3.0;
    let mut rects = Vec::with_capacity(items.len());
    for w in &widths {
        rects.push(Rect::from_min_size(
            egui::pos2(x, container.top() + 3.0),
            Vec2::new(*w, h - 6.0),
        ));
        x += *w + 2.0;
    }
    let target = rects[active_idx];
    let base_id = ui.scope_id().with(id_salt);
    let (anim_x, vel_x) = spring_motion(
        ui.ctx(),
        base_id.with("x"),
        target.left() - container.left(),
        350.0,
        22.0,
    );
    let anim_w = spring_scalar(ui.ctx(), base_id.with("w"), target.width(), 350.0, 23.0);
    let stretch = (vel_x.abs() * 0.012).min(6.0);
    let pill = Rect::from_min_size(
        egui::pos2(container.left() + anim_x - stretch * 0.5, container.top() + 3.0),
        Vec2::new((anim_w + stretch).max(16.0), h - 6.0),
    )
    .intersect(container.shrink2(Vec2::new(2.0, 3.0)));
    ui.painter().rect(
        pill,
        CornerRadius::same(12),
        accent,
        Stroke::new(1.0, with_alpha(Color32::WHITE, 95)),
        StrokeKind::Inside,
    );

    let mut changed = false;
    for (idx, ((val, label), r)) in items.iter().zip(rects.iter()).enumerate() {
        let resp = ui.interact(*r, base_id.with(idx), egui::Sense::click());
        let active_t = spring_scalar(
            ui.ctx(),
            base_id.with(("act", idx)),
            if idx == active_idx { 1.0 } else { 0.0 },
            420.0,
            26.0,
        )
        .clamp(0.0, 1.0);
        let idle = if resp.hovered() { TEXT } else { MUTED };
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            font.clone(),
            lerp_color(idle, ink, active_t),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && idx != active_idx {
            *current = *val;
            changed = true;
        }
    }
    changed
}

pub fn draw_interactive_logo(ui: &mut Ui, size: f32) -> Response {
    let accent = active_accent();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let id = ui.scope_id().with("inst_logo");
    let clicks_id = id.with("clicks");
    let target_id = id.with("spin_target");
    if response.clicked() {
        let clicks = ui.ctx().data_mut(|d| {
            let c: &mut u32 = d.get_temp_mut_or(clicks_id, 0);
            *c = c.wrapping_add(1);
            *c
        });
        ui.ctx()
            .data_mut(|d| d.insert_temp(target_id, clicks as f32 * std::f32::consts::TAU));
        trigger_sparkles(ui.ctx(), rect.center(), 10);
    }
    let target = ui.ctx().data(|d| d.get_temp::<f32>(target_id).unwrap_or(0.0));
    let spin = spring_scalar(ui.ctx(), id.with("spin"), target, 210.0, 14.0);
    let hover = spring_scalar(
        ui.ctx(),
        id.with("hov"),
        if response.hovered() { 1.0 } else { 0.0 },
        360.0,
        18.0,
    );
    let press = spring_scalar(
        ui.ctx(),
        id.with("prs"),
        if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        520.0,
        24.0,
    );
    if ui.is_rect_visible(rect) {
        if hover > 0.05 {
            ui.painter().circle_filled(
                rect.center(),
                size * 0.68,
                with_alpha(accent, (hover * 38.0).round() as u8),
            );
        }
        paint_flopr_logo(ui.painter(), rect, spin, 1.0 + hover * 0.09 - press * 0.12);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn handle_frameless_resize(ctx: &egui::Context, window: &winit::window::Window) {
    if window.is_maximized() {
        return;
    }
    let pos = ctx.input(|i| i.pointer.hover_pos());
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    let Some(pos) = pos else {
        return;
    };
    let rect = ctx.content_rect();
    let edge = 6.0;
    let left = pos.x <= rect.left() + edge;
    let right = pos.x >= rect.right() - edge;
    let top = pos.y <= rect.top() + edge;
    let bottom = pos.y >= rect.bottom() - edge;

    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => Some(winit::window::ResizeDirection::NorthWest),
        (_, true, true, _) => Some(winit::window::ResizeDirection::NorthEast),
        (true, _, _, true) => Some(winit::window::ResizeDirection::SouthWest),
        (_, true, _, true) => Some(winit::window::ResizeDirection::SouthEast),
        (true, _, _, _) => Some(winit::window::ResizeDirection::West),
        (_, true, _, _) => Some(winit::window::ResizeDirection::East),
        (_, _, true, _) => Some(winit::window::ResizeDirection::North),
        (_, _, _, true) => Some(winit::window::ResizeDirection::South),
        _ => None,
    };
    let Some(dir) = dir else {
        return;
    };
    let cursor = match dir {
        winit::window::ResizeDirection::North | winit::window::ResizeDirection::South => {
            egui::CursorIcon::ResizeVertical
        }
        winit::window::ResizeDirection::East | winit::window::ResizeDirection::West => {
            egui::CursorIcon::ResizeHorizontal
        }
        winit::window::ResizeDirection::NorthWest | winit::window::ResizeDirection::SouthEast => {
            egui::CursorIcon::ResizeNwSe
        }
        winit::window::ResizeDirection::NorthEast | winit::window::ResizeDirection::SouthWest => {
            egui::CursorIcon::ResizeNeSw
        }
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        let _ = window.drag_resize_window(dir);
    }
}

pub fn draw_window_titlebar(
    ui: &mut Ui,
    window: &winit::window::Window,
    title: &str,
    resizable: bool,
    allow_close: bool,
) -> bool {
    let mut close_clicked = false;
    egui::Panel::top("inst_custom_titlebar")
        .exact_size(34.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin::symmetric(14, 0)),
        )
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            let controls_w = if resizable { 104.0 } else { 70.0 };
            let drag_rect = Rect::from_min_max(
                full_rect.min,
                egui::pos2(
                    (full_rect.right() - controls_w).max(full_rect.left() + 40.0),
                    full_rect.bottom(),
                ),
            );
            let drag_resp = ui.interact(
                drag_rect,
                egui::Id::unique("inst_titlebar_drag"),
                egui::Sense::click_and_drag(),
            );
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                let _ = window.drag_window();
            }
            if resizable && drag_resp.double_clicked() {
                window.set_maximized(!window.is_maximized());
            }

            let logo_rect = Rect::from_center_size(
                egui::pos2(full_rect.left() + 8.0, full_rect.center().y),
                Vec2::splat(16.0),
            );
            paint_flopr_logo(ui.painter(), logo_rect, 0.0, 1.0);
            ui.painter().text(
                egui::pos2(logo_rect.right() + 8.0, full_rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                FontId::new(12.5, egui::FontFamily::Name("installer heading".into())),
                MUTED,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if allow_close && caption_btn(ui, CaptionKind::Close).clicked() {
                    close_clicked = true;
                }
                if resizable {
                    let is_max = window.is_maximized();
                    let kind = if is_max {
                        CaptionKind::Restore
                    } else {
                        CaptionKind::Maximize
                    };
                    if caption_btn(ui, kind).clicked() {
                        window.set_maximized(!is_max);
                    }
                }
                if caption_btn(ui, CaptionKind::Minimize).clicked() {
                    window.set_minimized(true);
                }
            });
        });
    close_clicked
}

#[derive(Clone, Copy)]
enum CaptionKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn caption_btn(ui: &mut Ui, kind: CaptionKind) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 22.0), egui::Sense::click());
    let hov = spring_scalar(
        ui.ctx(),
        resp.id.with("cap_h"),
        if resp.hovered() { 1.0 } else { 0.0 },
        450.0,
        26.0,
    )
    .clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let base_hover = if matches!(kind, CaptionKind::Close) {
            with_alpha(DANGER, 210)
        } else {
            with_alpha(Color32::WHITE, 38)
        };
        let fill = lerp_color(Color32::TRANSPARENT, base_hover, hov);
        if fill.a() > 2 {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(7), fill);
        }
        let stroke_col = if matches!(kind, CaptionKind::Close) && hov > 0.2 {
            Color32::WHITE
        } else {
            lerp_color(MUTED, TEXT, hov)
        };
        let stroke = Stroke::new(1.35, stroke_col);
        let c = rect.center();
        match kind {
            CaptionKind::Minimize => {
                ui.painter()
                    .line_segment([c + Vec2::new(-4.5, 0.5), c + Vec2::new(4.5, 0.5)], stroke);
            }
            CaptionKind::Maximize => {
                ui.painter().rect_stroke(
                    Rect::from_center_size(c, Vec2::splat(8.5)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Middle,
                );
            }
            CaptionKind::Restore => {
                ui.painter().rect_stroke(
                    Rect::from_center_size(c + Vec2::new(-1.2, 1.2), Vec2::splat(7.0)),
                    CornerRadius::same(1),
                    stroke,
                    StrokeKind::Middle,
                );
                ui.painter().add(Shape::line(
                    vec![
                        c + Vec2::new(-2.2, -3.5),
                        c + Vec2::new(4.5, -3.5),
                        c + Vec2::new(4.5, 2.2),
                    ],
                    stroke,
                ));
            }
            CaptionKind::Close => {
                ui.painter()
                    .line_segment([c + Vec2::new(-4.0, -4.0), c + Vec2::new(4.0, 4.0)], stroke);
                ui.painter()
                    .line_segment([c + Vec2::new(4.0, -4.0), c + Vec2::new(-4.0, 4.0)], stroke);
            }
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
