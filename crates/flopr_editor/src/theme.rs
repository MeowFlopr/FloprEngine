use crate::config::{AccentPreset, EditorSettings, UiThemeStyle};
use crate::icon::Icon;
use egui::{Color32, CornerRadius, Rect, Response, RichText, Shadow, Stroke, Ui, Vec2};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub(crate) const SHELL: Color32 = Color32::from_rgb(16, 17, 20);
pub(crate) const HEADER: Color32 = Color32::from_rgb(31, 34, 40);
pub(crate) const BORDER: Color32 = Color32::from_rgb(48, 52, 62);
pub(crate) const TEXT: Color32 = Color32::from_rgb(236, 238, 242);
pub(crate) const MUTED: Color32 = Color32::from_rgb(144, 151, 166);
pub(crate) const ACCENT: Color32 = Color32::from_rgb(78, 205, 196);
pub(crate) const PRIMARY: Color32 = Color32::from_rgb(28, 138, 130);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(28, 52, 54);
pub(crate) const SUCCESS: Color32 = Color32::from_rgb(98, 204, 146);
pub(crate) const DANGER: Color32 = Color32::from_rgb(232, 98, 114);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub style: UiThemeStyle,
    pub playful_motion: bool,
    pub shell: Color32,
    pub panel: Color32,
    pub content_surface: Color32,
    pub header: Color32,
    pub elevated: Color32,
    pub surface_lowest: Color32,
    pub surface_low: Color32,
    pub surface: Color32,
    pub surface_high: Color32,
    pub surface_highest: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary_container: Color32,
    pub tertiary_container: Color32,
    pub border: Color32,
    pub glass_rim: Color32,
    pub glass_pill: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub primary: Color32,
    pub on_primary: Color32,
    pub selected: Color32,
    pub success: Color32,
    pub danger: Color32,
}

impl ThemePalette {
    pub const fn default_m3() -> Self {
        Self {
            style: UiThemeStyle::Material3Expressive,
            playful_motion: true,
            shell: Color32::from_rgb(16, 17, 21),
            panel: Color32::from_rgb(24, 27, 32),
            content_surface: Color32::from_rgb(24, 27, 32),
            header: Color32::from_rgb(33, 37, 44),
            elevated: Color32::from_rgb(43, 48, 57),
            surface_lowest: Color32::from_rgb(12, 13, 17),
            surface_low: Color32::from_rgb(20, 22, 27),
            surface: Color32::from_rgb(24, 27, 32),
            surface_high: Color32::from_rgb(33, 37, 44),
            surface_highest: Color32::from_rgb(43, 48, 57),
            primary_container: Color32::from_rgb(24, 62, 61),
            on_primary_container: Color32::from_rgb(176, 240, 234),
            secondary_container: Color32::from_rgb(38, 48, 54),
            tertiary_container: Color32::from_rgb(46, 42, 64),
            border: Color32::from_rgb(48, 54, 62),
            glass_rim: Color32::from_rgba_premultiplied(36, 40, 46, 80),
            glass_pill: Color32::from_rgb(36, 41, 48),
            text: Color32::from_rgb(236, 238, 243),
            muted: Color32::from_rgb(148, 156, 170),
            accent: Color32::from_rgb(78, 205, 196),
            primary: Color32::from_rgb(78, 205, 196),
            on_primary: Color32::from_rgb(10, 32, 31),
            selected: Color32::from_rgb(24, 62, 61),
            success: Color32::from_rgb(98, 204, 146),
            danger: Color32::from_rgb(232, 98, 114),
        }
    }

    pub fn from_settings(settings: &EditorSettings) -> Self {
        Self::from_parts(
            settings.ui_theme,
            settings.resolved_accent(),
            settings.playful_motion,
        )
    }

    pub fn from_parts(style: UiThemeStyle, accent_rgb: [u8; 3], playful_motion: bool) -> Self {
        let raw_accent = Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
        let accent = ensure_bright_accent(raw_accent);
        let dark_ink = lerp_color(Color32::from_rgb(10, 12, 16), accent, 0.06);
        let on_primary =
            if contrast_ratio(dark_ink, accent) >= contrast_ratio(Color32::WHITE, accent) {
                dark_ink
            } else {
                Color32::WHITE
            };

        match style {
            UiThemeStyle::Material3Expressive => {
                let surface_lowest = lerp_color(Color32::from_rgb(11, 13, 17), accent, 0.025);
                let surface_low = lerp_color(Color32::from_rgb(19, 21, 26), accent, 0.038);
                let surface = lerp_color(Color32::from_rgb(24, 27, 33), accent, 0.048);
                let surface_high = lerp_color(Color32::from_rgb(33, 37, 45), accent, 0.065);
                let surface_highest = lerp_color(Color32::from_rgb(43, 48, 58), accent, 0.088);
                let primary_container = lerp_color(surface_low, accent, 0.24);
                let on_primary_container = lerp_color(accent, Color32::WHITE, 0.58);
                let secondary_container = lerp_color(surface_high, Color32::from_rgb(120, 150, 180), 0.14);
                let tertiary_container = lerp_color(surface_high, Color32::from_rgb(168, 130, 232), 0.18);
                let border = lerp_color(Color32::from_rgb(48, 52, 62), accent, 0.08);
                let muted = lerp_color(Color32::from_rgb(148, 154, 168), accent, 0.06);
                let glass_rim = with_alpha(border, 95);
                Self {
                    style,
                    playful_motion,
                    shell: surface_lowest,
                    panel: surface,
                    content_surface: surface,
                    header: surface_high,
                    elevated: surface_highest,
                    surface_lowest,
                    surface_low,
                    surface,
                    surface_high,
                    surface_highest,
                    primary_container,
                    on_primary_container,
                    secondary_container,
                    tertiary_container,
                    border,
                    glass_rim,
                    glass_pill: surface_high,
                    text: Color32::from_rgb(237, 239, 244),
                    muted,
                    accent,
                    primary: accent,
                    on_primary,
                    selected: primary_container,
                    success: Color32::from_rgb(98, 204, 146),
                    danger: Color32::from_rgb(235, 102, 118),
                }
            }
            UiThemeStyle::LiquidGlass => {
                // HIG: content layers stay opaque high-contrast surfaces; only floating navigation uses glass.
                let shell = lerp_color(Color32::from_rgb(10, 13, 19), accent, 0.03);
                let content_surface = lerp_color(Color32::from_rgb(20, 24, 32), accent, 0.025);
                let header = lerp_color(Color32::from_rgb(29, 34, 44), accent, 0.04);
                let elevated = lerp_color(Color32::from_rgb(40, 47, 60), accent, 0.055);
                let border = lerp_color(Color32::from_rgb(56, 65, 82), accent, 0.08);
                let glass_rim = with_alpha(
                    lerp_color(Color32::from_rgb(240, 248, 255), accent, 0.22),
                    88,
                );
                let glass_pill =
                    with_alpha(lerp_color(Color32::from_rgb(26, 34, 48), accent, 0.10), 184);
                let selected = lerp_color(content_surface, accent, 0.24);
                let primary = lerp_color(accent, Color32::WHITE, 0.08);
                Self {
                    style,
                    playful_motion,
                    shell,
                    panel: content_surface,
                    content_surface,
                    header,
                    elevated,
                    surface_lowest: shell,
                    surface_low: lerp_color(shell, content_surface, 0.5),
                    surface: content_surface,
                    surface_high: header,
                    surface_highest: elevated,
                    primary_container: selected,
                    on_primary_container: lerp_color(accent, Color32::WHITE, 0.60),
                    secondary_container: header,
                    tertiary_container: elevated,
                    border,
                    glass_rim,
                    glass_pill,
                    text: Color32::from_rgb(244, 247, 252),
                    muted: Color32::from_rgb(164, 175, 194),
                    accent,
                    primary,
                    on_primary,
                    selected,
                    success: Color32::from_rgb(104, 216, 158),
                    danger: Color32::from_rgb(242, 108, 126),
                }
            }
            UiThemeStyle::ProStudio => {
                // Neutral precision dark elevation ladder (#090A0C -> #101215 -> #16181D -> #1D2027).
                let l0 = Color32::from_rgb(9, 10, 12);
                let l1 = Color32::from_rgb(16, 18, 21);
                let l2 = Color32::from_rgb(22, 24, 29);
                let l3 = Color32::from_rgb(29, 32, 39);
                let border = Color32::from_rgb(42, 46, 56);
                let muted = Color32::from_rgb(142, 149, 162);
                let restrained_accent = lerp_color(accent, Color32::from_rgb(104, 156, 224), 0.35);
                let pro_on_primary = if contrast_ratio(dark_ink, restrained_accent)
                    >= contrast_ratio(Color32::WHITE, restrained_accent)
                {
                    dark_ink
                } else {
                    Color32::WHITE
                };
                let selected = lerp_color(l2, restrained_accent, 0.20);
                Self {
                    style,
                    playful_motion,
                    shell: l0,
                    panel: l1,
                    content_surface: l1,
                    header: l2,
                    elevated: l3,
                    surface_lowest: l0,
                    surface_low: l1,
                    surface: l1,
                    surface_high: l2,
                    surface_highest: l3,
                    primary_container: selected,
                    on_primary_container: lerp_color(restrained_accent, Color32::WHITE, 0.55),
                    secondary_container: l2,
                    tertiary_container: l3,
                    border,
                    glass_rim: border,
                    glass_pill: l2,
                    text: Color32::from_rgb(232, 235, 240),
                    muted,
                    accent: restrained_accent,
                    primary: restrained_accent,
                    on_primary: pro_on_primary,
                    selected,
                    success: Color32::from_rgb(86, 194, 138),
                    danger: Color32::from_rgb(226, 98, 108),
                }
            }
        }
    }

    pub fn is_glass(self) -> bool {
        self.style == UiThemeStyle::LiquidGlass
    }

    pub fn is_pro_studio(self) -> bool {
        self.style == UiThemeStyle::ProStudio
    }
}

thread_local! {
    static ACTIVE_PALETTE: Cell<ThemePalette> = const { Cell::new(ThemePalette::default_m3()) };
}

pub(crate) fn palette() -> ThemePalette {
    ACTIVE_PALETTE.with(Cell::get)
}

pub(crate) fn set_active_palette(p: ThemePalette) {
    ACTIVE_PALETTE.with(|cell| cell.set(p));
}

pub(crate) fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn relative_luminance(c: Color32) -> f32 {
    let chan = |v: u8| -> f32 {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * chan(c.r()) + 0.7152 * chan(c.g()) + 0.0722 * chan(c.b())
}

fn ensure_bright_accent(c: Color32) -> Color32 {
    let lum = relative_luminance(c);
    if lum < 0.18 {
        lerp_color(c, Color32::WHITE, (0.28 - lum).clamp(0.15, 0.55))
    } else {
        c
    }
}

pub(crate) fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub(crate) fn heading(text: &str, size: f32) -> RichText {
    RichText::new(text).font(egui::FontId::new(
        size,
        egui::FontFamily::Name("editor heading".into()),
    ))
}

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let [r, g, b, alpha] = std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0.0, 1.0)).round() as u8
    });
    Color32::from_rgba_premultiplied(r, g, b, alpha)
}

pub(crate) fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
struct FrameClock {
    last_instant: Instant,
    frame_nr: u64,
    dt: f32,
}

/// Monotonic wall-clock frame delta deduplicated once per `cumulative_frame_nr()`.
/// WHY: `egui`'s `stable_dt` can report `0.0` on idle-resume frames, causing choppy first-frame starts.
pub(crate) fn frame_dt(ctx: &egui::Context) -> f32 {
    let clock_id = egui::Id::unique("flopr_frame_clock");
    let frame_nr = ctx.cumulative_frame_nr();
    let now = Instant::now();
    ctx.data_mut(|data| {
        if let Some(mut clock) = data.get_temp::<FrameClock>(clock_id) {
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
            data.insert_temp(clock_id, clock);
            dt
        } else {
            let dt = 1.0 / 60.0;
            data.insert_temp(
                clock_id,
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
pub(crate) struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringConfig {
    pub const FLUID: Self = Self {
        stiffness: 350.0,
        damping: 22.0,
    };

    pub const SPATIAL: Self = Self {
        stiffness: 420.0,
        damping: 26.0,
    };

    pub const EFFECTS: Self = Self {
        stiffness: 380.0,
        damping: 39.0,
    };
}

pub(crate) fn morph_corner_radius(t: f32, pill_r: f32, square_r: f32) -> u8 {
    let clamped = t.clamp(0.0, 1.0);
    (pill_r + (square_r - pill_r) * clamped)
        .round()
        .clamp(2.0, 28.0) as u8
}

#[allow(dead_code)]
pub(crate) fn concentric_radius(outer_r: f32, padding: f32) -> f32 {
    (outer_r - padding).max(4.0)
}

pub(crate) fn containment_group(
    ui: &mut Ui,
    _id_salt: &str,
    rows: &mut [Box<dyn FnOnce(&mut Ui) + '_>],
) {
    let p = palette();
    let count = rows.len();
    if count == 0 {
        return;
    }
    let outer = if p.is_pro_studio() { 8u8 } else { 14u8 };
    let inner = if p.is_pro_studio() { 2u8 } else { 4u8 };
    let row_fill = if p.is_pro_studio() {
        p.surface_high
    } else {
        p.surface_low
    };
    let stroke_col = if p.is_pro_studio() {
        p.border
    } else {
        with_alpha(p.border, 70)
    };
    let old_spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (idx, draw_row) in rows.iter_mut().enumerate() {
        let top_r = if idx == 0 { outer } else { inner };
        let bot_r = if idx + 1 == count { outer } else { inner };
        let corners = CornerRadius {
            nw: top_r,
            ne: top_r,
            sw: bot_r,
            se: bot_r,
        };
        let frame = egui::Frame::new()
            .fill(row_fill)
            .stroke(Stroke::new(1.0, stroke_col))
            .corner_radius(corners)
            .inner_margin(egui::Margin::symmetric(12, 8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            // SAFETY: each closure is invoked once by replacing it with a no-op via mem::replace.
            let f = std::mem::replace(draw_row, Box::new(|_| {}));
            f(ui);
        });
    }
    ui.spacing_mut().item_spacing.y = old_spacing;
}

#[derive(Clone, Copy)]
struct Motion {
    position: f32,
    velocity: f32,
    frame_nr: u64,
}

pub(crate) fn reset_motion(ctx: &egui::Context, id: egui::Id, position: f32) {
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

pub(crate) fn spring_motion(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    cfg: SpringConfig,
) -> (f32, f32) {
    if !palette().playful_motion {
        reset_motion(ctx, id, target);
        return (target, 0.0);
    }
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
        let decay = cfg.damping * 0.5;
        let delta = state.position - target;
        let amplitude = (-decay * dt).exp();
        let discriminant = cfg.stiffness - decay * decay;
        // Analytic solution covers underdamped, critical and overdamped motion uniformly.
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
            state.velocity * cos - (cfg.stiffness * delta + decay * state.velocity) * wave;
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

pub(crate) fn spring_scalar(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    stiffness: f32,
    damping: f32,
) -> f32 {
    spring_motion(
        ctx,
        id,
        target,
        SpringConfig { stiffness, damping },
    )
    .0
}

pub(crate) fn paint_top_specular(painter: &egui::Painter, rect: Rect, inset: f32) {
    let p = palette();
    let x0 = rect.left() + inset;
    let x1 = rect.right() - inset;
    if x1 > x0 {
        let col = if p.is_glass() {
            with_alpha(Color32::WHITE, 64)
        } else {
            with_alpha(Color32::WHITE, 20)
        };
        painter.hline(x0..=x1, rect.top() + 1.0, Stroke::new(1.0, col));
    }
}

pub(crate) fn paint_glass_sheen(painter: &egui::Painter, rect: Rect, radius: u8) {
    let p = palette();
    if p.is_glass() {
        if let Some(shape) = crate::glass::sheen(painter, rect, f32::from(radius), p) {
            painter.add(shape);
        }
    } else {
        paint_top_specular(painter, rect, (radius as f32 * 0.65).clamp(6.0, 16.0));
    }
}

pub(crate) fn dock_panel_frame() -> egui::Frame {
    let p = palette();
    if p.is_pro_studio() {
        egui::Frame::new()
            .fill(p.content_surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(6)
            .outer_margin(3)
            .inner_margin(9)
    } else if p.is_glass() {
        // HIG: content-layer panels stay crisp opaque surfaces, never blurred glass behind text.
        egui::Frame::new()
            .fill(p.content_surface)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(14)
            .outer_margin(4)
            .inner_margin(10)
    } else {
        egui::Frame::new()
            .fill(p.content_surface)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 105)))
            .corner_radius(14)
            .outer_margin(4)
            .inner_margin(10)
    }
}

pub(crate) fn show_dock_panel<R>(
    panel: egui::Panel,
    frame: egui::Frame,
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    panel.frame(frame).show(ui, add_contents)
}

pub(crate) fn show_floating_pill<R>(
    ui: &mut egui::Ui,
    source: Option<crate::glass::Source>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let p = palette();
    let frame = if p.is_glass() {
        egui::Frame::new()
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(20)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .shadow(Shadow {
                offset: [0, 8],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha(120),
            })
    } else if p.is_pro_studio() {
        egui::Frame::new()
            .fill(p.header)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .shadow(Shadow {
                offset: [0, 4],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(90),
            })
    } else {
        egui::Frame::new()
            .fill(p.surface_high)
            .stroke(Stroke::new(1.0, with_alpha(p.border, 130)))
            .corner_radius(18)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .shadow(Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(70),
            })
    };
    let result = frame.show(ui, |ui| {
        crate::glass::frosted_contents(
            ui,
            frame,
            false,
            crate::glass::GlassVariant::FloatingPill,
            source,
            add_contents,
        )
    });
    if !p.is_glass() && !p.is_pro_studio() && source.is_some() {
        paint_glass_sheen(ui.painter(), result.response.rect, 18);
    }
    result
}

pub(crate) fn modal_card_frame() -> egui::Frame {
    let p = palette();
    let radius = if p.is_pro_studio() { 10 } else { 20 };
    egui::Frame::new()
        .fill(p.content_surface)
        .stroke(Stroke::new(
            1.0,
            if p.is_glass() {
                p.border
            } else if p.is_pro_studio() {
                p.border
            } else {
                with_alpha(p.accent, 90)
            },
        ))
        .corner_radius(radius)
        .inner_margin(16)
        .shadow(Shadow {
            offset: [0, 12],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(145),
        })
}

pub(crate) fn configure_editor_style(ctx: &egui::Context) {
    sync_editor_style(ctx, &EditorSettings::default());
}

pub(crate) fn sync_editor_style(ctx: &egui::Context, settings: &EditorSettings) {
    let p = ThemePalette::from_settings(settings);
    set_active_palette(p);

    let fonts_id = egui::Id::unique("flopr_fonts_loaded");
    let loaded = ctx.data(|d| d.get_temp::<bool>(fonts_id).unwrap_or(false));
    if !loaded {
        let mut fonts = egui::FontDefinitions::default();
        let mut headings = fonts.families[&egui::FontFamily::Proportional].clone();
        if let Some(windows) = std::env::var_os("WINDIR") {
            let dir = PathBuf::from(windows).join("Fonts");
            let body_font = fs::read(dir.join("SegUIVar.ttf"))
                .or_else(|_| fs::read(dir.join("segoeui.ttf")));
            if let Ok(data) = body_font {
                fonts.font_data.insert(
                    "Segoe UI".into(),
                    Arc::new(egui::FontData::from_owned(data)),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "Segoe UI".into());
                headings.insert(0, "Segoe UI".into());
            }
            if let Ok(data) = fs::read(dir.join("seguisb.ttf")) {
                fonts.font_data.insert(
                    "Segoe UI Semibold".into(),
                    Arc::new(egui::FontData::from_owned(data)),
                );
                headings.insert(0, "Segoe UI Semibold".into());
            }
            if let Ok(data) = fs::read(dir.join("CascadiaMono.ttf")) {
                fonts.font_data.insert(
                    "Cascadia Mono".into(),
                    Arc::new(egui::FontData::from_owned(data)),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .insert(0, "Cascadia Mono".into());
            }
            if let Ok(data) = fs::read(dir.join("seguisym.ttf")) {
                fonts.font_data.insert(
                    "Segoe UI Symbol".into(),
                    Arc::new(egui::FontData::from_owned(data)),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("Segoe UI Symbol".into());
                headings.push("Segoe UI Symbol".into());
            }
        }
        fonts
            .families
            .insert(egui::FontFamily::Name("editor heading".into()), headings);
        ctx.set_fonts(fonts);
        ctx.data_mut(|d| d.insert_temp(fonts_id, true));
    }

    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.interact_size = Vec2::new(38.0, 26.0);
    style.spacing.button_padding = Vec2::new(11.0, 5.5);
    style.spacing.indent = 14.0;
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));

    let widget_radius = if p.is_pro_studio() {
        5
    } else if p.is_glass() {
        11
    } else {
        10
    };
    let window_radius = if p.is_pro_studio() {
        8
    } else if p.is_glass() {
        16
    } else {
        14
    };

    let visuals = &mut style.visuals;
    visuals.panel_fill = p.shell;
    visuals.window_fill = p.content_surface;
    visuals.window_corner_radius = CornerRadius::same(window_radius);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.is_glass() { 130 } else { 95 }),
    };
    visuals.menu_corner_radius = CornerRadius::same(if p.is_pro_studio() {
        6
    } else if p.is_glass() {
        14
    } else {
        12
    });
    visuals.faint_bg_color = p.header;
    visuals.extreme_bg_color = p.shell;
    visuals.text_edit_bg_color = Some(p.shell);
    visuals.code_bg_color = p.shell;
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.muted);
    visuals.selection.bg_fill = p.selected;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.collapsing_header_frame = true;
    visuals.indent_has_left_vline = false;

    let subtle_border = if p.is_pro_studio() {
        p.border
    } else {
        with_alpha(p.border, 210)
    };
    for (widget, fill, weak, outline) in [
        (
            &mut visuals.widgets.noninteractive,
            p.panel,
            p.panel,
            subtle_border,
        ),
        (
            &mut visuals.widgets.inactive,
            p.header,
            Color32::TRANSPARENT,
            subtle_border,
        ),
        (&mut visuals.widgets.hovered, p.elevated, p.header, p.accent),
        (
            &mut visuals.widgets.active,
            p.selected,
            p.selected,
            p.accent,
        ),
        (&mut visuals.widgets.open, p.selected, p.selected, p.accent),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = weak;
        widget.bg_stroke = Stroke::new(1.0, outline);
        widget.fg_stroke = Stroke::new(1.0, p.text);
        widget.corner_radius = CornerRadius::same(widget_radius);
        widget.expansion = 0.0;
    }

    ctx.set_global_style(style);
}

pub(crate) fn draw_tactile_tab(
    ui: &mut Ui,
    active: bool,
    icon: Option<Icon>,
    label: &str,
) -> Response {
    crate::theme_widgets::draw_tactile_tab(ui, active, icon, label)
}

pub(crate) fn draw_primary_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    min_size: Vec2,
    base_fill: Color32,
) -> Response {
    crate::theme_widgets::draw_primary_button(ui, icon, label, min_size, base_fill)
}

pub(crate) fn draw_tonal_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    min_size: Vec2,
) -> Response {
    crate::theme_widgets::draw_tonal_button(ui, icon, label, min_size)
}

#[allow(dead_code)]
pub(crate) fn draw_split_button(
    ui: &mut Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    menu_open: &mut bool,
    min_size: Vec2,
    menu_contents: impl FnOnce(&mut Ui),
) -> (Response, bool) {
    crate::theme_widgets::draw_split_button(ui, id_salt, icon, label, menu_open, min_size, menu_contents)
}

pub(crate) use crate::theme_widgets::{
    LANG_SWAP_AT, LANG_TOTAL_DUR, LangTransition, apply_lang_text_transition, paint_lang_shimmer,
};

pub(crate) fn draw_segmented_group<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    crate::theme_widgets::draw_segmented_group(ui, id_salt, current, items)
}

pub(crate) fn draw_pill_switch(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    crate::theme_widgets::draw_pill_switch(ui, value, label)
}

pub(crate) fn draw_wavy_progress(ui: &mut Ui, width: f32, active: bool) {
    crate::theme_widgets::draw_wavy_progress(ui, width, active);
}

pub(crate) fn draw_ambient_backdrop(
    painter: &egui::Painter,
    rect: Rect,
    time: f64,
    pointer_pos: Option<egui::Pos2>,
) {
    crate::theme_widgets::draw_ambient_backdrop(painter, rect, time, pointer_pos);
}

pub(crate) fn draw_interactive_logo(ui: &mut Ui, size: f32, id_salt: &str) -> Response {
    crate::theme_widgets::draw_interactive_logo(ui, size, id_salt)
}

pub(crate) fn trigger_sparkle_burst(ctx: &egui::Context, origin: egui::Pos2, count: usize) {
    crate::theme_widgets::trigger_sparkle_burst(ctx, origin, count);
}

pub(crate) fn paint_sparkles(ctx: &egui::Context, painter: &egui::Painter) {
    crate::theme_widgets::paint_sparkles(ctx, painter);
}

#[cfg(windows)]
pub(crate) fn configure_frameless_window_win32(window: &winit::window::Window) {
    use std::ffi::c_void;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        let hwnd = win32.hwnd.get();
        let dark: i32 = 1;
        let round: i32 = 2; // DWMWCP_ROUND
        unsafe {
            if DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4) < 0 {
                DwmSetWindowAttribute(hwnd, 19, (&dark as *const i32).cast(), 4);
            }
            DwmSetWindowAttribute(hwnd, 33, (&round as *const i32).cast(), 4);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn configure_frameless_window_win32(_window: &winit::window::Window) {}

pub(crate) fn handle_frameless_resize(ctx: &egui::Context, window: &winit::window::Window) {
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

pub(crate) fn draw_custom_titlebar(
    ui: &mut Ui,
    window: &winit::window::Window,
    title: &str,
    resizable: bool,
) -> bool {
    let p = palette();
    let mut close_clicked = false;
    let panel_fill = if p.is_glass() {
        Color32::TRANSPARENT
    } else {
        p.shell
    };
    egui::Panel::top("flopr_custom_titlebar")
        .exact_size(34.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(panel_fill)
                .inner_margin(egui::Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            let controls_w = if resizable { 104.0 } else { 70.0 };
            let drag_rect = Rect::from_min_max(
                full_rect.min,
                egui::pos2((full_rect.right() - controls_w).max(full_rect.left() + 40.0), full_rect.bottom()),
            );
            let drag_resp = ui.interact(
                drag_rect,
                egui::Id::unique("flopr_titlebar_drag"),
                egui::Sense::click_and_drag(),
            );
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                let _ = window.drag_window();
            }
            if resizable && drag_resp.double_clicked() {
                window.set_maximized(!window.is_maximized());
            }

            let logo_rect = Rect::from_center_size(
                egui::pos2(full_rect.left() + 10.0, full_rect.center().y),
                Vec2::splat(17.0),
            );
            crate::icon::paint_flopr_logo_styled(ui.painter(), logo_rect, 1.0, 0.0, 1.0, p.accent);
            ui.painter().text(
                egui::pos2(logo_rect.right() + 9.0, full_rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::new(12.5, egui::FontFamily::Name("editor heading".into())),
                p.muted,
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if titlebar_caption_btn(ui, CaptionKind::Close, p).clicked() {
                    close_clicked = true;
                }
                if resizable {
                    let is_max = window.is_maximized();
                    let kind = if is_max {
                        CaptionKind::Restore
                    } else {
                        CaptionKind::Maximize
                    };
                    if titlebar_caption_btn(ui, kind, p).clicked() {
                        window.set_maximized(!is_max);
                    }
                }
                if titlebar_caption_btn(ui, CaptionKind::Minimize, p).clicked() {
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

fn titlebar_caption_btn(ui: &mut Ui, kind: CaptionKind, p: ThemePalette) -> Response {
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
            with_alpha(p.danger, 200)
        } else if p.is_glass() {
            with_alpha(Color32::WHITE, 38)
        } else {
            p.elevated
        };
        let fill = lerp_color(Color32::TRANSPARENT, base_hover, hov);
        if fill.a() > 2 {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(7), fill);
        }
        let stroke_col = if matches!(kind, CaptionKind::Close) && hov > 0.2 {
            Color32::WHITE
        } else {
            lerp_color(p.muted, p.text, hov)
        };
        let stroke = Stroke::new(1.35, stroke_col);
        let c = rect.center();
        match kind {
            CaptionKind::Minimize => {
                ui.painter()
                    .line_segment([c + egui::vec2(-4.5, 0.5), c + egui::vec2(4.5, 0.5)], stroke);
            }
            CaptionKind::Maximize => {
                let box_rect = Rect::from_center_size(c, Vec2::splat(8.5));
                ui.painter()
                    .rect_stroke(box_rect, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
            }
            CaptionKind::Restore => {
                let front = Rect::from_center_size(c + egui::vec2(-1.2, 1.2), Vec2::splat(7.0));
                ui.painter()
                    .rect_stroke(front, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
                let back_tl = c + egui::vec2(-2.2, -3.5);
                let back_tr = c + egui::vec2(4.5, -3.5);
                let back_br = c + egui::vec2(4.5, 2.2);
                ui.painter().add(egui::Shape::line(
                    vec![back_tl, back_tr, back_br],
                    stroke,
                ));
            }
            CaptionKind::Close => {
                ui.painter()
                    .line_segment([c + egui::vec2(-4.0, -4.0), c + egui::vec2(4.0, 4.0)], stroke);
                ui.painter()
                    .line_segment([c + egui::vec2(4.0, -4.0), c + egui::vec2(-4.0, 4.0)], stroke);
            }
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(crate) fn accent_preview_color(preset: AccentPreset, custom: [u8; 3]) -> Color32 {
    let rgb = match preset {
        AccentPreset::Custom => custom,
        other => other.rgb(),
    };
    ensure_bright_accent(Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_color_interpolates_cleanly() {
        let mid = lerp_color(
            Color32::from_rgb(0, 100, 200),
            Color32::from_rgb(100, 200, 100),
            0.5,
        );
        assert_eq!(mid, Color32::from_rgb(50, 150, 150));
    }

    #[test]
    fn palettes_for_both_styles_and_presets_preserve_contrast() {
        for style in UiThemeStyle::ALL {
            for preset in AccentPreset::PRESETS {
                let p = ThemePalette::from_parts(style, preset.rgb(), true);
                assert!(
                    contrast_ratio(p.text, p.shell) >= 10.0,
                    "low shell text contrast for {:?} {:?}",
                    style,
                    preset
                );
                assert!(
                    contrast_ratio(p.on_primary, p.primary) >= 4.2,
                    "low button contrast for {:?} {:?}",
                    style,
                    preset
                );
            }
            let dark_custom = ThemePalette::from_parts(style, [20, 30, 40], true);
            assert!(contrast_ratio(dark_custom.on_primary, dark_custom.primary) >= 4.2);
        }
    }

    #[test]
    fn spring_steps_immediately_and_supports_underdamped_overshoot() {
        set_active_palette(ThemePalette::default_m3());
        let ctx = egui::Context::default();
        let id = egui::Id::unique("test_spring_overshoot");
        let mut saw_overshoot = false;
        let mut second_step = 0.0_f32;
        for frame in 0..80 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                if frame == 0 {
                    reset_motion(ui.ctx(), id, 0.0);
                }
                let (pos, _) = spring_motion(
                    ui.ctx(),
                    id,
                    1.0,
                    SpringConfig {
                        stiffness: 320.0,
                        damping: 14.0,
                    },
                );
                if frame == 1 {
                    second_step = pos;
                }
                if pos > 1.02 {
                    saw_overshoot = true;
                }
            });
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        assert!(second_step > 0.01, "expected non-zero step after reset, got {second_step}");
        assert!(saw_overshoot, "expected underdamped spring to overshoot 1.0");
    }
}
