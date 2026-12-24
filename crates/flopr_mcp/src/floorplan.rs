//! Top-down 3D floorplan blueprint renderer and 3D scene builder (`plan_floorplan_3d`, `build_floorplan_3d`).

use crate::{EngineRuntime, encode_base64, write_temp_png_and_encode};
use flopr_core::{
    AnchorKind, Collider3D, ColliderShape3D, EntityData, Floorplan3D, FloorplanReport, Light3D,
    LightKind3D, Material3D, Mesh3D, MeshKind, ResolvedProp, ViewMode, WallAxis,
    apply_surface_preset, find_surface_preset, solve_and_validate_floorplan,
};
use flopr_render::{EditorCameraOverride, RenderOptions, SceneRenderer};
use image::{ImageBuffer, Rgba, RgbaImage};
use serde_json::{Value, json};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

const BG_COLOR: [u8; 4] = [13, 21, 34, 255];
const GRID_MINOR: [u8; 4] = [24, 37, 56, 255];
const GRID_MAJOR: [u8; 4] = [34, 52, 77, 255];
const WALL_COLOR: [u8; 4] = [216, 228, 240, 255];
const WALL_OUTLINE: [u8; 4] = [255, 255, 255, 255];
const DOOR_CYAN: [u8; 4] = [44, 229, 255, 255];
const PROP_FILL: [u8; 4] = [166, 128, 66, 210];
const PROP_EDGE: [u8; 4] = [245, 200, 108, 255];
const LIGHT_COLOR: [u8; 4] = [255, 184, 77, 255];
const SPAWN_GREEN: [u8; 4] = [53, 232, 125, 255];
const POI_MAGENTA: [u8; 4] = [232, 108, 255, 255];
const CONFLICT_RED: [u8; 4] = [255, 69, 69, 255];
const TEXT_LIGHT: [u8; 4] = [235, 242, 250, 255];
const TEXT_DIM: [u8; 4] = [150, 174, 200, 255];

const ROOM_TINTS: [[u8; 3]; 6] = [
    [32, 54, 78],
    [38, 62, 72],
    [46, 52, 78],
    [34, 62, 62],
    [54, 50, 68],
    [40, 56, 68],
];

fn blend_pixel(img: &mut RgbaImage, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let px = img.get_pixel_mut(x as u32, y as u32);
    let a = color[3] as f32 / 255.0;
    let inv = 1.0 - a;
    px.0[0] = (color[0] as f32 * a + px.0[0] as f32 * inv).round() as u8;
    px.0[1] = (color[1] as f32 * a + px.0[1] as f32 * inv).round() as u8;
    px.0[2] = (color[2] as f32 * a + px.0[2] as f32 * inv).round() as u8;
    px.0[3] = 255;
}

fn fill_rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: [u8; 4]) {
    let sx = x0.min(x1).max(0);
    let ex = x0.max(x1).min(img.width() as i32 - 1);
    let sy = y0.min(y1).max(0);
    let ey = y0.max(y1).min(img.height() as i32 - 1);
    for y in sy..=ey {
        for x in sx..=ex {
            blend_pixel(img, x, y, color);
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, thick: i32, color: [u8; 4]) {
    let t = thick.max(1);
    let (lx, rx) = (x0.min(x1), x0.max(x1));
    let (ty, by) = (y0.min(y1), y0.max(y1));
    fill_rect(img, lx, ty, rx, ty + t - 1, color);
    fill_rect(img, lx, by - t + 1, rx, by, color);
    fill_rect(img, lx, ty, lx + t - 1, by, color);
    fill_rect(img, rx - t + 1, ty, rx, by, color);
}

fn draw_line(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, thick: i32, color: [u8; 4]) {
    let dx = (x1 - x0) as f32;
    let dy = (y1 - y0) as f32;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    let half = (thick - 1).max(0) / 2;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let px = (x0 as f32 + dx * t).round() as i32;
        let py = (y0 as f32 + dy * t).round() as i32;
        if half == 0 {
            blend_pixel(img, px, py, color);
        } else {
            fill_rect(img, px - half, py - half, px + half, py + half, color);
        }
    }
}

fn draw_circle_outline(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, color: [u8; 4]) {
    if radius <= 0 {
        return;
    }
    let steps = ((radius as f32 * std::f32::consts::TAU).ceil() as i32).max(24);
    for i in 0..steps {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU;
        let px = (cx as f32 + a.cos() * radius as f32).round() as i32;
        let py = (cy as f32 + a.sin() * radius as f32).round() as i32;
        blend_pixel(img, px, py, color);
    }
}

fn fill_circle(img: &mut RgbaImage, cx: i32, cy: i32, radius: i32, color: [u8; 4]) {
    let r2 = radius * radius;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= r2 {
                blend_pixel(img, cx + dx, cy + dy, color);
            }
        }
    }
}

fn draw_arc_dashed(
    img: &mut RgbaImage,
    cx: i32,
    cy: i32,
    radius: i32,
    a0: f32,
    a1: f32,
    color: [u8; 4],
) {
    let steps = ((radius as f32 * (a1 - a0).abs()).ceil() as i32).max(16);
    for i in 0..=steps {
        if (i / 3) % 2 == 1 {
            continue;
        }
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        let px = (cx as f32 + a.cos() * radius as f32).round() as i32;
        let py = (cy as f32 + a.sin() * radius as f32).round() as i32;
        blend_pixel(img, px, py, color);
    }
}

fn transliterate_to_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch.to_ascii_uppercase());
            continue;
        }
        let rep = match ch.to_ascii_lowercase() {
            'а' | 'А' => "A",
            'б' | 'Б' => "B",
            'в' | 'В' => "V",
            'г' | 'Г' => "G",
            'д' | 'Д' => "D",
            'е' | 'Е' | 'ё' | 'Ё' => "E",
            'ж' | 'Ж' => "ZH",
            'з' | 'З' => "Z",
            'и' | 'И' | 'й' | 'Й' => "I",
            'к' | 'К' => "K",
            'л' | 'Л' => "L",
            'м' | 'М' => "M",
            'н' | 'Н' => "N",
            'о' | 'О' => "O",
            'п' | 'П' => "P",
            'р' | 'Р' => "R",
            'с' | 'С' => "S",
            'т' | 'Т' => "T",
            'у' | 'У' => "U",
            'ф' | 'Ф' => "F",
            'х' | 'Х' => "H",
            'ц' | 'Ц' => "TS",
            'ч' | 'Ч' => "CH",
            'ш' | 'Ш' => "SH",
            'щ' | 'Щ' => "SCH",
            'ы' | 'Ы' => "Y",
            'э' | 'Э' => "E",
            'ю' | 'Ю' => "YU",
            'я' | 'Я' => "YA",
            'ъ' | 'Ъ' | 'ь' | 'Ь' => "",
            '×' => "X",
            '—' | '–' => "-",
            _ => "?",
        };
        out.push_str(rep);
    }
    out
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00100, 0b01000],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100],
        ' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

fn draw_text(img: &mut RgbaImage, text: &str, x: i32, y: i32, scale: i32, color: [u8; 4]) {
    let s = scale.max(1);
    let ascii = transliterate_to_ascii(text);
    let mut cx = x;
    for ch in ascii.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    fill_rect(
                        img,
                        cx + rx * s,
                        y + ry as i32 * s,
                        cx + rx * s + s - 1,
                        y + ry as i32 * s + s - 1,
                        color,
                    );
                }
            }
        }
        cx += 6 * s;
    }
}

fn text_width_px(text: &str, scale: i32) -> i32 {
    let ascii = transliterate_to_ascii(text);
    let n = ascii.chars().count() as i32;
    if n == 0 { 0 } else { (n * 6 - 1) * scale.max(1) }
}

fn draw_text_centered(
    img: &mut RgbaImage,
    text: &str,
    cx: i32,
    cy: i32,
    scale: i32,
    color: [u8; 4],
) {
    let w = text_width_px(text, scale);
    let h = 7 * scale.max(1);
    draw_text(img, text, cx - w / 2, cy - h / 2, scale, color);
}

fn render_blueprint_png(
    report: &FloorplanReport,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let w = width.clamp(256, 2048);
    let h = height.clamp(256, 2048);
    let mut img: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba(BG_COLOR));

    let header_h = 44.0_f32;
    let footer_h = 28.0_f32;
    let pad = 36.0_f32;
    let [bx0, bz0, bx1, bz1] = report.bounds_xz;
    let span_x = (bx1 - bx0).max(2.0);
    let span_z = (bz1 - bz0).max(2.0);
    let avail_w = (w as f32 - pad * 2.0).max(64.0);
    let avail_h = (h as f32 - header_h - footer_h - pad * 2.0).max(64.0);
    let ppm = (avail_w / span_x).min(avail_h / span_z);
    let draw_w = span_x * ppm;
    let draw_h = span_z * ppm;
    let ox = pad + (avail_w - draw_w) * 0.5;
    let oy = header_h + pad + (avail_h - draw_h) * 0.5;

    let to_px = |wx: f32, wz: f32| -> (i32, i32) {
        (
            (ox + (wx - bx0) * ppm).round() as i32,
            (oy + (wz - bz0) * ppm).round() as i32,
        )
    };

    let gx_start = (bx0 - 2.0).floor() as i32;
    let gx_end = (bx1 + 2.0).ceil() as i32;
    let gz_start = (bz0 - 2.0).floor() as i32;
    let gz_end = (bz1 + 2.0).ceil() as i32;
    for gx in gx_start..=gx_end {
        let (px, _) = to_px(gx as f32, bz0);
        let col = if gx % 5 == 0 { GRID_MAJOR } else { GRID_MINOR };
        draw_line(&mut img, px, header_h as i32, px, (h as f32 - footer_h) as i32, 1, col);
    }
    for gz in gz_start..=gz_end {
        let (_, py) = to_px(bx0, gz as f32);
        let col = if gz % 5 == 0 { GRID_MAJOR } else { GRID_MINOR };
        draw_line(&mut img, 0, py, w as i32 - 1, py, 1, col);
    }

    for (idx, r) in report.rooms.iter().enumerate() {
        let tint = ROOM_TINTS[idx % ROOM_TINTS.len()];
        let (px0, py0) = to_px(r.rect[0], r.rect[1]);
        let (px1, py1) = to_px(r.rect[2], r.rect[3]);
        fill_rect(&mut img, px0, py0, px1, py1, [tint[0], tint[1], tint[2], 210]);
    }

    let ng = &report.nav_grid;
    for cz in 0..ng.height {
        for cx in 0..ng.width {
            if !ng.is_cell_reachable(&report.reachable_mask, cx, cz) {
                continue;
            }
            let wx0 = ng.origin[0] + cx as f32 * ng.cell_size;
            let wz0 = ng.origin[1] + cz as f32 * ng.cell_size;
            let (px0, py0) = to_px(wx0, wz0);
            let (px1, py1) = to_px(wx0 + ng.cell_size, wz0 + ng.cell_size);
            fill_rect(&mut img, px0, py0, px1, py1, [53, 210, 130, 32]);
        }
    }

    for r in &report.rooms {
        let (px0, py0) = to_px(r.rect[0], r.rect[1]);
        let (px1, py1) = to_px(r.rect[2], r.rect[3]);
        let rcx = (px0 + px1) / 2;
        let rcy = (py0 + py1) / 2;
        let label = r.display_label();
        let dims = format!("{:.1}X{:.1}M", r.rect[2] - r.rect[0], r.rect[3] - r.rect[1]);
        let scale = if (px1 - px0).min(py1 - py0) > 150 { 2 } else { 1 };
        draw_text_centered(&mut img, label, rcx, rcy - 7 * scale, scale, TEXT_LIGHT);
        draw_text_centered(&mut img, &dims, rcx, rcy + 4 * scale, 1, TEXT_DIM);
    }

    for a in &report.anchors {
        if a.kind == AnchorKind::Light {
            let (px, py) = to_px(a.pos[0], a.pos[2]);
            let r_px = (a.range * ppm * 0.45).round().max(10.0) as i32;
            fill_circle(&mut img, px, py, r_px, [255, 184, 77, 20]);
            draw_circle_outline(&mut img, px, py, r_px, [255, 184, 77, 88]);
        }
    }

    for d in &report.doors {
        let (px0, py0) = to_px(d.opening_rect_xz[0], d.opening_rect_xz[1]);
        let (px1, py1) = to_px(d.opening_rect_xz[2], d.opening_rect_xz[3]);
        fill_rect(&mut img, px0, py0, px1, py1, [20, 72, 92, 220]);
        stroke_rect(&mut img, px0, py0, px1, py1, 2, DOOR_CYAN);
        if d.door_hinge {
            let r_px = (d.width_m * ppm * 0.85).round().max(8.0) as i32;
            match d.axis {
                WallAxis::X => {
                    let (hx, hy) = to_px(d.opening_rect_xz[0], d.center[2]);
                    draw_arc_dashed(&mut img, hx, hy, r_px, 0.0, std::f32::consts::FRAC_PI_2, DOOR_CYAN);
                }
                WallAxis::Z => {
                    let (hx, hy) = to_px(d.center[0], d.opening_rect_xz[1]);
                    draw_arc_dashed(&mut img, hx, hy, r_px, 0.0, std::f32::consts::FRAC_PI_2, DOOR_CYAN);
                }
            }
        }
    }

    for wall in &report.walls {
        if wall.is_lintel {
            continue;
        }
        let (px0, py0) = to_px(wall.rect_xz[0], wall.rect_xz[1]);
        let (px1, py1) = to_px(wall.rect_xz[2], wall.rect_xz[3]);
        fill_rect(&mut img, px0, py0, px1, py1, WALL_COLOR);
        stroke_rect(&mut img, px0, py0, px1, py1, 1, WALL_OUTLINE);
    }

    for p in &report.props {
        let (px0, py0) = to_px(p.footprint_xz[0], p.footprint_xz[1]);
        let (px1, py1) = to_px(p.footprint_xz[2], p.footprint_xz[3]);
        fill_rect(&mut img, px0, py0, px1, py1, PROP_FILL);
        stroke_rect(&mut img, px0, py0, px1, py1, 2, PROP_EDGE);
        let (pcx, pcy) = to_px(p.center_xz[0], p.center_xz[1]);
        let yaw = p.facing_deg.to_radians();
        let arrow_len = ((p.size[0].min(p.size[2]) * 0.45 * ppm).max(10.0)).min(28.0);
        let ax = (pcx as f32 + yaw.sin() * arrow_len).round() as i32;
        let ay = (pcy as f32 + yaw.cos() * arrow_len).round() as i32;
        draw_line(&mut img, pcx, pcy, ax, ay, 2, WALL_OUTLINE);
        fill_circle(&mut img, ax, ay, 2, WALL_OUTLINE);
        draw_text_centered(&mut img, &p.id, pcx, py0 - 6, 1, PROP_EDGE);
    }

    for a in &report.anchors {
        let (px, py) = to_px(a.pos[0], a.pos[2]);
        match a.kind {
            AnchorKind::Spawn => {
                fill_circle(&mut img, px, py, 8, [53, 232, 125, 70]);
                draw_circle_outline(&mut img, px, py, 8, SPAWN_GREEN);
                draw_line(&mut img, px - 12, py, px + 12, py, 1, SPAWN_GREEN);
                draw_line(&mut img, px, py - 12, px, py + 12, 1, SPAWN_GREEN);
                draw_text_centered(&mut img, "SPAWN", px, py + 16, 1, SPAWN_GREEN);
            }
            AnchorKind::Light => {
                fill_circle(&mut img, px, py, 4, LIGHT_COLOR);
                draw_text_centered(&mut img, &a.id, px, py + 12, 1, LIGHT_COLOR);
            }
            AnchorKind::Poi => {
                let d = 7;
                draw_line(&mut img, px, py - d, px + d, py, 2, POI_MAGENTA);
                draw_line(&mut img, px + d, py, px, py + d, 2, POI_MAGENTA);
                draw_line(&mut img, px, py + d, px - d, py, 2, POI_MAGENTA);
                draw_line(&mut img, px - d, py, px, py - d, 2, POI_MAGENTA);
                draw_text_centered(&mut img, &a.id, px, py + 14, 1, POI_MAGENTA);
            }
        }
    }

    for c in &report.conflicts {
        let (px0, py0) = to_px(c.rect_xz[0], c.rect_xz[1]);
        let (px1, py1) = to_px(c.rect_xz[2], c.rect_xz[3]);
        stroke_rect(&mut img, px0, py0, px1, py1, 3, CONFLICT_RED);
        let step = 12;
        let span = (px1 - px0).abs() + (py1 - py0).abs();
        let lx = px0.min(px1);
        let ty = py0.min(py1);
        let by = py0.max(py1);
        let rx = px0.max(px1);
        let mut off = 0;
        while off < span {
            let x_start = (lx + off).min(rx);
            let y_start = ty + (lx + off - x_start);
            let y_end = (ty + off).min(by);
            let x_end = lx + (ty + off - y_end);
            if y_start <= by && x_end <= rx {
                draw_line(&mut img, x_start, y_start, x_end, y_end, 1, [255, 69, 69, 130]);
            }
            off += step;
        }
    }

    fill_rect(&mut img, 0, 0, w as i32 - 1, header_h as i32 - 1, [9, 15, 25, 255]);
    draw_line(&mut img, 0, header_h as i32 - 1, w as i32 - 1, header_h as i32 - 1, 1, GRID_MAJOR);
    draw_text(&mut img, &format!("FLOORPLAN: {}", report.name), 16, 15, 2, TEXT_LIGHT);

    let status_text = if report.conflicts.is_empty() && report.all_rooms_reachable {
        String::from("OK")
    } else {
        format!(
            "CONFLICTS:{} UNREACH:{}",
            report.conflicts.len(),
            report.unreachable_rooms.len()
        )
    };
    let status_col = if report.conflicts.is_empty() && report.all_rooms_reachable {
        SPAWN_GREEN
    } else {
        CONFLICT_RED
    };
    let sw = text_width_px(&status_text, 2);
    draw_text(&mut img, &status_text, w as i32 - sw - 16, 15, 2, status_col);

    fill_rect(&mut img, 0, (h as f32 - footer_h) as i32, w as i32 - 1, h as i32 - 1, [9, 15, 25, 255]);
    let summary = format!(
        "ROOMS:{} WALLS:{} DOORS:{} PROPS:{} NAV:{}X{} CELL:{:.2}M",
        report.rooms.len(),
        report.walls.len(),
        report.doors.len(),
        report.props.len(),
        report.nav_grid.width,
        report.nav_grid.height,
        report.nav_grid.cell_size
    );
    draw_text(&mut img, &summary, 16, h as i32 - 18, 1, TEXT_DIM);

    let mut png_bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(png_bytes)
}

fn parse_floorplan_arg(args: &Value) -> Result<Floorplan3D, String> {
    let raw = args
        .get("plan")
        .ok_or_else(|| String::from("Missing object argument 'plan'"))?;
    serde_json::from_value::<Floorplan3D>(raw.clone())
        .map_err(|e| format!("Invalid floorplan spec: {e}"))
}

fn report_summary_json(report: &FloorplanReport) -> Value {
    json!({
        "name": report.name,
        "rooms": report.rooms.len(),
        "wall_segments": report.walls.len(),
        "doors": report.doors.len(),
        "props": report.props.len(),
        "anchors": report.anchors.len(),
        "nudged_props": report.nudged_props,
        "conflicts": report.conflicts,
        "reachable_rooms": report.reachable_rooms,
        "unreachable_rooms": report.unreachable_rooms,
        "reachable_anchors": report.reachable_anchors,
        "unreachable_anchors": report.unreachable_anchors,
        "all_rooms_reachable": report.all_rooms_reachable,
        "nav_grid": {
            "origin": report.nav_grid.origin,
            "cell_size": report.nav_grid.cell_size,
            "width": report.nav_grid.width,
            "height": report.nav_grid.height,
            "floor_y": report.nav_grid.floor_y,
            "walkable_cells": report.nav_grid.walkable_cell_count(),
            "packed_bytes": report.nav_grid.walkable.len(),
        },
        "bounds_xz": report.bounds_xz,
    })
}

pub(crate) fn execute_plan_floorplan_3d(args: &Value) -> Result<(Value, Option<String>), String> {
    let plan = parse_floorplan_arg(args)?;
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(1024) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(768) as u32;
    let report = solve_and_validate_floorplan(&plan);
    let png_bytes = render_blueprint_png(&report, width, height)?;

    let (saved_path, png_b64) = if let Some(out) = args.get("output_path").and_then(|v| v.as_str()) {
        let p = PathBuf::from(out);
        if let Some(parent) = p.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&p, &png_bytes).map_err(|e| e.to_string())?;
        (Some(p.display().to_string()), encode_base64(&png_bytes))
    } else {
        (None, write_temp_png_and_encode("floorplan", &png_bytes)?)
    };

    let mut result = report_summary_json(&report);
    result["width"] = json!(width.clamp(256, 2048));
    result["height"] = json!(height.clamp(256, 2048));
    if let Some(path) = saved_path {
        result["output_path"] = json!(path);
    }
    Ok((result, Some(png_b64)))
}

fn parse_hex_color(raw: &str) -> Option<[f32; 4]> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f32 / 255.0;
    let a = if hex.len() == 8 {
        u8::from_str_radix(&hex[6..8], 16).ok()? as f32 / 255.0
    } else {
        1.0
    };
    Some([r, g, b, a])
}

fn build_material(name: Option<&str>, fallback: [f32; 4], roughness: f32) -> Material3D {
    let mut mat = Material3D {
        base_color: fallback,
        roughness,
        ..Default::default()
    };
    if let Some(raw) = name.map(str::trim).filter(|s| !s.is_empty()) {
        if find_surface_preset(raw).is_some() {
            let _ = apply_surface_preset(&mut mat, raw, None, None, None);
        } else if let Some(col) = parse_hex_color(raw) {
            mat.base_color = col;
        }
    }
    mat
}

fn prop_mesh_kind(p: &ResolvedProp) -> MeshKind {
    if p.model.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        return MeshKind::Asset;
    }
    match p
        .primitive
        .as_deref()
        .unwrap_or("cube")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "sphere" => MeshKind::Sphere,
        "cylinder" => MeshKind::Cylinder,
        "capsule" => MeshKind::Capsule,
        "cone" => MeshKind::Cone,
        "pyramid" => MeshKind::Pyramid,
        "torus" => MeshKind::Torus,
        "plane" | "quad" => MeshKind::Plane,
        _ => MeshKind::Cube,
    }
}

fn static_box_entity(
    name: String,
    tag: &str,
    pos: [f32; 3],
    size: [f32; 3],
    mat: Material3D,
    cast_shadows: bool,
) -> EntityData {
    let mut e = EntityData::new_empty(0, name);
    e.tag = String::from(tag);
    e.transform.position = pos;
    e.transform.scale = size;
    e.mesh = Some(Mesh3D {
        kind: MeshKind::Cube,
        color: mat.base_color,
        unlit: false,
        asset_path: None,
        submesh: 0,
        cast_shadows,
        receive_shadows: true,
    });
    e.material3d = Some(mat);
    e.collider3d = Some(Collider3D {
        shape: ColliderShape3D::Box {
            half_extents: [0.5, 0.5, 0.5],
        },
        is_static: true,
        ..Default::default()
    });
    e
}

pub(crate) fn execute_build_floorplan_3d(
    rt: &mut EngineRuntime,
    args: &Value,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let plan = parse_floorplan_arg(args)?;
    let clear_prefix = args
        .get("clear_prefix")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let save_scene = args
        .get("save_scene")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let capture_overview = args
        .get("capture_overview")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let spawn_probes = args
        .get("spawn_probes")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let prefix = clear_prefix.unwrap_or("fp_");
    if let Some(cp) = clear_prefix {
        let to_remove: Vec<u64> = rt
            .world
            .list_entities()
            .into_iter()
            .filter(|e| e.name.starts_with(cp))
            .map(|e| e.id)
            .collect();
        for id in to_remove {
            let _ = rt.world.despawn(id);
        }
    }

    rt.world.view_mode = ViewMode::Mode3D;
    let report = solve_and_validate_floorplan(&plan);
    let mut spawned = 0usize;

    for r in &report.rooms {
        let [x0, z0, x1, z1] = r.rect;
        let rw = (x1 - x0).max(0.1);
        let rd = (z1 - z0).max(0.1);
        let cx = (x0 + x1) * 0.5;
        let cz = (z0 + z1) * 0.5;
        let slab_t = 0.1_f32;
        let fmat = build_material(r.floor_material.as_deref(), [0.46, 0.48, 0.50, 1.0], 0.85);
        rt.world.spawn_from_data(static_box_entity(
            format!("{prefix}floor_{}", r.id),
            "floorplan_floor",
            [cx, r.floor_y - slab_t * 0.5, cz],
            [rw + r.wall_thickness, slab_t, rd + r.wall_thickness],
            fmat,
            false,
        ));
        spawned += 1;

        if !r.open_ceiling {
            let cmat =
                build_material(r.ceiling_material.as_deref(), [0.76, 0.78, 0.80, 1.0], 0.90);
            rt.world.spawn_from_data(static_box_entity(
                format!("{prefix}ceiling_{}", r.id),
                "floorplan_ceiling",
                [cx, r.floor_y + r.height + slab_t * 0.5, cz],
                [rw + r.wall_thickness, slab_t, rd + r.wall_thickness],
                cmat,
                true,
            ));
            spawned += 1;
        }
    }

    for w in &report.walls {
        let wmat = build_material(w.material.as_deref(), [0.72, 0.73, 0.75, 1.0], 0.88);
        rt.world.spawn_from_data(static_box_entity(
            format!("{prefix}wall_{}", w.id),
            if w.is_lintel {
                "floorplan_lintel"
            } else {
                "floorplan_wall"
            },
            w.center,
            w.size,
            wmat,
            true,
        ));
        spawned += 1;
    }

    for d in &report.doors {
        if d.has_frame {
            let frame_t = 0.06_f32;
            let frame_depth = d.thickness + 0.04;
            let fmat = build_material(None, [0.28, 0.22, 0.18, 1.0], 0.72);
            let y_bottom = d.center[1] - d.height_m * 0.5;
            let (left_pos, right_pos, top_pos, jamb_size, top_size) = match d.axis {
                WallAxis::X => (
                    [d.center[0] - d.width_m * 0.5 + frame_t * 0.5, d.center[1], d.center[2]],
                    [d.center[0] + d.width_m * 0.5 - frame_t * 0.5, d.center[1], d.center[2]],
                    [d.center[0], y_bottom + d.height_m - frame_t * 0.5, d.center[2]],
                    [frame_t, d.height_m, frame_depth],
                    [d.width_m, frame_t, frame_depth],
                ),
                WallAxis::Z => (
                    [d.center[0], d.center[1], d.center[2] - d.width_m * 0.5 + frame_t * 0.5],
                    [d.center[0], d.center[1], d.center[2] + d.width_m * 0.5 - frame_t * 0.5],
                    [d.center[0], y_bottom + d.height_m - frame_t * 0.5, d.center[2]],
                    [frame_depth, d.height_m, frame_t],
                    [frame_depth, frame_t, d.width_m],
                ),
            };
            for (suffix, pos, sz) in [
                ("jamb_l", left_pos, jamb_size),
                ("jamb_r", right_pos, jamb_size),
                ("head", top_pos, top_size),
            ] {
                let mut e = EntityData::new_empty(0, format!("{prefix}door_{}_{suffix}", d.id));
                e.tag = String::from("floorplan_door_frame");
                e.transform.position = pos;
                e.transform.scale = sz;
                e.mesh = Some(Mesh3D {
                    kind: MeshKind::Cube,
                    color: fmat.base_color,
                    unlit: false,
                    asset_path: None,
                    submesh: 0,
                    cast_shadows: true,
                    receive_shadows: true,
                });
                e.material3d = Some(fmat.clone());
                rt.world.spawn_from_data(e);
                spawned += 1;
            }
        }
        if d.door_hinge {
            let panel_t = 0.05_f32;
            let pmat = build_material(None, [0.42, 0.30, 0.21, 1.0], 0.65);
            let mut panel = EntityData::new_empty(0, format!("{prefix}door_{}_panel", d.id));
            panel.tag = String::from("floorplan_door");
            let pw = (d.width_m - 0.12).max(0.4);
            match d.axis {
                WallAxis::X => {
                    panel.transform.position = [
                        d.center[0] - pw * 0.5,
                        d.center[1],
                        d.center[2] + pw * 0.5,
                    ];
                    panel.transform.scale = [panel_t, (d.height_m - 0.08).max(0.8), pw];
                }
                WallAxis::Z => {
                    panel.transform.position = [
                        d.center[0] + pw * 0.5,
                        d.center[1],
                        d.center[2] - pw * 0.5,
                    ];
                    panel.transform.scale = [pw, (d.height_m - 0.08).max(0.8), panel_t];
                }
            }
            panel.mesh = Some(Mesh3D {
                kind: MeshKind::Cube,
                color: pmat.base_color,
                unlit: false,
                asset_path: None,
                submesh: 0,
                cast_shadows: true,
                receive_shadows: true,
            });
            panel.material3d = Some(pmat);
            rt.world.spawn_from_data(panel);
            spawned += 1;
        }
    }

    for p in &report.props {
        let mut e = EntityData::new_empty(0, format!("{prefix}prop_{}", p.id));
        e.tag = String::from("floorplan_prop");
        let kind = prop_mesh_kind(p);
        let is_asset = kind == MeshKind::Asset;
        e.transform.position = [
            p.center_xz[0],
            if is_asset {
                p.floor_y
            } else {
                p.floor_y + p.size[1] * 0.5
            },
            p.center_xz[1],
        ];
        e.transform.rotation_deg = [0.0, p.facing_deg, 0.0];
        e.transform.scale = if is_asset { [1.0, 1.0, 1.0] } else { p.size };
        let mat = build_material(p.material.as_deref(), [0.58, 0.48, 0.36, 1.0], 0.72);
        e.mesh = Some(Mesh3D {
            kind,
            color: mat.base_color,
            unlit: false,
            asset_path: is_asset.then(|| p.model.clone()).flatten(),
            submesh: 0,
            cast_shadows: true,
            receive_shadows: true,
        });
        if !is_asset {
            e.material3d = Some(mat);
        }
        if p.collidable {
            let half = if is_asset {
                [p.size[0] * 0.5, p.size[1] * 0.5, p.size[2] * 0.5]
            } else {
                [0.5, 0.5, 0.5]
            };
            let offset = if is_asset {
                [0.0, p.size[1] * 0.5, 0.0]
            } else {
                [0.0, 0.0, 0.0]
            };
            e.collider3d = Some(Collider3D {
                shape: ColliderShape3D::Box { half_extents: half },
                offset,
                is_static: true,
                ..Default::default()
            });
        }
        rt.world.spawn_from_data(e);
        spawned += 1;
    }

    let mut lights_spawned = 0usize;
    for a in &report.anchors {
        let mut e = EntityData::new_empty(0, format!("{prefix}anchor_{}", a.id));
        e.transform.position = a.pos;
        match a.kind {
            AnchorKind::Light => {
                e.tag = String::from("floorplan_light");
                e.light3d = Some(Light3D {
                    kind: LightKind3D::Point { range: a.range },
                    color: a.color,
                    intensity: a.intensity,
                    cast_shadows: false,
                    enabled: true,
                    volumetric: 0.0,
                    shadow_bias: 0.0015,
                });
                lights_spawned += 1;
            }
            AnchorKind::Spawn => {
                e.tag = String::from("spawn");
                if spawn_probes {
                    e.transform.position[1] += 0.25;
                    e.transform.scale = [0.4, 0.4, 0.4];
                    e.mesh = Some(Mesh3D {
                        kind: MeshKind::Sphere,
                        color: [0.2, 0.9, 0.45, 1.0],
                        unlit: true,
                        ..Default::default()
                    });
                }
            }
            AnchorKind::Poi => {
                e.tag = String::from("poi");
                if spawn_probes {
                    e.transform.position[1] += 0.25;
                    e.transform.scale = [0.3, 0.3, 0.3];
                    e.mesh = Some(Mesh3D {
                        kind: MeshKind::Sphere,
                        color: [0.9, 0.4, 1.0, 1.0],
                        unlit: true,
                        ..Default::default()
                    });
                }
            }
        }
        rt.world.spawn_from_data(e);
        spawned += 1;
    }

    rt.world.nav_grid_3d = Some(report.nav_grid.clone());

    let mut saved_scene = false;
    if save_scene && rt.world.project_root.is_some() {
        rt.world.save_scene_file(None).map_err(|e| e.to_string())?;
        saved_scene = true;
    }

    let png_b64 = if capture_overview
        && let Some((device, queue, renderer)) = gpu
    {
        let [bx0, bz0, bx1, bz1] = report.bounds_xz;
        let center = [(bx0 + bx1) * 0.5, 1.0, (bz0 + bz1) * 0.5];
        let diag = ((bx1 - bx0).powi(2) + (bz1 - bz0).powi(2)).sqrt().max(4.0);
        let bytes = renderer
            .render_to_png(
                device,
                queue,
                &rt.world,
                800,
                600,
                RenderOptions {
                    show_grid: true,
                    show_colliders: false,
                    show_ui: false,
                    camera_override: Some(EditorCameraOverride::Orbit3D {
                        target: center,
                        yaw: 0.65,
                        pitch: 0.92,
                        distance: diag * 1.15,
                    }),
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
        Some(write_temp_png_and_encode("fp_overview", &bytes)?)
    } else {
        None
    };

    Ok((
        json!({
            "entities_spawned": spawned,
            "wall_segments": report.walls.len(),
            "doors": report.doors.len(),
            "props": report.props.len(),
            "lights": lights_spawned,
            "saved_scene": saved_scene,
            "all_rooms_reachable": report.all_rooms_reachable,
            "unreachable_rooms": report.unreachable_rooms,
            "nudged_props": report.nudged_props.len(),
            "conflicts": report.conflicts,
            "nav_grid": {
                "width": report.nav_grid.width,
                "height": report.nav_grid.height,
                "cell_size": report.nav_grid.cell_size,
                "walkable_cells": report.nav_grid.walkable_cell_count(),
            },
        }),
        png_b64,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plan_json() -> Value {
        json!({
            "name": "TestApartment",
            "rooms": [
                { "id": "living", "rect": [0.0, 0.0, 6.0, 4.5], "label": "Гостиная" },
                { "id": "kitchen", "rect": [6.0, 0.0, 10.0, 4.5], "label": "Kitchen" }
            ],
            "doors": [
                { "id": "d1", "room_a": "living", "room_b": "kitchen", "wall": "east", "width_m": 1.2, "door_hinge": true }
            ],
            "props": [
                { "id": "sofa", "room": "living", "anchor": { "kind": "wall", "wall": "north", "along_m": 0.0, "gap_m": 0.1 }, "size": [2.2, 0.9, 0.9] }
            ],
            "anchors": [
                { "id": "start", "kind": "spawn", "room": "living", "pos": [2.0, 2.5] },
                { "id": "lamp", "kind": "light", "room": "kitchen", "pos": [8.0, 2.25], "range": 6.0 }
            ]
        })
    }

    #[test]
    fn plan_floorplan_3d_returns_valid_png_and_report() {
        let rt = EngineRuntime::new_headless();
        assert!(rt.world.project_root.is_none());
        let (res, png_b64) = execute_plan_floorplan_3d(&json!({
            "plan": sample_plan_json(),
            "width": 640,
            "height": 480
        }))
        .expect("plan_floorplan_3d should succeed without open project");
        assert_eq!(res["all_rooms_reachable"], true);
        assert_eq!(res["rooms"], 2);
        let b64 = png_b64.expect("expected PNG base64");
        assert!(b64.starts_with("iVBORw0KGgo"), "expected PNG header base64");
    }

    #[test]
    fn build_floorplan_3d_spawns_scene_and_bakes_navgrid() {
        let mut rt = EngineRuntime::new_headless();
        let (res, _) = execute_build_floorplan_3d(
            &mut rt,
            &json!({
                "plan": sample_plan_json(),
                "clear_prefix": "fp_",
                "spawn_probes": true
            }),
            None,
        )
        .expect("build_floorplan_3d should succeed");
        assert_eq!(rt.world.view_mode, ViewMode::Mode3D);
        assert_eq!(res["all_rooms_reachable"], true);
        assert!(res["entities_spawned"].as_u64().unwrap() >= 10);
        let ng = rt.world.nav_grid_3d.as_ref().expect("nav_grid_3d must be baked");
        assert!(!ng.find_path_world([2.0, 0.0, 2.5], [8.0, 0.0, 2.25]).is_empty());
    }
}
