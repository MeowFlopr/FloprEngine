use crate::ArtError;

pub type RgbaF = [f32; 4];

pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

pub fn rgba_u8_to_linear(px: [u8; 4]) -> RgbaF {
    [
        srgb_to_linear(px[0] as f32 / 255.0),
        srgb_to_linear(px[1] as f32 / 255.0),
        srgb_to_linear(px[2] as f32 / 255.0),
        px[3] as f32 / 255.0,
    ]
}

pub fn linear_to_rgba_u8(px: RgbaF) -> [u8; 4] {
    [
        (linear_to_srgb(px[0]) * 255.0).round().clamp(0.0, 255.0) as u8,
        (linear_to_srgb(px[1]) * 255.0).round().clamp(0.0, 255.0) as u8,
        (linear_to_srgb(px[2]) * 255.0).round().clamp(0.0, 255.0) as u8,
        (px[3].clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

pub fn lerp_rgba(a: RgbaF, b: RgbaF, t: f32) -> RgbaF {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        a[3] + (b[3] - a[3]) * k,
    ]
}

pub fn derive_shadow_tint(c: RgbaF, amount: f32) -> RgbaF {
    let k = amount.clamp(0.0, 0.95);
    let cool = [c[0] * 0.65, c[1] * 0.72, (c[2] * 1.15).min(1.0)];
    [
        (c[0] * (1.0 - k) + cool[0] * k * (1.0 - k * 0.55)).max(0.0),
        (c[1] * (1.0 - k) + cool[1] * k * (1.0 - k * 0.55)).max(0.0),
        (c[2] * (1.0 - k * 0.78) + cool[2] * k * 0.35).min(1.0),
        c[3],
    ]
}

pub fn derive_highlight_tint(c: RgbaF, amount: f32) -> RgbaF {
    let k = amount.clamp(0.0, 1.0);
    let warm = [1.0, 0.96, 0.84];
    [
        c[0] + (warm[0] - c[0]) * k,
        c[1] + (warm[1] - c[1]) * k,
        c[2] + (warm[2] - c[2]) * k,
        c[3],
    ]
}

pub fn derive_outline_color(c: RgbaF, darken: f32) -> RgbaF {
    let d = darken.clamp(0.1, 0.95);
    let scale = 1.0 - d;
    [
        (c[0] * scale * 0.72 + 0.008).clamp(0.005, 0.5),
        (c[1] * scale * 0.76 + 0.007).clamp(0.005, 0.5),
        (c[2] * scale * 0.95 + 0.018).clamp(0.01, 0.6),
        c[3],
    ]
}

pub fn parse_hex_color(hex: &str) -> Result<RgbaF, ArtError> {
    let cleaned = hex.trim().trim_start_matches('#');
    let bytes = cleaned.as_bytes();
    let nibble = |b: u8| -> Result<u8, ArtError> {
        (b as char)
            .to_digit(16)
            .map(|v| (v as u8) * 17)
            .ok_or_else(|| ArtError::InvalidColor(hex.to_string()))
    };
    let pair = |hi: u8, lo: u8| -> Result<u8, ArtError> {
        let buf = [hi, lo];
        let s = std::str::from_utf8(&buf)
            .map_err(|_| ArtError::InvalidColor(hex.to_string()))?;
        u8::from_str_radix(s, 16).map_err(|_| ArtError::InvalidColor(hex.to_string()))
    };
    let u8_col = match bytes.len() {
        3 => [nibble(bytes[0])?, nibble(bytes[1])?, nibble(bytes[2])?, 255],
        4 => [
            nibble(bytes[0])?,
            nibble(bytes[1])?,
            nibble(bytes[2])?,
            nibble(bytes[3])?,
        ],
        6 => [
            pair(bytes[0], bytes[1])?,
            pair(bytes[2], bytes[3])?,
            pair(bytes[4], bytes[5])?,
            255,
        ],
        8 => [
            pair(bytes[0], bytes[1])?,
            pair(bytes[2], bytes[3])?,
            pair(bytes[4], bytes[5])?,
            pair(bytes[6], bytes[7])?,
        ],
        _ => return Err(ArtError::InvalidColor(hex.to_string())),
    };
    Ok(rgba_u8_to_linear(u8_col))
}

const PALETTE_FANTASY: &[(&str, &str)] = &[
    ("ink", "#1e1b2e"),
    ("cream", "#f4ecd8"),
    ("gold", "#f2b84b"),
    ("amber", "#d97b29"),
    ("crimson", "#c93b4b"),
    ("emerald", "#2eb872"),
    ("jade", "#1b7a5e"),
    ("cobalt", "#3468c0"),
    ("sky", "#6ec1e4"),
    ("violet", "#7b4ea3"),
    ("steel", "#8e9aaf"),
    ("slate", "#4a5368"),
];

const PALETTE_PASTEL: &[(&str, &str)] = &[
    ("ink", "#3b354d"),
    ("ivory", "#fff8f0"),
    ("peach", "#ffb5a7"),
    ("rose", "#f28482"),
    ("mint", "#84dcc6"),
    ("sage", "#a3c9a8"),
    ("sky", "#a0c4ff"),
    ("lavender", "#bdb2ff"),
    ("butter", "#fdffb6"),
    ("coral", "#ff9f80"),
];

const PALETTE_HOLLOW: &[(&str, &str)] = &[
    ("void", "#0d0f18"),
    ("abyss", "#1c2033"),
    ("stone", "#46506e"),
    ("mist", "#8fa0bf"),
    ("bone", "#e8eaf2"),
    ("soul", "#9be7ff"),
    ("infection", "#ff8c2b"),
    ("crimson", "#b8324c"),
    ("moss", "#4b7f52"),
];

const PALETTE_CYBERPUNK: &[(&str, &str)] = &[
    ("obsidian", "#0b0d17"),
    ("chrome", "#d8e2ef"),
    ("steel", "#5c6b82"),
    ("neon_cyan", "#00f5d4"),
    ("neon_pink", "#ff2a85"),
    ("electric", "#4361ee"),
    ("acid", "#b5f842"),
    ("amber", "#ffbe0b"),
];

const PALETTE_COZY: &[(&str, &str)] = &[
    ("espresso", "#3d2b24"),
    ("oat", "#f6ebd8"),
    ("honey", "#eab65d"),
    ("terracotta", "#d2694c"),
    ("sage", "#749c75"),
    ("pine", "#3c6255"),
    ("denim", "#4d6b8a"),
    ("berry", "#9e475e"),
    ("warm_gray", "#9c8d84"),
];

const PALETTE_CEL_ANIME: &[(&str, &str)] = &[
    ("line", "#231c2e"),
    ("paper", "#faf6f2"),
    ("skin", "#ffd7bd"),
    ("blush", "#f4978e"),
    ("azure", "#3a86ff"),
    ("emerald", "#06d6a0"),
    ("gold", "#ffd166"),
    ("ruby", "#ef476f"),
    ("plum", "#6c4b8f"),
];

#[derive(Clone, Debug)]
pub struct ArtPalette {
    entries: Vec<(String, RgbaF)>,
}

impl ArtPalette {
    pub fn builtin_names() -> &'static [&'static str] {
        &[
            "fantasy",
            "pastel",
            "hollow",
            "cyberpunk",
            "cozy",
            "cel_anime",
        ]
    }

    pub fn load(name: &str) -> Result<Self, ArtError> {
        let key = name.trim().to_ascii_lowercase();
        let raw = match key.as_str() {
            "fantasy" => PALETTE_FANTASY,
            "pastel" => PALETTE_PASTEL,
            "hollow" => PALETTE_HOLLOW,
            "cyberpunk" => PALETTE_CYBERPUNK,
            "cozy" => PALETTE_COZY,
            "cel_anime" => PALETTE_CEL_ANIME,
            _ => return Err(ArtError::UnknownPalette(name.to_string())),
        };
        let mut entries = Vec::with_capacity(raw.len());
        for (n, hex) in raw {
            entries.push(((*n).to_string(), parse_hex_color(hex)?));
        }
        Ok(Self { entries })
    }

    pub fn resolve(&self, input: &str) -> Result<RgbaF, ArtError> {
        let trimmed = input.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some((_, c)) = self
            .entries
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(trimmed))
        {
            return Ok(*c);
        }
        if lower.starts_with('#') {
            return parse_hex_color(&lower);
        }
        let named = match lower.as_str() {
            "transparent" | "none" | "" => Some([0.0, 0.0, 0.0, 0.0]),
            "black" => Some(rgba_u8_to_linear([0, 0, 0, 255])),
            "white" => Some(rgba_u8_to_linear([255, 255, 255, 255])),
            "red" => Some(rgba_u8_to_linear([224, 59, 68, 255])),
            "green" => Some(rgba_u8_to_linear([62, 180, 96, 255])),
            "blue" => Some(rgba_u8_to_linear([52, 114, 214, 255])),
            "yellow" => Some(rgba_u8_to_linear([246, 208, 68, 255])),
            "cyan" => Some(rgba_u8_to_linear([44, 224, 240, 255])),
            "magenta" => Some(rgba_u8_to_linear([232, 64, 152, 255])),
            "orange" => Some(rgba_u8_to_linear([244, 128, 48, 255])),
            "purple" => Some(rgba_u8_to_linear([128, 72, 178, 255])),
            "gold" => Some(rgba_u8_to_linear([242, 184, 75, 255])),
            "silver" => Some(rgba_u8_to_linear([192, 203, 220, 255])),
            "gray" | "grey" => Some(rgba_u8_to_linear([128, 134, 148, 255])),
            _ => None,
        };
        named.ok_or_else(|| ArtError::InvalidColor(input.to_string()))
    }
}
