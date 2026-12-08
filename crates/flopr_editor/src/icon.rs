use crate::theme::{self, lerp_color, spring_scalar, with_alpha};
use egui::{Atom, Color32, CornerRadius, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2};

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Save,
    Undo,
    Redo,
    Play,
    Pause,
    Stop,
    Step,
    Cursor,
    Move,
    Rotate,
    Scale,
    Hand,
    Tile,
    Camera,
    Sprite,
    Screen,
    Cube,
    Particles,
    Folder,
    Entity,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Plus,
    Minus,
    Frame,
    Scene,
    Game,
    Script,
    Console,
    Hierarchy,
    Inspector,
    Search,
    Trash,
    More,
    Agent,
    Close,
}

impl Icon {
    pub(crate) fn atom(self) -> Atom<'static> {
        Atom::paint(Vec2::splat(16.0), move |ui, args| {
            self.paint(ui, args.rect, args.fallback_text_color);
        })
    }

    pub(crate) fn tinted(self, color: Color32) -> Atom<'static> {
        Atom::paint(Vec2::splat(16.0), move |ui, args| {
            self.paint(ui, args.rect, color);
        })
    }

    pub(crate) fn show(self, ui: &mut Ui, color: Color32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
        self.paint(ui, rect, color);
    }

    pub(crate) fn paint(self, ui: &Ui, rect: Rect, color: Color32) {
        let scale = rect.width().min(rect.height()) / 16.0;
        let base = rect.center() - Vec2::splat(8.0 * scale);
        let point = |(x, y)| base + Vec2::new(x, y) * scale;
        let painter = ui.painter();
        let stroke = Stroke::new(1.35 * scale, color);
        let path = |points: &[(f32, f32)]| {
            painter.add(Shape::line(
                points.iter().copied().map(point).collect(),
                stroke,
            ));
        };
        let polygon = |points: &[(f32, f32)]| {
            painter.add(Shape::convex_polygon(
                points.iter().copied().map(point).collect(),
                color,
                Stroke::NONE,
            ));
        };
        let outline = |min, max, radius| {
            painter.rect_stroke(
                Rect::from_min_max(point(min), point(max)),
                radius * scale,
                stroke,
                StrokeKind::Middle,
            )
        };
        let block =
            |min, max| painter.rect_filled(Rect::from_min_max(point(min), point(max)), 0.5, color);
        let circle = |at, radius| painter.circle_stroke(point(at), radius * scale, stroke);
        let dot = |at, radius| painter.circle_filled(point(at), radius * scale, color);

        match self {
            Self::Save => {
                path(&[
                    (3., 2.5),
                    (10.5, 2.5),
                    (13.5, 5.5),
                    (13.5, 13.5),
                    (2.5, 13.5),
                    (2.5, 2.5),
                    (3., 2.5),
                ]);
                path(&[(5.5, 2.5), (5.5, 6.), (10., 6.), (10., 2.5)]);
                path(&[(5., 13.5), (5., 9.), (11., 9.), (11., 13.5)]);
            }
            Self::Undo | Self::Redo => {
                let mirror = |x| {
                    if matches!(self, Self::Redo) {
                        16.0 - x
                    } else {
                        x
                    }
                };
                path(&[(mirror(6.), 3.5), (mirror(2.5), 7.), (mirror(6.), 10.5)]);
                path(&[
                    (mirror(2.5), 7.),
                    (mirror(10.), 7.),
                    (mirror(12.), 7.5),
                    (mirror(13.5), 9.),
                    (mirror(13.5), 12.),
                ]);
            }
            Self::Play | Self::Step => {
                let offset = if matches!(self, Self::Step) {
                    -2.0
                } else {
                    0.0
                };
                polygon(&[(5. + offset, 2.5), (13. + offset, 8.), (5. + offset, 13.5)]);
                if matches!(self, Self::Step) {
                    path(&[(13., 3.), (13., 13.)]);
                }
            }
            Self::Pause => {
                block((4., 3.), (6.5, 13.));
                block((9.5, 3.), (12., 13.));
            }
            Self::Stop => {
                block((3.5, 3.5), (12.5, 12.5));
            }
            Self::Cursor => path(&[(3.5, 2.), (12.5, 8.5), (8.8, 9.), (7.8, 13.5), (3.5, 2.)]),
            Self::Move => {
                path(&[(8., 2.), (8., 14.)]);
                path(&[(2., 8.), (14., 8.)]);
                for corners in [
                    [(6., 4.), (8., 2.), (10., 4.)],
                    [(6., 12.), (8., 14.), (10., 12.)],
                    [(4., 6.), (2., 8.), (4., 10.)],
                    [(12., 6.), (14., 8.), (12., 10.)],
                ] {
                    path(&corners);
                }
            }
            Self::Rotate => {
                path(&[
                    (12.5, 5.5),
                    (10.8, 3.5),
                    (8., 2.7),
                    (5., 3.5),
                    (3.2, 5.8),
                    (3., 8.8),
                    (4.3, 11.4),
                    (7., 13.),
                    (10., 12.8),
                    (12.5, 11.),
                ]);
                path(&[(12.5, 2.7), (12.5, 5.5), (9.5, 5.5)]);
            }
            Self::Scale => {
                outline((2.5, 8.5), (7.5, 13.5), 0.5);
                path(&[(7.5, 8.5), (13.5, 2.5), (9.5, 2.5)]);
                path(&[(13.5, 2.5), (13.5, 6.5)]);
            }
            Self::Hand => path(&[
                (3., 9.),
                (5.4, 11.5),
                (5.4, 13.8),
                (11.5, 13.8),
                (13.2, 10.6),
                (13.2, 6.),
                (11.4, 6.),
                (11.4, 8.1),
                (11.4, 4.3),
                (9.6, 4.3),
                (9.6, 7.7),
                (9.6, 2.5),
                (7.8, 2.5),
                (7.8, 7.7),
                (7.8, 4.2),
                (6., 4.2),
                (6., 9.4),
                (4.4, 7.4),
                (3., 9.),
            ]),
            Self::Tile => {
                outline((2.5, 2.5), (13.5, 13.5), 1.0);
                path(&[(8., 2.5), (8., 13.5)]);
                path(&[(2.5, 8.), (13.5, 8.)]);
            }
            Self::Camera => {
                outline((2., 4.5), (10.5, 11.5), 1.5);
                path(&[(10.5, 7.), (14., 5.), (14., 11.), (10.5, 9.)]);
            }
            Self::Sprite => {
                outline((2., 3.), (14., 13.), 1.5);
                dot((10.6, 5.7), 1.);
                path(&[(2.5, 11.), (6., 7.6), (9., 10.4), (11., 9.), (13.8, 11.5)]);
            }
            Self::Screen => {
                outline((2., 3.), (14., 10.5), 1.5);
                path(&[(8., 10.5), (8., 13.5)]);
                path(&[(5., 13.5), (11., 13.5)]);
            }
            Self::Cube => {
                path(&[
                    (8., 2.),
                    (13.5, 5.),
                    (13.5, 11.),
                    (8., 14.),
                    (2.5, 11.),
                    (2.5, 5.),
                    (8., 2.),
                ]);
                path(&[(2.5, 5.), (8., 8.), (13.5, 5.)]);
                path(&[(8., 8.), (8., 14.)]);
            }
            Self::Particles => {
                path(&[(7., 2.), (7., 10.)]);
                path(&[(3., 6.), (11., 6.)]);
                path(&[(11.5, 9.), (11.5, 14.)]);
                path(&[(9., 11.5), (14., 11.5)]);
                dot((3.5, 12.), 0.9);
            }
            Self::Folder => path(&[
                (2., 12.5),
                (2., 4.),
                (6.5, 4.),
                (8., 5.5),
                (14., 5.5),
                (14., 12.5),
                (2., 12.5),
            ]),
            Self::Entity => path(&[(8., 2.5), (13.5, 8.), (8., 13.5), (2.5, 8.), (8., 2.5)]),
            Self::ChevronRight => path(&[(6., 4.), (10., 8.), (6., 12.)]),
            Self::ChevronDown => path(&[(4., 6.), (8., 10.), (12., 6.)]),
            Self::ChevronUp => path(&[(4., 10.), (8., 6.), (12., 10.)]),
            Self::Plus | Self::Minus => {
                path(&[(3.5, 8.), (12.5, 8.)]);
                if matches!(self, Self::Plus) {
                    path(&[(8., 3.5), (8., 12.5)]);
                }
            }
            Self::Frame => {
                for (x, y, dx, dy) in [
                    (2.5, 2.5, 1., 1.),
                    (13.5, 2.5, -1., 1.),
                    (2.5, 13.5, 1., -1.),
                    (13.5, 13.5, -1., -1.),
                ] {
                    path(&[(x, y + dy * 3.5), (x, y), (x + dx * 3.5, y)]);
                }
                dot((8., 8.), 1.);
            }
            Self::Scene => {
                let pts = [(8., 2.3), (13.7, 5.5), (8., 8.7), (2.3, 5.5), (8., 2.3)];
                path(&pts);
                path(&[(2.3, 8.2), (8., 11.4), (13.7, 8.2)]);
                path(&[(2.3, 10.9), (8., 14.1), (13.7, 10.9)]);
            }
            Self::Game => {
                path(&[
                    (5.3, 4.5),
                    (10.7, 4.5),
                    (12.8, 5.7),
                    (14., 10.5),
                    (13.3, 12.),
                    (12., 12.),
                    (10.2, 10.3),
                    (5.8, 10.3),
                    (4., 12.),
                    (2.7, 12.),
                    (2., 10.5),
                    (3.2, 5.7),
                    (5.3, 4.5),
                ]);
                path(&[(4.2, 7.5), (7.3, 7.5)]);
                path(&[(5.75, 6.), (5.75, 9.)]);
                dot((10.2, 7.2), 0.8);
                dot((11.8, 8.4), 0.8);
            }
            Self::Script => {
                path(&[(5.5, 4.), (2.2, 8.), (5.5, 12.)]);
                path(&[(10.5, 4.), (13.8, 8.), (10.5, 12.)]);
                path(&[(8.8, 3.), (7.2, 13.)]);
            }
            Self::Console => {
                outline((1.8, 3.), (14.2, 13.), 1.5);
                path(&[(4.3, 5.7), (6.5, 8.), (4.3, 10.3)]);
                path(&[(8.7, 10.), (11.8, 10.)]);
            }
            Self::Hierarchy => {
                path(&[(3., 3.), (3., 12.), (6., 12.)]);
                path(&[(3., 7.5), (6., 7.5)]);
                for y in [3., 7.5, 12.] {
                    path(&[(7.5, y), (13.5, y)]);
                }
            }
            Self::Inspector => {
                for (y, x) in [(3.5, 6.), (8., 10.), (12.5, 5.)] {
                    path(&[(2., y), (x - 1.5, y)]);
                    circle((x, y), 1.5);
                    path(&[(x + 1.5, y), (14., y)]);
                }
            }
            Self::Search => {
                circle((6.5, 6.5), 3.8);
                path(&[(9.3, 9.3), (13.1, 13.1)]);
            }
            Self::More => {
                for x in [4.0, 8.0, 12.0] {
                    dot((x, 8.0), 1.15);
                }
            }
            Self::Trash => {
                path(&[(3., 4.5), (13., 4.5)]);
                path(&[(6., 4.5), (6., 2.7), (10., 2.7), (10., 4.5)]);
                path(&[(4., 4.5), (4.8, 13.2), (11.2, 13.2), (12., 4.5)]);
            }
            Self::Agent => {
                path(&[(8., 1.8), (8., 4.2)]);
                dot((8., 1.8), 0.9);
                outline((2.5, 4.2), (13.5, 13.2), 2.2);
                dot((5.8, 8.2), 1.0);
                dot((10.2, 8.2), 1.0);
                path(&[(5.5, 11.1), (10.5, 11.1)]);
            }
            Self::Close => {
                path(&[(4., 4.), (12., 12.)]);
                path(&[(12., 4.), (4., 12.)]);
            }
        }
    }
}

pub(crate) fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    let p = theme::palette();
    let size = Vec2::new(28.0, 27.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hover_t = spring_scalar(
        ui.ctx(),
        response.id.with("ib_hover"),
        if enabled && (response.hovered() || response.has_focus()) {
            1.0
        } else {
            0.0
        },
        420.0,
        26.0,
    )
    .clamp(0.0, 1.0);
    let sel_t = spring_scalar(
        ui.ctx(),
        response.id.with("ib_sel"),
        if selected { 1.0 } else { 0.0 },
        380.0,
        24.0,
    )
    .clamp(0.0, 1.0);
    let press_t = spring_scalar(
        ui.ctx(),
        response.id.with("ib_press"),
        if enabled && response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        560.0,
        28.0,
    )
    .clamp(0.0, 1.0);

    let paint_rect = rect.shrink(press_t * 1.1);
    if ui.is_rect_visible(paint_rect) {
        let base_hover = if p.is_glass() { p.elevated } else { p.header };
        let bg = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(base_hover, p.selected, sel_t),
            hover_t.max(sel_t),
        );
        let rim = if p.is_glass() {
            p.glass_rim
        } else {
            with_alpha(p.border, 130)
        };
        let stroke_col = lerp_color(
            Color32::TRANSPARENT,
            lerp_color(rim, p.accent, sel_t * 0.85),
            (hover_t * 0.7).max(sel_t),
        );
        let r = if p.is_glass() {
            10
        } else {
            (9.0 - press_t * 2.0) as u8
        };
        if bg.a() > 2 {
            ui.painter().rect(
                paint_rect,
                CornerRadius::same(r),
                bg,
                Stroke::new(1.0, stroke_col),
                StrokeKind::Inside,
            );
        }
        let fg = if !enabled {
            p.muted.linear_multiply(0.45)
        } else {
            lerp_color(p.muted, p.text, hover_t.max(sel_t * 0.6))
        };
        let fg = if enabled && selected {
            lerp_color(fg, p.accent, sel_t)
        } else {
            fg
        };
        let icon_rect = Rect::from_center_size(paint_rect.center(), Vec2::splat(16.0));
        icon.paint(ui, icon_rect, fg);
    }
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    describe_icon_button(response, label, selected)
}

pub(crate) fn describe_icon_button(response: Response, label: &str, selected: bool) -> Response {
    let label = crate::locale::tr(label);
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label);
        info.selected = Some(selected);
        info
    });
    response.on_hover_text(label).on_disabled_hover_text(label)
}

pub fn paint_flopr_logo(painter: &egui::Painter, rect: Rect, progress: f32) {
    paint_flopr_logo_styled(
        painter,
        rect,
        progress,
        0.0,
        1.0,
        theme::palette().accent,
    );
}

pub fn paint_flopr_logo_styled(
    painter: &egui::Painter,
    rect: Rect,
    progress: f32,
    spin_rad: f32,
    bounce: f32,
    accent: Color32,
) {
    paint_flopr_logo_styled_alpha(painter, rect, progress, spin_rad, bounce, accent, 1.0);
}

pub fn paint_flopr_logo_styled_alpha(
    painter: &egui::Painter,
    rect: Rect,
    progress: f32,
    spin_rad: f32,
    bounce: f32,
    accent: Color32,
    alpha: f32,
) {
    let overall_alpha = alpha.clamp(0.0, 1.0);
    if overall_alpha <= 0.01 {
        return;
    }
    let p = progress.clamp(0.0, 1.0);
    let ease = |start: f32, end: f32| -> f32 {
        let t = ((p - start) / (end - start).max(0.001)).clamp(0.0, 1.0);
        1.0 - (1.0 - t).powi(3)
    };
    let tint = |c: Color32, a: f32| -> Color32 {
        let byte_a = (c.a() as f32 * (a * overall_alpha).clamp(0.0, 1.0)).round() as u8;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), byte_a)
    };

    let t_shell = ease(0.0, 0.35);
    let t_cavity = ease(0.18, 0.58);
    let t_cube = ease(0.28, 0.72);
    let t_front = ease(0.45, 0.95);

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
            egui::pos2(center.x + dx * cos_a - dy * sin_a, center.y + dx * sin_a + dy * cos_a)
        }
    };
    let poly = |pts: Vec<egui::Pos2>, fill: Color32, stroke: Stroke| {
        painter.add(Shape::convex_polygon(pts, fill, stroke));
    };

    let shell_fill = lerp_color(Color32::from_rgb(16, 20, 26), accent, 0.08);
    let wall_col = lerp_color(Color32::from_rgb(20, 32, 42), accent, 0.54);
    let shelf_col = lerp_color(Color32::from_rgb(64, 156, 224), accent, 0.52);
    let roof_col = lerp_color(accent, Color32::WHITE, 0.24);
    let front_fill_col = lerp_color(Color32::WHITE, accent, 0.10);
    let arm_fill_col = lerp_color(Color32::WHITE, accent, 0.26);

    if t_shell > 0.01 {
        let hex = vec![
            iso(1.0, 1.0, 1.0),
            iso(1.0, 0.0, 1.0),
            iso(1.0, 0.0, 0.0),
            iso(0.0, 0.0, 0.0),
            iso(0.0, 1.0, 0.0),
            iso(0.0, 1.0, 1.0),
        ];
        poly(
            hex,
            tint(shell_fill, t_shell),
            Stroke::new(
                (scale * 0.055).max(1.0),
                tint(accent, 0.82 * t_shell),
            ),
        );
    }

    if t_cavity > 0.01 {
        let glow_center = iso(0.65, 0.25, 0.36);
        painter.circle_filled(
            glow_center,
            scale * 0.34 * t_cavity,
            tint(with_alpha(accent, 78), t_cavity),
        );
        let shelf = vec![
            iso(0.84, 0.92, 0.56),
            iso(0.84, 0.04, 0.56),
            iso(0.34, 0.04, 0.56),
            iso(0.34, 0.92, 0.56),
        ];
        poly(shelf, tint(shelf_col, t_cavity), Stroke::NONE);
    }

    if t_cube > 0.01 {
        let left_wall = vec![
            iso(0.04, 0.92, 0.96),
            iso(0.04, 0.04, 0.96),
            iso(0.04, 0.04, 0.04),
            iso(0.04, 0.92, 0.04),
        ];
        poly(left_wall, tint(wall_col, t_cube), Stroke::NONE);

        let top_roof = vec![
            iso(0.96, 0.92, 0.96),
            iso(0.96, 0.04, 0.96),
            iso(0.04, 0.04, 0.96),
            iso(0.04, 0.92, 0.96),
        ];
        poly(top_roof, tint(roof_col, t_cube), Stroke::NONE);
    }

    if t_front > 0.01 {
        let lift = (1.0 - t_front) * 0.08;
        let v = 0.04;
        let stem = vec![
            iso(0.04, v, 0.04 + lift),
            iso(0.04, v, 0.96 + lift),
            iso(0.34, v, 0.96 + lift),
            iso(0.34, v, 0.04 + lift),
        ];
        let top_arm = vec![
            iso(0.34, v, 0.72 + lift),
            iso(0.34, v, 0.96 + lift),
            iso(0.96, v, 0.96 + lift),
            iso(0.96, v, 0.72 + lift),
        ];
        let mid_arm = vec![
            iso(0.34, v, 0.34 + lift),
            iso(0.34, v, 0.56 + lift),
            iso(0.84, v, 0.56 + lift),
            iso(0.84, v, 0.34 + lift),
        ];
        poly(top_arm, tint(arm_fill_col, t_front), Stroke::NONE);
        poly(mid_arm, tint(arm_fill_col, t_front), Stroke::NONE);
        poly(stem, tint(front_fill_col, t_front), Stroke::NONE);
    }
}

pub fn build_window_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(flopr_core::FLOPR_LOGO_256_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    winit::window::Icon::from_rgba(rgba.into_raw(), w, h).ok()
}
