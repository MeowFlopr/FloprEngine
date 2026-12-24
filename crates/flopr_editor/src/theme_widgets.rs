use crate::icon::{Icon, paint_flopr_logo_styled};
use crate::locale::{Language, tr};
use crate::theme::{
    SpringConfig, frame_dt, lerp_color, paint_glass_sheen, palette, spring_motion, spring_scalar,
    with_alpha,
};
use egui::{Color32, CornerRadius, Pos2, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2};

pub(crate) const LANG_OUT_STAGGER: f32 = 0.04;
pub(crate) const LANG_OUT_DUR: f32 = 0.10;
pub(crate) const LANG_SWAP_AT: f32 = 0.145;
pub(crate) const LANG_IN_STAGGER: f32 = 0.08;
pub(crate) const LANG_IN_DUR: f32 = 0.22;
pub(crate) const LANG_TOTAL_DUR: f32 = 0.445;

#[derive(Clone, Copy)]
pub(crate) struct LangTransition {
    pub target: Language,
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

pub(crate) fn apply_lang_text_transition(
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

pub(crate) fn paint_lang_shimmer(painter: &egui::Painter, rect: Rect, elapsed: f32) {
    let progress = (elapsed / LANG_TOTAL_DUR).clamp(0.0, 1.0);
    let envelope = (progress * std::f32::consts::PI).sin().powf(0.8);
    if envelope <= 0.01 {
        return;
    }
    let band_h = (rect.height() * 0.20).clamp(52.0, 136.0);
    let y_center = rect.top() - band_h * 0.4 + (rect.height() + band_h * 0.8) * progress;
    let band = Rect::from_center_size(
        egui::pos2(rect.center().x, y_center),
        Vec2::new(rect.width(), band_h),
    )
    .intersect(rect);
    if !band.is_positive() {
        return;
    }
    let p = palette();
    painter.rect_filled(
        band,
        CornerRadius::ZERO,
        with_alpha(p.accent, (envelope * 14.0).round() as u8),
    );
}

#[derive(Clone, Copy)]
struct PressRipple {
    pos: Pos2,
    life: f32,
    max_life: f32,
    max_radius: f32,
}

pub(crate) fn trigger_sparkle_burst(ctx: &egui::Context, origin: Pos2, _count: usize) {
    let p = palette();
    if !p.playful_motion || p.is_pro_studio() {
        return;
    }
    let id = egui::Id::unique("flopr_press_ripples");
    ctx.data_mut(|d| {
        let list: &mut Vec<PressRipple> = d.get_temp_mut_or_default(id);
        list.push(PressRipple {
            pos: origin,
            life: 0.0,
            max_life: 0.30,
            max_radius: 26.0,
        });
        if list.len() > 8 {
            let excess = list.len() - 8;
            list.drain(0..excess);
        }
    });
    ctx.request_repaint();
}

pub(crate) fn paint_sparkles(ctx: &egui::Context, painter: &egui::Painter) {
    let id = egui::Id::unique("flopr_press_ripples");
    let dt = frame_dt(ctx);
    let p = palette();
    if !p.playful_motion || p.is_pro_studio() {
        ctx.data_mut(|data| data.remove::<Vec<PressRipple>>(id));
        return;
    }
    let mut alive = false;
    let mut shapes = Vec::new();
    ctx.data_mut(|d| {
        let list: &mut Vec<PressRipple> = d.get_temp_mut_or_default(id);
        if list.is_empty() {
            return;
        }
        list.retain_mut(|rp| {
            rp.life += dt;
            if rp.life >= rp.max_life {
                return false;
            }
            let u = (rp.life / rp.max_life).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - u).powi(3);
            let fade = 1.0 - u;
            let radius = 6.0 + (rp.max_radius - 6.0) * e;
            shapes.push(Shape::circle_stroke(
                rp.pos,
                radius,
                Stroke::new(1.5 * fade, with_alpha(p.accent, (fade * 120.0).round() as u8)),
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

pub(crate) fn draw_ambient_backdrop(
    painter: &egui::Painter,
    rect: Rect,
    time: f64,
    pointer_pos: Option<Pos2>,
) {
    let p = palette();
    if p.is_glass() {
        crate::glass::paint_backdrop(painter, rect, p);
        return;
    }
    painter.rect_filled(rect, 0.0, p.shell);
    if !p.playful_motion || p.is_pro_studio() {
        return;
    }

    let t = time as f32;
    let glow_a = 18;
    let glow_b = 12;

    let c1 = Pos2::new(
        rect.left() + rect.width() * (0.20 + 0.04 * (t * 0.27).sin()),
        rect.top() + rect.height() * (0.18 + 0.04 * (t * 0.21).cos()),
    );
    let c2 = Pos2::new(
        rect.left() + rect.width() * (0.80 + 0.04 * (t * 0.23).cos()),
        rect.top() + rect.height() * (0.76 + 0.05 * (t * 0.19).sin()),
    );
    let r_base = rect.width().max(rect.height()) * 0.36;

    for (center, radius, alpha, col) in [
        (c1, r_base, glow_a, p.accent),
        (
            c1,
            r_base * 0.52,
            glow_a / 2,
            lerp_color(p.accent, Color32::WHITE, 0.25),
        ),
        (
            c2,
            r_base * 0.92,
            glow_b,
            lerp_color(p.accent, Color32::from_rgb(110, 155, 255), 0.65),
        ),
    ] {
        if alpha > 0 {
            painter.circle_filled(center, radius, with_alpha(col, alpha));
        }
    }

    if let Some(cursor) = pointer_pos.filter(|pos| rect.contains(*pos)) {
        painter.circle_filled(cursor, 135.0, with_alpha(p.accent, 8));
    }
}

pub(crate) fn draw_tactile_tab(
    ui: &mut Ui,
    active: bool,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    let p = palette();
    let text_font = egui::FontId::new(13.5, egui::FontFamily::Name("editor heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(tr(label).to_owned(), text_font.clone(), p.text);
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let desired = Vec2::new(galley.size().x + icon_w + 22.0, 28.0);
    let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());

    let hovered = response.hovered() || response.has_focus();
    let hover_raw = spring_scalar(
        ui.ctx(),
        response.id.with("tab_hover"),
        if hovered { 1.0 } else { 0.0 },
        380.0,
        26.0,
    );
    let hover_t = hover_raw.clamp(0.0, 1.0);
    let active_raw = spring_scalar(
        ui.ctx(),
        response.id.with("tab_active"),
        if active { 1.0 } else { 0.0 },
        340.0,
        21.0,
    );
    let active_t = active_raw.clamp(0.0, 1.0);

    if ui.is_rect_visible(rect) {
        let bounce = 1.0 + (active_raw - active_t).abs() * 0.05;
        let pill_rect = rect
            .shrink2(Vec2::new(1.0, 1.5))
            .expand2(Vec2::new((bounce - 1.0) * 8.0, 0.0));
        let radius = if p.is_glass() { 13 } else { 14 };
        let idle_hover = lerp_color(Color32::TRANSPARENT, p.elevated, hover_t * 0.72);
        let active_bg = if p.is_glass() {
            with_alpha(lerp_color(p.header, p.selected, 0.75), 220)
        } else {
            p.selected
        };
        let bg = lerp_color(idle_hover, active_bg, active_t);

        if bg.a() > 2 {
            let stroke_col = if p.is_glass() {
                lerp_color(
                    Color32::TRANSPARENT,
                    p.glass_rim,
                    active_t.max(hover_t * 0.55),
                )
            } else {
                lerp_color(
                    Color32::TRANSPARENT,
                    with_alpha(p.accent, 110),
                    active_t * 0.8,
                )
            };
            ui.painter().rect(
                pill_rect,
                CornerRadius::same(radius),
                bg,
                Stroke::new(1.0, stroke_col),
                StrokeKind::Inside,
            );
            if p.is_glass() && active_t > 0.15 {
                paint_glass_sheen(ui.painter(), pill_rect, radius);
            }
        }

        let content_col = lerp_color(p.muted, p.text, active_t.max(hover_t * 0.85));
        let icon_col = lerp_color(p.muted, p.accent, active_t);
        let mut cx = pill_rect.left() + 10.0;
        if let Some(ic) = icon {
            let ic_rect = Rect::from_center_size(
                egui::pos2(cx + 7.0, pill_rect.center().y),
                Vec2::splat(15.0),
            );
            ic.paint(ui, ic_rect, icon_col);
            cx += 20.0;
        }
        ui.painter().text(
            egui::pos2(cx, pill_rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(label),
            text_font,
            content_col,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn draw_primary_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    min_size: Vec2,
    base_fill: Color32,
) -> Response {
    let p = palette();
    let font = egui::FontId::new(13.5, egui::FontFamily::Name("editor heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(tr(label).to_owned(), font.clone(), p.on_primary);
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let w = (galley.size().x + icon_w + 28.0).max(min_size.x);
    let h = min_size.y.max(30.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());

    let hover_raw = spring_scalar(
        ui.ctx(),
        response.id.with("cta_hover"),
        if response.hovered() || response.has_focus() {
            1.0
        } else {
            0.0
        },
        420.0,
        22.0,
    );
    let hover_t = hover_raw.clamp(0.0, 1.0);
    let press_raw = spring_scalar(
        ui.ctx(),
        response.id.with("cta_press"),
        if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        580.0,
        26.0,
    );
    let press_t = press_raw.clamp(0.0, 1.0);

    let paint_rect = rect
        .expand(hover_raw * 0.65)
        .shrink(press_raw * 1.45);
    if ui.is_rect_visible(paint_rect) {
        let effective_fill = if base_fill == crate::theme::PRIMARY {
            p.primary
        } else {
            base_fill
        };
        let hover_col = lerp_color(effective_fill, Color32::WHITE, 0.14);
        let fill = lerp_color(effective_fill, hover_col, hover_t);

        let full_r = (paint_rect.height() * 0.5).round();
        let pressed_r = (paint_rect.height() * 0.30).round();
        let r = if p.is_pro_studio() {
            6
        } else if p.is_glass() {
            (full_r - press_t * 2.0).clamp(8.0, 22.0) as u8
        } else {
            crate::theme::morph_corner_radius(press_t, full_r, pressed_r)
        };

        if !p.is_glass() && hover_t > 0.05 {
            ui.painter().rect_filled(
                paint_rect.expand(hover_t * 2.5),
                CornerRadius::same(r.saturating_add(2)),
                with_alpha(fill, (hover_t * 34.0).round() as u8),
            );
        }

        let border = if p.is_glass() {
            with_alpha(Color32::WHITE, (46.0 + hover_t * 50.0).round() as u8)
        } else {
            lerp_color(
                with_alpha(Color32::WHITE, 28),
                with_alpha(Color32::WHITE, 90),
                hover_t,
            )
        };
        ui.painter().rect(
            paint_rect,
            CornerRadius::same(r),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        paint_glass_sheen(ui.painter(), paint_rect, r);

        let ink = if effective_fill == p.primary {
            p.on_primary
        } else {
            Color32::WHITE
        };
        let total_w = galley.size().x + icon_w;
        let mut cx = paint_rect.center().x - total_w * 0.5;
        if let Some(ic) = icon {
            let ic_rect = Rect::from_center_size(
                egui::pos2(cx + 7.5, paint_rect.center().y),
                Vec2::splat(15.0),
            );
            ic.paint(ui, ic_rect, ink);
            cx += 20.0;
        }
        ui.painter().text(
            egui::pos2(cx, paint_rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(label),
            font,
            ink,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn draw_tonal_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    min_size: Vec2,
) -> Response {
    let p = palette();
    let font = egui::FontId::new(13.5, egui::FontFamily::Name("editor heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(tr(label).to_owned(), font.clone(), p.text);
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let w = (galley.size().x + icon_w + 26.0).max(min_size.x);
    let h = min_size.y.max(30.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());

    let hover_raw = spring_scalar(
        ui.ctx(),
        response.id.with("tonal_hover"),
        if response.hovered() || response.has_focus() {
            1.0
        } else {
            0.0
        },
        400.0,
        22.0,
    );
    let hover_t = hover_raw.clamp(0.0, 1.0);
    let press_raw = spring_scalar(
        ui.ctx(),
        response.id.with("tonal_press"),
        if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        560.0,
        26.0,
    );
    let press_t = press_raw.clamp(0.0, 1.0);

    let paint_rect = rect
        .expand(hover_raw * 0.5)
        .shrink(press_raw * 1.2);
    if ui.is_rect_visible(paint_rect) {
        let base = if p.is_glass() { p.glass_pill } else { p.header };
        let fill = lerp_color(base, p.elevated, hover_t);
        let stroke_col = if p.is_glass() {
            lerp_color(p.glass_rim, p.accent, hover_t * 0.45)
        } else {
            lerp_color(with_alpha(p.border, 120), p.accent, hover_t * 0.65)
        };
        let r = if p.is_pro_studio() {
            5
        } else {
            crate::theme::morph_corner_radius(press_t, paint_rect.height() * 0.5, paint_rect.height() * 0.30)
        };
        ui.painter().rect(
            paint_rect,
            CornerRadius::same(r),
            fill,
            Stroke::new(1.0, stroke_col),
            StrokeKind::Inside,
        );
        if p.is_glass() {
            paint_glass_sheen(ui.painter(), paint_rect, r);
        }

        let ink = lerp_color(p.text, Color32::WHITE, hover_t * 0.3);
        let total_w = galley.size().x + icon_w;
        let mut cx = paint_rect.center().x - total_w * 0.5;
        if let Some(ic) = icon {
            let ic_rect = Rect::from_center_size(
                egui::pos2(cx + 7.5, paint_rect.center().y),
                Vec2::splat(15.0),
            );
            ic.paint(ui, ic_rect, lerp_color(p.muted, p.accent, hover_t));
            cx += 20.0;
        }
        ui.painter().text(
            egui::pos2(cx, paint_rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(label),
            font,
            ink,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn draw_segmented_group<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    if items.is_empty() {
        return false;
    }
    let p = palette();
    let font = egui::FontId::new(12.5, egui::FontFamily::Name("editor heading".into()));
    let mut widths = Vec::with_capacity(items.len());
    let mut total_w = 6.0;
    for (_, label) in items {
        let g = ui
            .painter()
            .layout_no_wrap(tr(label).to_owned(), font.clone(), p.text);
        let w = (g.size().x + 18.0).max(34.0);
        widths.push(w);
        total_w += w + 2.0;
    }
    total_w += 2.0;

    let h = 26.0;
    let (container_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), egui::Sense::hover());
    let enabled = ui.is_enabled();

    let bg = if p.is_glass() {
        with_alpha(p.shell, 175)
    } else {
        p.shell
    };
    ui.painter().rect(
        container_rect,
        CornerRadius::same(13),
        bg,
        Stroke::new(
            1.0,
            if p.is_glass() {
                p.glass_rim
            } else {
                with_alpha(p.border, 130)
            },
        ),
        StrokeKind::Inside,
    );

    let active_idx = items.iter().position(|(v, _)| v == current).unwrap_or(0);
    let mut x_cursor = container_rect.left() + 3.0;
    let mut item_rects = Vec::with_capacity(items.len());
    for w in &widths {
        let r = Rect::from_min_size(
            egui::pos2(x_cursor, container_rect.top() + 2.5),
            Vec2::new(*w, h - 5.0),
        );
        item_rects.push(r);
        x_cursor += *w + 2.0;
    }

    let target_rect = item_rects[active_idx];
    let base_id = ui.scope_id().with(id_salt);
    let (anim_x, vel_x) = spring_motion(
        ui.ctx(),
        base_id.with("seg_x"),
        target_rect.left() - container_rect.left(),
        SpringConfig::FLUID,
    );
    let anim_w = spring_scalar(
        ui.ctx(),
        base_id.with("seg_w"),
        target_rect.width(),
        350.0,
        23.0,
    );
    // Subtle liquid stretch proportional to horizontal slide velocity.
    let stretch = (vel_x.abs() * 0.012).min(6.0);
    let indicator_rect = Rect::from_min_size(
        egui::pos2(container_rect.left() + anim_x - stretch * 0.5, container_rect.top() + 2.5),
        Vec2::new((anim_w + stretch).max(16.0), h - 5.0),
    )
    .intersect(container_rect.shrink2(egui::vec2(2.0, 2.5)));
    let pill_fill = if p.is_glass() {
        with_alpha(p.primary, 225)
    } else {
        p.primary
    };
    ui.painter().rect(
        indicator_rect,
        CornerRadius::same(11),
        pill_fill,
        Stroke::new(
            1.0,
            with_alpha(Color32::WHITE, if p.is_glass() { 95 } else { 30 }),
        ),
        StrokeKind::Inside,
    );
    if p.is_glass() {
        paint_glass_sheen(ui.painter(), indicator_rect, 11);
    }

    let mut changed = false;
    for (idx, ((val, label), r)) in items.iter().zip(item_rects.iter()).enumerate() {
        let resp = ui.interact(
            *r,
            base_id.with(idx),
            if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        let is_active = idx == active_idx;
        let active_t = spring_scalar(
            ui.ctx(),
            base_id.with(("seg_item_a", idx)),
            if is_active { 1.0 } else { 0.0 },
            420.0,
            26.0,
        )
        .clamp(0.0, 1.0);
        let col = if !enabled {
            p.muted.linear_multiply(0.55)
        } else {
            let idle = if resp.hovered() { p.text } else { p.muted };
            lerp_color(idle, p.on_primary, active_t)
        };
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            tr(label),
            font.clone(),
            col,
        );
        if enabled
            && resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            && !is_active
        {
            *current = *val;
            changed = true;
        }
    }
    changed
}

pub(crate) fn draw_pill_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let p = palette();
    let font = egui::FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(tr(label).to_owned(), font.clone(), p.text);
    let switch_w = 42.0;
    let switch_h = 22.0;
    let total_w = switch_w + 10.0 + galley.size().x + 4.0;
    let total_h = 24.0;
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(total_w, total_h), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let (on_raw, on_vel) = spring_motion(
        ui.ctx(),
        response.id.with("sw_on"),
        if *value { 1.0 } else { 0.0 },
        SpringConfig::FLUID,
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
        let track_rect = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - switch_h * 0.5),
            Vec2::new(switch_w, switch_h),
        );
        let off_track = if p.is_glass() {
            with_alpha(p.header, 200)
        } else {
            p.header
        };
        let track_fill = lerp_color(off_track, p.primary, on_t);
        let track_stroke = lerp_color(
            if p.is_glass() { p.glass_rim } else { p.border },
            with_alpha(Color32::WHITE, 85),
            on_t.max(hover_t * 0.4),
        );
        ui.painter().rect(
            track_rect,
            CornerRadius::same(11),
            track_fill,
            Stroke::new(1.0, track_stroke),
            StrokeKind::Inside,
        );

        let knob_r = (6.5 + 1.8 * on_t + 0.8 * hover_t).max(5.5);
        let stretch = (on_vel.abs() * 0.9).min(4.5);
        let x_off = track_rect.left() + 11.0;
        let x_on = track_rect.right() - 11.0;
        let knob_cx = (x_off + (x_on - x_off) * on_raw)
            .clamp(track_rect.left() + 9.0, track_rect.right() - 9.0);
        let knob_rect = Rect::from_center_size(
            egui::pos2(knob_cx, track_rect.center().y),
            Vec2::new(knob_r * 2.0 + stretch, knob_r * 2.0 - stretch * 0.18),
        );
        let knob_col = lerp_color(p.muted, p.on_primary, on_t);
        ui.painter()
            .rect_filled(knob_rect, CornerRadius::same(10), knob_col);

        let text_col = lerp_color(p.text, Color32::WHITE, hover_t * 0.25);
        ui.painter().text(
            egui::pos2(track_rect.right() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(label),
            font,
            text_col,
        );
    }

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn draw_wavy_progress(ui: &mut Ui, width: f32, active: bool) {
    let p = palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(40.0), 10.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if !active {
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(2.0, with_alpha(p.border, 140)),
        );
        return;
    }

    let t = ui.input(|i| i.time) as f32;
    let steps = 36usize;
    let mut pts = Vec::with_capacity(steps + 1);
    let cy = rect.center().y;
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let x = rect.left() + rect.width() * u;
        let env = (u * std::f32::consts::PI).sin();
        let y = cy + (u * 18.0 - t * 7.0).sin() * 2.6 * env;
        pts.push(Pos2::new(x, y));
    }
    ui.painter()
        .add(Shape::line(pts, Stroke::new(2.2, p.accent)));
    ui.ctx().request_repaint();
}

pub(crate) fn draw_split_button(
    ui: &mut Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    menu_open: &mut bool,
    min_size: Vec2,
    menu_contents: impl FnOnce(&mut Ui),
) -> (Response, bool) {
    let p = palette();
    let font = egui::FontId::new(13.0, egui::FontFamily::Name("editor heading".into()));
    let galley = ui
        .painter()
        .layout_no_wrap(tr(label).to_owned(), font.clone(), p.text);
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let h = min_size.y.max(28.0);
    let main_w = (galley.size().x + icon_w + 20.0).max(min_size.x - 28.0);
    let chev_w = 26.0;
    let gap = 2.0;

    let mut menu_toggled = false;
    let mut main_resp_opt = None;
    let chev_rect_cell = std::cell::Cell::new(Rect::NOTHING);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let (main_rect, main_resp) = ui.allocate_exact_size(Vec2::new(main_w, h), egui::Sense::click());
        let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::new(chev_w, h), egui::Sense::click());
        chev_rect_cell.set(chev_rect);
        if chev_resp.clicked() {
            *menu_open = !*menu_open;
            menu_toggled = true;
        }

        let base_id = ui.scope_id().with(id_salt);
        let open_t = spring_scalar(
            ui.ctx(),
            base_id.with("split_open"),
            if *menu_open { 1.0 } else { 0.0 },
            SpringConfig::SPATIAL.stiffness,
            SpringConfig::SPATIAL.damping,
        )
        .clamp(0.0, 1.0);
        let main_hov = spring_scalar(
            ui.ctx(),
            base_id.with("split_mh"),
            if main_resp.hovered() { 1.0 } else { 0.0 },
            SpringConfig::EFFECTS.stiffness,
            SpringConfig::EFFECTS.damping,
        )
        .clamp(0.0, 1.0);
        let chev_hov = spring_scalar(
            ui.ctx(),
            base_id.with("split_ch"),
            if chev_resp.hovered() || *menu_open { 1.0 } else { 0.0 },
            SpringConfig::EFFECTS.stiffness,
            SpringConfig::EFFECTS.damping,
        )
        .clamp(0.0, 1.0);

        let outer_r = if p.is_pro_studio() { 5u8 } else { (h * 0.5).round() as u8 };
        let inner_r = if p.is_pro_studio() { 2u8 } else { crate::theme::morph_corner_radius(open_t, 5.0, outer_r as f32) };
        let main_cr = CornerRadius { nw: outer_r, sw: outer_r, ne: inner_r, se: inner_r };
        let chev_cr = CornerRadius { nw: inner_r, sw: inner_r, ne: outer_r, se: outer_r };

        let base_fill = if p.is_glass() { p.glass_pill } else { p.surface_high };
        let main_fill = lerp_color(base_fill, p.elevated, main_hov);
        let chev_fill = lerp_color(base_fill, p.selected, chev_hov.max(open_t * 0.8));
        let stroke = Stroke::new(1.0, if p.is_glass() { p.glass_rim } else { p.border });

        ui.painter().rect(main_rect, main_cr, main_fill, stroke, StrokeKind::Inside);
        ui.painter().rect(chev_rect, chev_cr, chev_fill, stroke, StrokeKind::Inside);

        let mut cx = main_rect.left() + 10.0;
        if let Some(ic) = icon {
            let ic_rect = Rect::from_center_size(egui::pos2(cx + 7.0, main_rect.center().y), Vec2::splat(14.0));
            ic.paint(ui, ic_rect, lerp_color(p.muted, p.accent, main_hov));
            cx += 18.0;
        }
        ui.painter().text(
            egui::pos2(cx, main_rect.center().y),
            egui::Align2::LEFT_CENTER,
            tr(label),
            font,
            p.text,
        );

        let c = chev_rect.center();
        let dir = 1.0 - 2.0 * open_t;
        let chev_col = lerp_color(p.muted, p.text, chev_hov);
        ui.painter().add(Shape::line(
            vec![
                egui::pos2(c.x - 4.0, c.y - 1.8 * dir),
                egui::pos2(c.x, c.y + 2.2 * dir),
                egui::pos2(c.x + 4.0, c.y - 1.8 * dir),
            ],
            Stroke::new(1.4, chev_col),
        ));

        main_resp_opt = Some(main_resp.on_hover_cursor(egui::CursorIcon::PointingHand));
        let _ = chev_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    });

    if *menu_open {
        let anchor = chev_rect_cell.get();
        let area_resp = egui::Area::new(ui.scope_id().with(id_salt).with("split_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(anchor.right(), anchor.bottom() + 4.0))
            .pivot(egui::Align2::RIGHT_TOP)
            .show(ui.ctx(), |ui| {
                crate::theme::modal_card_frame()
                    .inner_margin(8)
                    .show(ui, menu_contents);
            });
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || (!menu_toggled
                && ui.input(|i| i.pointer.any_pressed())
                && ui
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|pos| !area_resp.response.rect.contains(pos) && !anchor.contains(pos)))
        {
            *menu_open = false;
        }
    }

    (main_resp_opt.unwrap(), menu_toggled)
}

pub(crate) fn draw_interactive_logo(ui: &mut Ui, size: f32, id_salt: &str) -> Response {
    let p = palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let id = ui.scope_id().with(id_salt);
    let clicks_id = id.with("clicks");
    let spin_target_id = id.with("spin_target");

    if response.clicked() {
        let clicks = ui.ctx().data_mut(|d| {
            let c: &mut u32 = d.get_temp_mut_or(clicks_id, 0);
            *c = c.wrapping_add(1);
            *c
        });
        let next_target = clicks as f32 * std::f32::consts::TAU;
        ui.ctx()
            .data_mut(|d| d.insert_temp(spin_target_id, next_target));
        trigger_sparkle_burst(ui.ctx(), rect.center(), 10);
    }

    let spin_target = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(spin_target_id).unwrap_or(0.0));
    let spin = spring_scalar(ui.ctx(), id.with("spin"), spin_target, 210.0, 14.0);
    let hover_t = spring_scalar(
        ui.ctx(),
        id.with("logo_hover"),
        if response.hovered() { 1.0 } else { 0.0 },
        360.0,
        18.0,
    );
    let press_t = spring_scalar(
        ui.ctx(),
        id.with("logo_press"),
        if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        520.0,
        24.0,
    );

    if ui.is_rect_visible(rect) {
        let bounce = 1.0 + hover_t * 0.09 - press_t * 0.12;
        if hover_t > 0.05 {
            ui.painter().circle_filled(
                rect.center(),
                size * 0.68,
                with_alpha(p.accent, (hover_t * 36.0).round() as u8),
            );
        }
        paint_flopr_logo_styled(ui.painter(), rect, 1.0, spin, bounce, p.accent);
    }

    let clicks = ui.ctx().data(|d| d.get_temp::<u32>(clicks_id).unwrap_or(0));
    let tip = match clicks {
        0 => String::from("Flopr Engine (click me!)"),
        1 => String::from("Boing! Pure Rust + wgpu"),
        2 => String::from("Double spin! Zero-Slop inside"),
        n => format!("Combo x{n}!"),
    };
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_sparkles_does_not_deadlock_after_burst() {
        crate::theme::set_active_palette(crate::theme::ThemePalette::default_m3());
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            trigger_sparkle_burst(ui.ctx(), Pos2::new(40.0, 40.0), 10);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("test_sparkles_layer"),
            ));
            paint_sparkles(ui.ctx(), &painter);
        });
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
    }

    #[test]
    fn lang_text_transition_fades_out_swaps_and_excludes_picker() {
        crate::theme::set_active_palette(crate::theme::ThemePalette::default_m3());
        let ctx = egui::Context::default();
        let exclude = Rect::from_min_size(egui::pos2(300.0, 260.0), Vec2::new(160.0, 28.0));
        let build_shapes = || {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.painter().text(
                    egui::pos2(40.0, 40.0),
                    egui::Align2::LEFT_TOP,
                    "Editor Settings",
                    egui::FontId::proportional(16.0),
                    Color32::WHITE,
                );
                ui.painter().text(
                    exclude.center(),
                    egui::Align2::CENTER_CENTER,
                    "English",
                    egui::FontId::proportional(12.5),
                    Color32::WHITE,
                );
            });
            out.textures_delta.clear();
            out.shapes
        };

        let mut at_start = build_shapes();
        apply_lang_text_transition(&mut at_start, Vec2::new(1380.0, 800.0), 0.0, false, Some(exclude));
        for clipped in &at_start {
            if let Shape::Text(ts) = &clipped.shape {
                assert!((ts.opacity_factor - 1.0).abs() < 1e-4);
            }
        }

        let mut at_swap = build_shapes();
        apply_lang_text_transition(
            &mut at_swap,
            Vec2::new(1380.0, 800.0),
            LANG_SWAP_AT,
            false,
            Some(exclude),
        );
        let mut alphas = Vec::new();
        for clipped in &at_swap {
            if let Shape::Text(ts) = &clipped.shape {
                alphas.push(ts.opacity_factor);
            }
        }
        assert_eq!(alphas.len(), 2);
        assert!(alphas[0] <= 0.001, "expected header faded out, got {}", alphas[0]);
        assert!((alphas[1] - 1.0).abs() < 1e-4, "expected excluded picker opaque");

        let mut at_end = build_shapes();
        apply_lang_text_transition(
            &mut at_end,
            Vec2::new(1380.0, 800.0),
            LANG_TOTAL_DUR,
            true,
            Some(exclude),
        );
        for clipped in &at_end {
            if let Shape::Text(ts) = &clipped.shape {
                assert!((ts.opacity_factor - 1.0).abs() < 1e-4);
            }
        }
    }
}
