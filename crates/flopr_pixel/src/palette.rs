use crate::PixelError;

pub type Rgba = [u8; 4];

pub const TRANSPARENT: Rgba = [0, 0, 0, 0];

#[derive(Clone, Debug)]
pub struct Palette {
    name: String,
    entries: Vec<(String, Rgba)>,
}

const PALETTE_PICO8: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("dark_blue", "#1D2B53"),
    ("dark_purple", "#7E2553"),
    ("dark_green", "#008751"),
    ("brown", "#AB5236"),
    ("dark_gray", "#5F574F"),
    ("light_gray", "#C2C3C7"),
    ("white", "#FFF1E8"),
    ("red", "#FF004D"),
    ("orange", "#FFA300"),
    ("yellow", "#FFEC27"),
    ("green", "#00E436"),
    ("blue", "#29ADFF"),
    ("indigo", "#83769C"),
    ("pink", "#FF77A8"),
    ("peach", "#FFCCAA"),
];

const PALETTE_DB16: &[(&str, &str)] = &[
    ("black", "#140c1c"),
    ("dark_purple", "#442434"),
    ("dark_blue", "#30346d"),
    ("dark_gray", "#4e4a4e"),
    ("brown", "#854c30"),
    ("dark_green", "#346524"),
    ("red", "#d04648"),
    ("gray", "#757161"),
    ("blue", "#597dce"),
    ("orange", "#d27d2c"),
    ("light_gray", "#8595a1"),
    ("light_green", "#6daa2c"),
    ("peach", "#d2aa99"),
    ("cyan", "#6dc2ca"),
    ("yellow", "#dad45e"),
    ("white", "#deeed6"),
];

const PALETTE_SWEETIE16: &[(&str, &str)] = &[
    ("dark_purple", "#1a1c2c"),
    ("navy", "#5d275d"),
    ("wine", "#b13e53"),
    ("coral", "#ef7d57"),
    ("orange", "#ffcd75"),
    ("lime", "#a7f070"),
    ("green", "#38b764"),
    ("dark_green", "#257179"),
    ("dark_blue", "#29366f"),
    ("blue", "#3b5dc9"),
    ("light_blue", "#41a6f6"),
    ("cyan", "#73eff7"),
    ("white", "#f4f4f4"),
    ("silver", "#94b0c2"),
    ("gray", "#566c86"),
    ("charcoal", "#333c57"),
];

const PALETTE_DB32: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("valhalla", "#222034"),
    ("dark_taupe", "#523b40"),
    ("dark_maroon", "#45283c"),
    ("deep_red", "#663931"),
    ("navy", "#3f3f74"),
    ("slate_blue", "#306082"),
    ("royal_blue", "#5b6ee1"),
    ("sky_blue", "#639bff"),
    ("cyan", "#5fcde4"),
    ("ice_blue", "#cbdbfc"),
    ("white", "#ffffff"),
    ("silver", "#9badb7"),
    ("gray", "#847e87"),
    ("dark_gray", "#696a6a"),
    ("charcoal", "#595652"),
    ("plum", "#76428a"),
    ("crimson", "#ac3232"),
    ("coral", "#d95763"),
    ("terracotta", "#d77643"),
    ("orange", "#edad54"),
    ("amber", "#fbf236"),
    ("moss", "#8f974a"),
    ("olive", "#4b692f"),
    ("dark_olive", "#524b24"),
    ("mud_green", "#323c39"),
    ("deep_green", "#3f773b"),
    ("green", "#69b764"),
    ("lime", "#99e550"),
    ("khaki", "#d4e68e"),
    ("sand", "#b86f50"),
    ("tan", "#e4a672"),
];

const PALETTE_EDG32: &[(&str, &str)] = &[
    ("brick", "#be4a2f"),
    ("terracotta", "#d77643"),
    ("beige", "#ead4aa"),
    ("tan", "#e4a672"),
    ("sienna", "#b86f50"),
    ("chestnut", "#733e39"),
    ("dark_plum", "#3e2731"),
    ("crimson", "#a22633"),
    ("ruby", "#e43b44"),
    ("orange", "#f77622"),
    ("amber", "#feae34"),
    ("yellow", "#fee761"),
    ("lime", "#63c74d"),
    ("green", "#3e8948"),
    ("forest", "#265c42"),
    ("deep_teal", "#193c3e"),
    ("cobalt", "#124e89"),
    ("azure", "#0099db"),
    ("cyan", "#2ce8f5"),
    ("cloud", "#ffffff"),
    ("silver", "#c0cbdc"),
    ("steel", "#8b9bb4"),
    ("slate", "#5a6988"),
    ("ink", "#3a4466"),
    ("night", "#262b44"),
    ("obsidian", "#181425"),
    ("hot_pink", "#ff0044"),
    ("purple", "#68386c"),
    ("mauve", "#b55088"),
    ("salmon", "#f6757a"),
    ("peach", "#e8b796"),
    ("caramel", "#c28569"),
];

const PALETTE_GAMEBOY: &[(&str, &str)] = &[
    ("darkest", "#0f380f"),
    ("dark", "#306230"),
    ("light", "#8bac0f"),
    ("lightest", "#9bbc0f"),
];

impl Palette {
    pub fn builtin_names() -> &'static [&'static str] {
        &["edg32", "pico8", "db16", "sweetie16", "db32", "gameboy"]
    }

    pub fn load(name: &str) -> Result<Self, PixelError> {
        let key = name.trim().to_ascii_lowercase();
        let raw = match key.as_str() {
            "pico8" => PALETTE_PICO8,
            "db16" | "dawnbringer16" => PALETTE_DB16,
            "sweetie16" => PALETTE_SWEETIE16,
            "db32" | "dawnbringer32" => PALETTE_DB32,
            "edg32" | "endesga32" => PALETTE_EDG32,
            "gameboy" => PALETTE_GAMEBOY,
            _ => return Err(PixelError::UnknownPalette(name.to_string())),
        };
        let mut entries = Vec::with_capacity(raw.len());
        for (color_name, hex) in raw {
            let rgba = hex_to_rgba(hex)?;
            entries.push(((*color_name).to_string(), rgba));
        }
        Ok(Self { name: key, entries })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn colors(&self) -> &[(String, Rgba)] {
        &self.entries
    }

    pub fn get(&self, key: &str) -> Option<Rgba> {
        let trimmed = key.trim();
        if let Some((_, rgba)) = self
            .entries
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(trimmed))
        {
            return Some(*rgba);
        }
        let lower = trimmed.to_ascii_lowercase();
        let alias = match self.name.as_str() {
            "edg32" | "endesga32" => match lower.as_str() {
                "deep_black" => Some("obsidian"),
                "dark_maroon" | "shadow_purple" => Some("crimson"),
                "burnt_orange" => Some("orange"),
                "gold" => Some("tan"),
                "earth" => Some("chestnut"),
                "dark_earth" => Some("dark_plum"),
                "lemon" => Some("amber"),
                "banana" => Some("yellow"),
                "deep_green" => Some("forest"),
                "sea_dark" => Some("deep_teal"),
                "midnight" => Some("cobalt"),
                "sea_blue" => Some("azure"),
                "sky" => Some("cyan"),
                "light_gray" => Some("silver"),
                "plum" => Some("purple"),
                "pink" => Some("salmon"),
                "magenta" => Some("hot_pink"),
                "rose" => Some("peach"),
                "cream" => Some("beige"),
                _ => None,
            },
            "db32" | "dawnbringer32" => match lower.as_str() {
                "dark_blue" => Some("valhalla"),
                "dark_purple" => Some("dark_taupe"),
                "teal" => Some("royal_blue"),
                "bright_cyan" => Some("ice_blue"),
                "purple" => Some("charcoal"),
                "brick_brown" => Some("plum"),
                "violet" => Some("crimson"),
                "salmon" => Some("terracotta"),
                "yellow" => Some("moss"),
                "forest_green" => Some("dark_olive"),
                _ => None,
            },
            _ => None,
        };
        alias.and_then(|canonical| {
            self.entries
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(canonical))
                .map(|(_, rgba)| *rgba)
        })
    }

    pub fn resolve(&self, input: &str) -> Result<Option<Rgba>, PixelError> {
        let trimmed = input.trim();
        let lower = trimmed.to_ascii_lowercase();
        if matches!(lower.as_str(), "transparent" | "none" | "" | ".") {
            return Ok(None);
        }
        if let Some(rgba) = self.get(trimmed) {
            return Ok(Some(rgba));
        }
        parse_color(trimmed)
    }

    pub fn nearest(&self, target: Rgba) -> Rgba {
        let tr = target[0] as i64;
        let tg = target[1] as i64;
        let tb = target[2] as i64;
        let mut best = target;
        let mut best_dist = i64::MAX;
        for (_, col) in &self.entries {
            let rmean = (col[0] as i64 + tr) / 2;
            let dr = col[0] as i64 - tr;
            let dg = col[1] as i64 - tg;
            let db = col[2] as i64 - tb;
            let dist = ((512 + rmean) * dr * dr) / 256
                + 4 * dg * dg
                + ((767 - rmean) * db * db) / 256;
            if dist < best_dist {
                best_dist = dist;
                best = *col;
            }
        }
        best
    }

    pub fn snap_ramp(&self, ramp: &[Rgba]) -> Vec<Rgba> {
        ramp.iter().map(|c| self.nearest(*c)).collect()
    }
}

pub fn hex_to_rgba(hex_str: &str) -> Result<Rgba, PixelError> {
    let cleaned = hex_str.trim().trim_start_matches('#');
    let bytes = cleaned.as_bytes();
    let parse_nibble = |b: u8| -> Result<u8, PixelError> {
        let c = b as char;
        c.to_digit(16)
            .map(|v| (v as u8) * 17)
            .ok_or_else(|| PixelError::InvalidColor(hex_str.to_string()))
    };
    let parse_pair = |hi: u8, lo: u8| -> Result<u8, PixelError> {
        let pair = [hi, lo];
        let s = std::str::from_utf8(&pair)
            .map_err(|_| PixelError::InvalidColor(hex_str.to_string()))?;
        u8::from_str_radix(s, 16).map_err(|_| PixelError::InvalidColor(hex_str.to_string()))
    };
    match bytes.len() {
        3 => Ok([
            parse_nibble(bytes[0])?,
            parse_nibble(bytes[1])?,
            parse_nibble(bytes[2])?,
            255,
        ]),
        4 => Ok([
            parse_nibble(bytes[0])?,
            parse_nibble(bytes[1])?,
            parse_nibble(bytes[2])?,
            parse_nibble(bytes[3])?,
        ]),
        6 => Ok([
            parse_pair(bytes[0], bytes[1])?,
            parse_pair(bytes[2], bytes[3])?,
            parse_pair(bytes[4], bytes[5])?,
            255,
        ]),
        8 => Ok([
            parse_pair(bytes[0], bytes[1])?,
            parse_pair(bytes[2], bytes[3])?,
            parse_pair(bytes[4], bytes[5])?,
            parse_pair(bytes[6], bytes[7])?,
        ]),
        _ => Err(PixelError::InvalidColor(hex_str.to_string())),
    }
}

pub fn rgba_to_hex(rgba: Rgba, include_alpha: bool) -> String {
    if include_alpha && rgba[3] < 255 {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            rgba[0], rgba[1], rgba[2], rgba[3]
        )
    } else {
        format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2])
    }
}

pub fn parse_color(color: &str) -> Result<Option<Rgba>, PixelError> {
    let lower = color.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "transparent" | "none" | "" | ".") {
        return Ok(None);
    }
    if lower.starts_with('#') {
        return hex_to_rgba(&lower).map(Some);
    }
    let named = match lower.as_str() {
        "black" => Some([0, 0, 0, 255]),
        "white" => Some([255, 255, 255, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 255, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "yellow" => Some([255, 255, 0, 255]),
        "cyan" => Some([0, 255, 255, 255]),
        "magenta" => Some([255, 0, 255, 255]),
        "orange" => Some([255, 165, 0, 255]),
        "purple" => Some([128, 0, 128, 255]),
        "pink" => Some([255, 192, 203, 255]),
        "brown" => Some([139, 69, 19, 255]),
        "gold" => Some([255, 215, 0, 255]),
        "silver" => Some([192, 192, 192, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        "light_gray" | "light_grey" => Some([200, 200, 200, 255]),
        "dark_gray" | "dark_grey" => Some([64, 64, 64, 255]),
        _ => None,
    };
    named
        .map(Some)
        .ok_or_else(|| PixelError::InvalidColor(color.to_string()))
}

fn shortest_hue_arc(from_h: f32, to_h: f32) -> f32 {
    let mut diff = (to_h - from_h).rem_euclid(1.0);
    if diff > 0.5 {
        diff -= 1.0;
    }
    diff
}

pub fn create_ramp(
    base: Rgba,
    steps: usize,
    darken_factor: f32,
    brighten_factor: f32,
    hue_shift_deg: f32,
) -> Vec<Rgba> {
    if steps == 0 {
        return Vec::new();
    }
    let (h, l, s) = rgb_to_hls(
        base[0] as f32 / 255.0,
        base[1] as f32 / 255.0,
        base[2] as f32 / 255.0,
    );
    let max_shift = (hue_shift_deg.abs() / 360.0).min(0.25);
    let cool_target = 240.0 / 360.0;
    let warm_target = 55.0 / 360.0;
    let mut ramp = Vec::with_capacity(steps);
    for i in 0..steps {
        let t = if steps == 1 {
            0.0
        } else {
            -1.0 + (2.0 * (i as f32) / ((steps - 1) as f32))
        };
        let (new_l, new_s, new_h) = if t < 0.0 {
            let nl = (l * (1.0 + t * darken_factor)).max(0.0);
            let ns = if s > 0.04 {
                (s * (1.0 + 0.12 * t.abs())).clamp(0.0, 1.0)
            } else {
                s
            };
            let arc = shortest_hue_arc(h, cool_target);
            let shift = if hue_shift_deg > 0.0 {
                arc.clamp(-max_shift, max_shift) * t.abs()
            } else {
                -(t.abs() * hue_shift_deg / 360.0)
            };
            let nh = (h + shift).rem_euclid(1.0);
            (nl, ns, nh)
        } else {
            let nl = (l + ((1.0 - l) * t * brighten_factor)).min(1.0);
            let ns = if s > 0.04 {
                (s * (1.0 - 0.12 * t)).clamp(0.0, 1.0)
            } else {
                s
            };
            let arc = shortest_hue_arc(h, warm_target);
            let shift = if hue_shift_deg > 0.0 {
                arc.clamp(-max_shift, max_shift) * t
            } else {
                t * hue_shift_deg / 360.0
            };
            let nh = (h + shift).rem_euclid(1.0);
            (nl, ns, nh)
        };
        let (nr, ng, nb) = hls_to_rgb(new_h, new_l, new_s);
        ramp.push([
            (nr * 255.0).clamp(0.0, 255.0) as u8,
            (ng * 255.0).clamp(0.0, 255.0) as u8,
            (nb * 255.0).clamp(0.0, 255.0) as u8,
            base[3],
        ]);
    }
    ramp
}

pub fn shift_color_for_outline(rgba: Rgba, darken: f32, hue_shift_deg: f32) -> Rgba {
    let (h, l, s) = rgb_to_hls(
        rgba[0] as f32 / 255.0,
        rgba[1] as f32 / 255.0,
        rgba[2] as f32 / 255.0,
    );
    let d = darken.clamp(0.0, 0.95);
    let nl = (l * (1.0 - d)).clamp(0.03, 0.9);
    let ns = if s > 0.05 {
        (s * 1.12).clamp(0.0, 1.0)
    } else {
        s
    };
    let max_shift = (hue_shift_deg.abs() / 360.0).min(0.25);
    let arc = shortest_hue_arc(h, 245.0 / 360.0);
    let nh = (h + arc.clamp(-max_shift, max_shift)).rem_euclid(1.0);
    let (nr, ng, nb) = hls_to_rgb(nh, nl, ns);
    [
        (nr * 255.0).clamp(0.0, 255.0) as u8,
        (ng * 255.0).clamp(0.0, 255.0) as u8,
        (nb * 255.0).clamp(0.0, 255.0) as u8,
        rgba[3],
    ]
}

fn rgb_to_hls(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let sumc = maxc + minc;
    let rangec = maxc - minc;
    let l = sumc / 2.0;
    if rangec <= f32::EPSILON {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 {
        rangec / sumc
    } else {
        rangec / (2.0 - maxc - minc)
    };
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    let h = if (r - maxc).abs() <= f32::EPSILON {
        bc - gc
    } else if (g - maxc).abs() <= f32::EPSILON {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    ((h / 6.0).rem_euclid(1.0), l, s)
}

fn hls_to_rgb(h: f32, l: f32, s: f32) -> (f32, f32, f32) {
    if s <= f32::EPSILON {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 {
        l * (1.0 + s)
    } else {
        l + s - (l * s)
    };
    let m1 = 2.0 * l - m2;
    (
        hls_v(m1, m2, h + 1.0 / 3.0),
        hls_v(m1, m2, h),
        hls_v(m1, m2, h - 1.0 / 3.0),
    )
}

fn hls_v(m1: f32, m2: f32, hue: f32) -> f32 {
    let h = hue.rem_euclid(1.0);
    if h < 1.0 / 6.0 {
        m1 + (m2 - m1) * h * 6.0
    } else if h < 0.5 {
        m2
    } else if h < 2.0 / 3.0 {
        m1 + (m2 - m1) * (2.0 / 3.0 - h) * 6.0
    } else {
        m1
    }
}
