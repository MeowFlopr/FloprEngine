use egui::{Atom, Button, Color32, Rect, Response, Shape, Stroke, StrokeKind, Ui, Vec2};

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
    let response = ui.add_enabled(
        enabled,
        Button::selectable(selected, icon.atom()).min_size(Vec2::new(28.0, 27.0)),
    );
    describe_icon_button(response, label, selected)
}

pub(crate) fn describe_icon_button(response: Response, label: &str, selected: bool) -> Response {
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label);
        info.selected = Some(selected);
        info
    });
    response.on_hover_text(label).on_disabled_hover_text(label)
}

pub fn build_window_icon() -> Option<winit::window::Icon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let dx = (x as f32 - 15.5).abs();
            let dy = (y as f32 - 15.5).abs();
            let inside_bg = dx <= 14.5
                && dy <= 14.5
                && (dx <= 11.5 || dy <= 11.5 || (dx - 11.5).hypot(dy - 11.5) <= 3.0);
            if !inside_bg {
                continue;
            }
            let xf = x as f32;
            let yf = y as f32;
            let bar1 = (8.0..=14.0).contains(&yf)
                && xf >= (10.0 - (yf - 8.0) * 0.5)
                && xf <= (25.0 - (yf - 8.0) * 0.5);
            let bar2 = (18.0..=24.0).contains(&yf)
                && xf >= (6.0 - (yf - 18.0) * 0.5)
                && xf <= (19.0 - (yf - 18.0) * 0.5);
            if bar1 || bar2 {
                rgba[idx] = 157;
                rgba[idx + 1] = 130;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = 255;
            } else if dx > 13.5 || dy > 13.5 {
                rgba[idx] = 47;
                rgba[idx + 1] = 53;
                rgba[idx + 2] = 69;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 20;
                rgba[idx + 1] = 24;
                rgba[idx + 2] = 36;
                rgba[idx + 3] = 255;
            }
        }
    }
    winit::window::Icon::from_rgba(rgba, size, size).ok()
}
