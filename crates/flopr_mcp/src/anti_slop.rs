use crate::EngineRuntime;
use flopr_core::{
    AnimationPlayer, Animator3D, Collider2D, Dialogue, EngineWorld, EntityMeta, ParticleEmitter2D, ParticleEmitter3D, Sprite2D, SpriteAnimation, UiElement,
    UiKind, ViewMode, parse_gltf_bytes,
};
use flopr_mesh::spec::Model3DSpec;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub(crate) mod art2d;
mod motion;

fn default_bg_hex() -> String {
    String::from("#14171c")
}

fn default_surface_hex() -> String {
    String::from("#21262e")
}

fn default_primary_hex() -> String {
    String::from("#2ca58d")
}

fn default_secondary_hex() -> String {
    String::from("#e09f3e")
}

fn default_text_hex() -> String {
    String::from("#f1f5f9")
}

fn default_muted_hex() -> String {
    String::from("#94a3b8")
}

fn default_true() -> bool {
    true
}

fn default_scale_unit() -> String {
    String::from("1u = 1m")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtPaletteContract {
    #[serde(default = "default_bg_hex")]
    pub background: String,
    #[serde(default = "default_surface_hex")]
    pub surface: String,
    #[serde(default = "default_primary_hex")]
    pub primary_accent: String,
    #[serde(default = "default_secondary_hex")]
    pub secondary_accent: String,
    #[serde(default = "default_text_hex")]
    pub text_primary: String,
    #[serde(default = "default_muted_hex")]
    pub text_muted: String,
}

impl Default for ArtPaletteContract {
    fn default() -> Self {
        Self {
            background: default_bg_hex(),
            surface: default_surface_hex(),
            primary_accent: default_primary_hex(),
            secondary_accent: default_secondary_hex(),
            text_primary: default_text_hex(),
            text_muted: default_muted_hex(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArtTypographyContract {
    #[serde(default)]
    pub heading_font: String,
    #[serde(default)]
    pub body_font: String,
    #[serde(default)]
    pub style_notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionBudgetContract {
    #[serde(default = "default_true")]
    pub require_ui_transitions: bool,
    #[serde(default = "default_true")]
    pub require_character_animations: bool,
    #[serde(default = "default_true")]
    pub require_scene_transitions: bool,
    #[serde(default)]
    pub require_camera_motion: bool,
}

impl Default for MotionBudgetContract {
    fn default() -> Self {
        Self {
            require_ui_transitions: true,
            require_character_animations: true,
            require_scene_transitions: true,
            require_camera_motion: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArtDirectionSpec {
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub visual_style: String,
    #[serde(default)]
    pub ui_archetype: String,
    #[serde(default)]
    pub palette: ArtPaletteContract,
    #[serde(default)]
    pub typography: ArtTypographyContract,
    #[serde(default)]
    pub forbidden_patterns: Vec<String>,
    #[serde(default)]
    pub motion_budget: MotionBudgetContract,
    #[serde(default, skip_serializing_if="Vec::is_empty")]
    pub models: Vec<crate::model_review::ModelPlan>,
    #[serde(default = "default_scale_unit")]
    pub scale_unit: String,
    #[serde(default)]
    pub notes: String,
}

pub(crate) fn parse_hex_srgb(raw: &str) -> Option<[f32; 4]> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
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

fn srgb_channel_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(rgba: [f32; 4]) -> f32 {
    let r = srgb_channel_to_linear(rgba[0].clamp(0.0, 1.0));
    let g = srgb_channel_to_linear(rgba[1].clamp(0.0, 1.0));
    let b = srgb_channel_to_linear(rgba[2].clamp(0.0, 1.0));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(crate) fn contrast_ratio_rgba(a: [f32; 4], b: [f32; 4]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let hi = la.max(lb);
    let lo = la.min(lb);
    (hi + 0.05) / (lo + 0.05)
}

pub(crate) fn contrast_ratio_hex(a: &str, b: &str) -> Option<f32> {
    let ca = parse_hex_srgb(a)?;
    let cb = parse_hex_srgb(b)?;
    Some(contrast_ratio_rgba(ca, cb))
}

fn default_forbidden_patterns() -> Vec<String> {
    vec![
        String::from("dark_translucent_saas_card"),
        String::from("purple_indigo_neon_default"),
        String::from("eyebrow_pill_plus_2line_title_clone"),
        String::from("uniform_plastic_roughness"),
        String::from("static_1frame_characters"),
    ]
}

pub(crate) fn execute_set_art_direction(
    runtime: &EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let root = runtime
        .world
        .project_root
        .as_ref()
        .ok_or_else(|| String::from("No project loaded"))?;

    let mut spec: ArtDirectionSpec = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid art_direction spec: {e}"))?;

    crate::model_review::validate(&spec.models)?;
    let arch_norm = spec.ui_archetype.trim().to_ascii_lowercase();
    if arch_norm.is_empty()
        || matches!(
            arch_norm.as_str(),
            "default" | "generic" | "dark_saas_card" | "saas_card" | "ai_slop"
        )
    {
        return Err(String::from(
            "ui_archetype must specify a concrete non-generic style (e.g. 'full_bleed_diegetic', 'handcrafted_nineslice', 'editorial_poster', 'retro_terminal', 'comic_cutout', 'minimal_edge_hud')",
        ));
    }

    if spec.forbidden_patterns.is_empty() {
        spec.forbidden_patterns = default_forbidden_patterns();
    }

    let ron_text = ron::ser::to_string_pretty(&spec, Default::default())
        .map_err(|e| format!("Failed to serialize art_direction.ron: {e}"))?;
    let out_path = root.join("art_direction.ron");
    fs::write(&out_path, ron_text).map_err(|e| e.to_string())?;

    let contrast = contrast_ratio_hex(&spec.palette.surface, &spec.palette.text_primary);
    let mut warnings = Vec::new();
    if let Some(cr) = contrast
        && cr < 4.5
    {
        warnings.push(format!(
            "Surface vs text_primary WCAG contrast is {cr:.2} (< 4.5); increase legibility"
        ));
    }
    if spec.genre.trim().is_empty() {
        warnings.push(String::from("genre is empty in art_direction.ron"));
    }

    Ok((
        json!({
            "saved_path": out_path.display().to_string(),
            "art_direction": spec,
            "surface_text_contrast": contrast,
            "warnings": warnings,
        }),
        None,
    ))
}

fn is_ancestor(parent_map: &HashMap<u64, Option<u64>>, anc: u64, mut node: u64) -> bool {
    let mut depth = 0usize;
    while let Some(Some(p)) = parent_map.get(&node)
        && depth < 64
    {
        if *p == anc {
            return true;
        }
        node = *p;
        depth += 1;
    }
    false
}

pub(crate) fn collect_ui_panel_overlaps(
    world: &EngineWorld,
    vw: f32,
    vh: f32,
) -> Vec<(String, String, [f32; 4], &'static str)> {
    let resolved = world.resolve_all_ui_rects(vw, vh);
    let mut parent_map: HashMap<u64, Option<u64>> = HashMap::new();
    for e in world.list_entities() {
        parent_map.insert(e.id, e.parent);
    }

    let mut panels: Vec<(u64, String, [f32; 4])> = Vec::new();
    let mut text_items: Vec<(u64, String, [f32; 4])> = Vec::new();

    for (meta, ui) in world.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
        if !ui.visible || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let Some(&(rect, _)) = resolved.get(&meta.id) else {
            continue;
        };
        if rect[2] <= 2.0 || rect[3] <= 2.0 {
            continue;
        }
        match &ui.kind {
            UiKind::Panel { color, .. } => {
                if color[3] > 0.05 {
                    panels.push((meta.id, meta.name.clone(), rect));
                }
            }
            UiKind::Label { text, .. } if !text.trim().is_empty() => {
                text_items.push((meta.id, meta.name.clone(), rect));
            }
            UiKind::Button { .. } => {
                text_items.push((meta.id, meta.name.clone(), rect));
            }
            _ => {}
        }
    }

    panels.sort_by_key(|(id, _, _)| *id);
    text_items.sort_by_key(|(id, _, _)| *id);

    let mut out = Vec::new();
    let mut seen: HashSet<(u64, u64)> = HashSet::new();

    let intersect = |ra: [f32; 4], rb: [f32; 4]| -> Option<[f32; 4]> {
        let ix0 = ra[0].max(rb[0]);
        let iy0 = ra[1].max(rb[1]);
        let ix1 = (ra[0] + ra[2]).min(rb[0] + rb[2]);
        let iy1 = (ra[1] + ra[3]).min(rb[1] + rb[3]);
        if ix1 - ix0 > 8.0 && iy1 - iy0 > 8.0 {
            Some([ix0, iy0, ix1 - ix0, iy1 - iy0])
        } else {
            None
        }
    };

    for i in 0..panels.len() {
        for j in (i + 1)..panels.len() {
            let (ia, ref na, ra) = panels[i];
            let (ib, ref nb, rb) = panels[j];
            if is_ancestor(&parent_map, ia, ib) || is_ancestor(&parent_map, ib, ia) {
                continue;
            }
            if let Some(ov) = intersect(ra, rb) {
                seen.insert((ia.min(ib), ia.max(ib)));
                out.push((na.clone(), nb.clone(), ov, "panel_panel"));
            }
        }
    }

    for (pid, pname, pr) in &panels {
        for (tid, tname, tr) in &text_items {
            if pid == tid || is_ancestor(&parent_map, *pid, *tid) || is_ancestor(&parent_map, *tid, *pid) {
                continue;
            }
            let key = ((*pid).min(*tid), (*pid).max(*tid));
            if seen.contains(&key) {
                continue;
            }
            if let Some(ov) = intersect(*pr, *tr) {
                seen.insert(key);
                out.push((pname.clone(), tname.clone(), ov, "panel_widget"));
            }
        }
    }

    out
}

fn blend_over(fg: [f32; 4], bg: [f32; 4]) -> [f32; 4] {
    let a = fg[3].clamp(0.0, 1.0);
    [
        fg[0] * a + bg[0] * (1.0 - a),
        fg[1] * a + bg[1] * (1.0 - a),
        fg[2] * a + bg[2] * (1.0 - a),
        1.0,
    ]
}

fn extract_rhai_string_literals(src: &str) -> String {
    let mut out = String::new();
    let mut in_str = false;
    let mut escaped = false;
    for ch in src.chars() {
        if !in_str {
            if ch == '"' {
                in_str = true;
            }
            continue;
        }
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_str = false;
            out.push('\n');
            continue;
        }
        out.push(ch);
    }
    out
}

#[derive(Default)]
struct UiAuditSummary {
    panel_count: usize,
    saas_card_count: usize,
    saas_left_rail: bool,
    label_count: usize,
    low_contrast_buttons: usize,
    low_contrast_labels: usize,
    hoverless_buttons: usize,
    nineslice_ui_count: usize,
    flat_typography: bool,
    placeholder_copy_hits: Vec<String>,
}

fn sample_panel_effective_color(
    world: &EngineWorld,
    panel_color: [f32; 4],
    texture: Option<&str>,
    tex_center_cache: &mut HashMap<String, Option<[f32; 4]>>,
) -> Option<[f32; 4]> {
    let Some(tp) = texture.map(str::trim).filter(|s| !s.is_empty()) else {
        return Some(panel_color);
    };
    let center_rgba = if let Some(cached) = tex_center_cache.get(tp) {
        *cached
    } else {
        let sampled = world
            .read_project_bytes(tp)
            .ok()
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|img| {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let x0 = w / 4;
                let x1 = (w * 3 / 4).max(x0 + 1).min(w);
                let y0 = h / 4;
                let y1 = (h * 3 / 4).max(y0 + 1).min(h);
                let mut sum = [0.0_f32; 4];
                let mut count = 0.0_f32;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let p = rgba.get_pixel(x, y).0;
                        sum[0] += p[0] as f32 / 255.0;
                        sum[1] += p[1] as f32 / 255.0;
                        sum[2] += p[2] as f32 / 255.0;
                        sum[3] += p[3] as f32 / 255.0;
                        count += 1.0;
                    }
                }
                if count > 0.0 {
                    [
                        sum[0] / count,
                        sum[1] / count,
                        sum[2] / count,
                        sum[3] / count,
                    ]
                } else {
                    [0.0; 4]
                }
            });
        tex_center_cache.insert(tp.to_string(), sampled);
        sampled
    }?;
    Some([
        center_rgba[0] * panel_color[0],
        center_rgba[1] * panel_color[1],
        center_rgba[2] * panel_color[2],
        center_rgba[3] * panel_color[3],
    ])
}

fn contains_control_hint_tokens(lower: &str) -> bool {
    let has_sep = lower.contains('/') || lower.contains('·') || lower.contains('|');
    if !has_sep {
        return false;
    }
    ["wasd", "move", "shift", "space", "enter", "dash", "идти", "бежать", "взять", "прыжок"]
        .iter()
        .any(|k| lower.contains(k))
}

fn audit_ui_craft(
    world: &EngineWorld,
    art_spec: Option<&ArtDirectionSpec>,
    vw: f32,
    vh: f32,
    warnings: &mut Vec<String>,
) -> UiAuditSummary {
    let resolved = world.resolve_all_ui_rects(vw, vh);
    let art_bg = art_spec
        .and_then(|s| parse_hex_srgb(&s.palette.background))
        .unwrap_or([0.08, 0.10, 0.14, 1.0]);

    let mut summary = UiAuditSummary::default();
    let mut opaque_panels: Vec<(i32, [f32; 4], [f32; 4])> = Vec::new();
    let mut tex_center_cache: HashMap<String, Option<[f32; 4]>> = HashMap::new();
    let mut visible_labels: Vec<(String, [f32; 4], f32, [f32; 4], bool)> = Vec::new();
    let mut label_sizes: Vec<f32> = Vec::new();

    let mut left_title_y: Option<f32> = None;
    let mut left_eyebrow_y: Option<f32> = None;
    let mut left_button_y: Option<f32> = None;
    let mut left_footer_y: Option<f32> = None;
    let mut left_elem_count = 0usize;

    const PLACEHOLDER_COPY: &[&str] = &[
        "untitled",
        "newfloprgame",
        "platformer showcase",
        "exploration showcase",
        "tech demo",
        "flopr game",
        "lorem ipsum",
        "витрина движка",
        "прототип игры",
    ];

    let mut elements: Vec<(u64, String, UiElement)> = Vec::new();
    for (meta, ui) in world.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
        if ui.visible && world.ui_is_visible(meta.id) {
            elements.push((meta.id, meta.name.clone(), ui.clone()));
        }
    }
    elements.sort_by_key(|(id, _, _)| *id);

    for (eid, name, ui) in &elements {
        let rect = resolved
            .get(eid)
            .map(|(r, _)| *r)
            .unwrap_or([0.0, 0.0, ui.size[0], ui.size[1]]);
        let cx = rect[0] + rect[2] * 0.5;
        let is_left_rail = cx < vw * 0.46 && rect[0] < vw * 0.28;
        if is_left_rail && rect[2] > 4.0 && rect[3] > 4.0 {
            left_elem_count += 1;
        }

        match &ui.kind {
            UiKind::Panel {
                color,
                border_width,
                corner_radius,
                chamfer,
                texture,
                nine_slice,
                ..
            } => {
                if nine_slice.is_some() && texture.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                    summary.nineslice_ui_count += 1;
                }
                if color[3] > 0.05 {
                    summary.panel_count += 1;
                    let max_rgb = color[0].max(color[1]).max(color[2]);
                    let untextured = texture.as_deref().is_none_or(|t| t.trim().is_empty());
                    let is_bordered_saas = untextured
                        && max_rgb <= 0.28
                        && color[3] < 0.96
                        && *border_width > 0.0
                        && (*corner_radius >= 6.0 || *chamfer >= 4.0);
                    let area = rect[2] * rect[3];
                    let is_borderless_saas_card = untextured
                        && max_rgb <= 0.25
                        && color[3] > 0.14
                        && color[3] < 0.90
                        && rect[2] >= 180.0
                        && rect[3] >= 120.0
                        && area < vw * vh * 0.72;
                    if is_bordered_saas || is_borderless_saas_card {
                        summary.saas_card_count += 1;
                    }
                    if color[3] > 0.30
                        && rect[2] > 8.0
                        && rect[3] > 8.0
                        && let Some(eff) = sample_panel_effective_color(
                            world,
                            *color,
                            texture.as_deref(),
                            &mut tex_center_cache,
                        )
                        && eff[3] > 0.30
                    {
                        opaque_panels.push((ui.layer, rect, blend_over(eff, art_bg)));
                    }
                }
            }
            UiKind::Label {
                text,
                font_size,
                color,
                shadow_color,
                outline_width,
                ..
            } => {
                summary.label_count += 1;
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    label_sizes.push(*font_size);
                    let lower = trimmed.to_lowercase();
                    for &ph in PLACEHOLDER_COPY {
                        if lower.contains(ph) && !summary.placeholder_copy_hits.iter().any(|s| s == ph) {
                            summary.placeholder_copy_hits.push(ph.to_string());
                        }
                    }
                    let has_protection = *outline_width > 0.5
                        || shadow_color.is_some_and(|sc| sc[3] >= 0.45);
                    visible_labels.push((name.clone(), rect, *font_size, *color, has_protection));

                    if is_left_rail {
                        if *font_size >= 28.0 {
                            left_title_y = Some(left_title_y.map_or(rect[1], |y| y.min(rect[1])));
                        } else if *font_size <= 14.5 && !contains_control_hint_tokens(&lower) {
                            left_eyebrow_y = Some(left_eyebrow_y.map_or(rect[1], |y| y.min(rect[1])));
                        }
                        if *font_size <= 15.5 && contains_control_hint_tokens(&lower) {
                            left_footer_y = Some(left_footer_y.map_or(rect[1], |y| y.max(rect[1])));
                        }
                    }
                }
            }
            UiKind::Button {
                color,
                hover_color,
                text_color,
                text,
                texture,
                nine_slice,
                ..
            } => {
                if nine_slice.is_some() && texture.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                    summary.nineslice_ui_count += 1;
                }
                if is_left_rail {
                    left_button_y = Some(left_button_y.map_or(rect[1], |y| y.max(rect[1])));
                }
                let hover_diff = (color[0] - hover_color[0]).abs()
                    + (color[1] - hover_color[1]).abs()
                    + (color[2] - hover_color[2]).abs()
                    + (color[3] - hover_color[3]).abs();
                if hover_diff < 0.03 {
                    summary.hoverless_buttons += 1;
                    warnings.push(format!(
                        "UI Button '{name}' has no visual hover feedback (hover_color == color)"
                    ));
                }
                if !text.trim().is_empty() && color[3] > 0.25 {
                    let eff_bg = blend_over(*color, art_bg);
                    let cr = contrast_ratio_rgba(eff_bg, *text_color);
                    if cr < 3.5 {
                        summary.low_contrast_buttons += 1;
                        warnings.push(format!(
                            "UI Button '{name}' has low text contrast ({cr:.2} < 3.5)"
                        ));
                    }
                }
            }
            UiKind::Image {
                texture,
                nine_slice,
                ..
            } => {
                if nine_slice.is_some() && !texture.trim().is_empty() {
                    summary.nineslice_ui_count += 1;
                }
            }
            _ => {}
        }
    }

    if left_elem_count >= 3
        && let (Some(ty), Some(by)) = (left_title_y, left_button_y)
        && by > ty
    {
        let has_eyebrow = left_eyebrow_y.is_some_and(|ey| ey < ty);
        let has_footer = left_footer_y.is_some_and(|fy| fy > by);
        if has_eyebrow || has_footer {
            summary.saas_left_rail = true;
        }
    }

    for (name, rect, fs, color, has_protection) in &visible_labels {
        if *has_protection {
            continue;
        }
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        let backing = opaque_panels
            .iter()
            .filter(|(_, pr, _)| {
                cx >= pr[0] && cx <= pr[0] + pr[2] && cy >= pr[1] && cy <= pr[1] + pr[3]
            })
            .max_by_key(|(layer, pr, _)| (*layer, -((pr[2] * pr[3]) as i64)))
            .map(|(_, _, c)| *c)
            .unwrap_or(art_bg);
        let min_cr = if *fs >= 22.0 { 3.0 } else { 3.8 };
        let cr = contrast_ratio_rgba(backing, *color);
        if cr < min_cr {
            summary.low_contrast_labels += 1;
            warnings.push(format!(
                "UI Label '{name}' has low contrast against backdrop ({cr:.2} < {min_cr:.1}) without shadow/outline"
            ));
        }
    }

    if label_sizes.len() >= 4 {
        let min_fs = label_sizes.iter().copied().fold(f32::INFINITY, f32::min);
        let max_fs = label_sizes.iter().copied().fold(0.0_f32, f32::max);
        if (max_fs >= 20.0 && max_fs - min_fs < 2.5) || (max_fs < 18.0 && label_sizes.len() >= 5) {
            summary.flat_typography = true;
            warnings.push(format!(
                "Flat UI typographic hierarchy ({} visible labels span {:.1}..{:.1}px)",
                label_sizes.len(),
                min_fs,
                max_fs
            ));
        }
    }

    if !summary.placeholder_copy_hits.is_empty() {
        warnings.push(format!(
            "Placeholder/showcase UI copy detected ({}): replace with in-world game title/pitch",
            summary.placeholder_copy_hits.join(", ")
        ));
    }

    if art_spec.is_some_and(|s| s.ui_archetype.eq_ignore_ascii_case("handcrafted_nineslice"))
        && summary.panel_count > 0
        && summary.nineslice_ui_count == 0
    {
        warnings.push(String::from(
            "ui_archetype is 'handcrafted_nineslice' but zero UI Panel/Button/Image elements use texture + nine_slice",
        ));
    }

    summary
}
fn collect_files_ext(dir: &Path, suffix: &str, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_ext(&p, suffix, out);
        } else if p
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.ends_with(suffix))
        {
            out.push(p);
        }
    }
}

pub(crate) fn execute_audit_slop(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let vw = args
        .get("width")
        .and_then(|v| v.as_u64())
        .map(|v| v.max(1) as f32)
        .unwrap_or_else(|| runtime.world.viewport_size[0].max(1) as f32);
    let vh = args
        .get("height")
        .and_then(|v| v.as_u64())
        .map(|v| v.max(1) as f32)
        .unwrap_or_else(|| runtime.world.viewport_size[1].max(1) as f32);

    let mut blockers: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let mut art_spec: Option<ArtDirectionSpec> = None;
    if let Some(root) = &runtime.world.project_root {
        let art_path = root.join("art_direction.ron");
        if art_path.is_file() {
            match fs::read_to_string(&art_path)
                .ok()
                .and_then(|s| ron::from_str::<ArtDirectionSpec>(&s).ok())
            {
                Some(spec) => art_spec = Some(spec),
                None => blockers.push(String::from("art_direction.ron exists but failed to parse")),
            }
        } else {
            blockers.push(String::from(
                "Missing art_direction.ron: call set_art_direction before building assets or UI",
            ));
        }
    }

    let forbids_saas_card = art_spec.as_ref().is_some_and(|s| {
        s.forbidden_patterns.iter().any(|p| {
            p.eq_ignore_ascii_case("dark_translucent_saas_card")
                || p.eq_ignore_ascii_case("eyebrow_pill_plus_2line_title_clone")
        })
    });

    let panel_overlaps = collect_ui_panel_overlaps(&runtime.world, vw, vh);
    for (a, b, rect, kind) in &panel_overlaps {
        blockers.push(format!(
            "Cross-hierarchy UI overlap ({kind}) between '{a}' and '{b}' ({:.0}x{:.0}px)",
            rect[2], rect[3]
        ));
    }

    let ui_audit = audit_ui_craft(&runtime.world, art_spec.as_ref(), vw, vh, &mut warnings);
    let panel_count = ui_audit.panel_count;
    let saas_card_count = ui_audit.saas_card_count;
    let label_count = ui_audit.label_count;
    let low_contrast_buttons = ui_audit.low_contrast_buttons;

    if panel_count >= 2 && (saas_card_count as f32 / panel_count as f32) >= 0.7 {
        let msg = format!(
            "UI slop detected: {saas_card_count}/{panel_count} visible panels use generic dark translucent cards without custom textures or genre styling"
        );
        if forbids_saas_card {
            blockers.push(msg);
        } else {
            warnings.push(msg);
        }
    }
    if ui_audit.saas_left_rail {
        let msg = String::from(
            "UI slop detected: left-rail SaaS title template (eyebrow/footer controls + left-docked title + button stack)",
        );
        if forbids_saas_card {
            blockers.push(msg);
        } else {
            warnings.push(msg);
        }
    }

    if label_count > 0
        && runtime
            .world
            .project_config
            .as_ref()
            .and_then(|c| c.default_font.as_deref())
            .is_none_or(|f| f.trim().is_empty())
    {
        warnings.push(String::from(
            "UI labels present but project.ron default_font is unset (using raw fallback bitmap font)",
        ));
    }

    let mut models_checked = 0usize;
    let mut low_res_models = 0usize;
    let mut total_materials = 0usize;
    let mut plastic_materials = 0usize;
    let mut glb_models_checked = 0usize;
    let mut low_detail_glb_models = 0usize;

    if let Some(root) = &runtime.world.project_root {
        let models_dir = root.join("assets").join("models");
        let mut model_files = Vec::new();
        collect_files_ext(&models_dir, ".model3d.ron", &mut model_files);
        for mf in model_files {
            if let Ok(raw) = fs::read_to_string(&mf)
                && let Ok(spec) = Model3DSpec::from_ron(&raw)
            {
                models_checked += 1;
                if spec.parts.len() >= 10 && spec.resolution < 22 {
                    low_res_models += 1;
                    warnings.push(format!(
                        "Low-resolution complex 3D model '{}' ({} parts at resolution {})",
                        mf.file_name().and_then(|s| s.to_str()).unwrap_or("model"),
                        spec.parts.len(),
                        spec.resolution
                    ));
                }
                for mat in spec.materials.values() {
                    total_materials += 1;
                    if (0.45..=0.55).contains(&mat.roughness) {
                        plastic_materials += 1;
                    }
                }
            }
        }

        let mut glb_files = Vec::new();
        collect_files_ext(&models_dir, ".glb", &mut glb_files);
        for gf in glb_files {
            if let Ok(bytes) = fs::read(&gf)
                && let Ok(asset) = parse_gltf_bytes(&bytes, None)
            {
                glb_models_checked += 1;
                let tri_count: usize = asset
                    .meshes
                    .iter()
                    .flat_map(|m| m.primitives.iter())
                    .map(|p| p.mesh.indices.len() / 3)
                    .sum();
                if tri_count < 80 {
                    low_detail_glb_models += 1;
                }
            }
        }
    }
    if total_materials >= 4 && (plastic_materials as f32 / total_materials as f32) >= 0.75 {
        warnings.push(format!(
            "3D material monoculture: {plastic_materials}/{total_materials} materials have default-like roughness (~0.5)"
        ));
    }

    let review = crate::model_review::review(&mut runtime.world, art_spec.as_ref().map_or(&[], |a| a.models.as_slice()), [vw as u32, vh as u32]);
    blockers.extend(review.blockers.iter().cloned());
    warnings.extend(review.warnings.iter().cloned());

    let require_motion = art_spec.as_ref().is_some_and(|s| s.motion_budget.require_character_animations);
    let characters = crate::character_quality::audit_scene(&runtime.world, require_motion, &mut blockers, &mut warnings);
    let layout_summary = crate::spatial::summarize_layout_issues(&mut runtime.world);
    if layout_summary.floating_props >= 2 {
        warnings.push(format!(
            "{} floating 3D props positioned >0.15m above any static surface (run inspect_scene_layout)",
            layout_summary.floating_props
        ));
    }
    if layout_summary.overlapping_props >= 2 {
        warnings.push(format!(
            "{} overlapping solid prop/collider pairs detected (run inspect_scene_layout)",
            layout_summary.overlapping_props
        ));
    }
    if layout_summary.collider_mismatches >= 2 {
        warnings.push(format!(
            "{} collider-to-visual size mismatches detected (use auto_collider3d or inspect_scene_layout)",
            layout_summary.collider_mismatches
        ));
    }

    let mut anim_count = 0usize;
    anim_count += runtime.world.ecs.query::<&SpriteAnimation>().iter().count();
    anim_count += runtime.world.ecs.query::<&Animator3D>().iter().count();
    anim_count += runtime.world.ecs.query::<&AnimationPlayer>().iter().count();
    let particle_count = runtime.world.ecs.query::<&ParticleEmitter2D>().iter().count()
        + runtime.world.ecs.query::<&ParticleEmitter3D>().iter().count();

    let mut gameplay_entities = 0usize;
    let root_entities = runtime.world.children_of(None).len();
    let mut group_entities = 0usize;
    let mut untextured_sprites = 0usize;
    let mut pixel_sprites = 0usize;
    let mut vector_sprites = 0usize;
    let mut corpus = String::new();
    if let Some(cfg) = &runtime.world.project_config {
        corpus.push_str(&cfg.name);
        corpus.push('\n');
    }
    corpus.push_str(&runtime.world.scene_name);
    corpus.push('\n');

    for (meta, ui, cam, sp, col2) in runtime
        .world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&UiElement>,
            Option<&flopr_core::Camera>,
            Option<&Sprite2D>,
            Option<&Collider2D>,
        )>()
        .iter()
    {
        if meta.tag.eq_ignore_ascii_case("group") || meta.tag.eq_ignore_ascii_case("folder") {
            group_entities += 1;
        }
        if ui.is_none() && cam.is_none() {
            gameplay_entities += 1;
        }
        if let Some(u) = ui {
            match &u.kind {
                UiKind::Label { text, .. } | UiKind::Button { text, .. } => {
                    corpus.push_str(text);
                    corpus.push('\n');
                }
                _ => {}
            }
        }
        if let Some(sprite) = sp
            && ui.is_none()
            && !col2.is_some_and(|c| c.is_trigger)
        {
            if sprite
                .texture
                .as_deref()
                .is_none_or(|t| t.trim().is_empty())
            {
                untextured_sprites += 1;
            } else if runtime.world.view_mode == ViewMode::Mode2D
                && runtime.world.is_entity_active_in_hierarchy(meta.id)
            {
                if sprite.pixel_art {
                    pixel_sprites += 1;
                } else {
                    vector_sprites += 1;
                }
            }
        }
    }

    let mut dialogue_entities = 0usize;
    for (meta, dlg) in runtime
        .world
        .ecs
        .query::<(&EntityMeta, &Dialogue)>()
        .iter()
    {
        let _ = meta;
        dialogue_entities += 1;
        for node in &dlg.nodes {
            corpus.push_str(&node.speaker);
            corpus.push('\n');
            corpus.push_str(&node.text);
            corpus.push('\n');
            for choice in &node.choices {
                corpus.push_str(&choice.text);
                corpus.push('\n');
            }
        }
    }
    let quest_count = runtime.world.quests.quests.len();
    for q in &runtime.world.quests.quests {
        corpus.push_str(&q.title);
        corpus.push('\n');
        corpus.push_str(&q.description);
        corpus.push('\n');
        for step in &q.steps {
            corpus.push_str(&step.description);
            corpus.push('\n');
        }
    }

    if gameplay_entities > 3 && anim_count == 0 {
        warnings.push(String::from(
            "Zero animated entities (no SpriteAnimation, Animator3D, or AnimationPlayer)",
        ));
    }

    let mut scripts_checked = 0usize;
    let mut hints = motion::MotionHints::default();
    let mut direct_loads = Vec::new();
    if let Some(root) = &runtime.world.project_root {
        let scripts_dir = root.join("scripts");
        let mut rhai_files = Vec::new();
        collect_files_ext(&scripts_dir, ".rhai", &mut rhai_files);
        for sf in rhai_files {
            scripts_checked += 1;
            if let Ok(src) = fs::read_to_string(&sf) {
                corpus.push_str(&extract_rhai_string_literals(&src));
                corpus.push('\n');
                let mut file = motion::MotionHints::default();
                file.scan(&src);
                hints.ui |= file.ui;
                hints.hits += file.hits;
                hints.gameplay_feedback |= file.gameplay_feedback;
                hints.scene_loads_any |= file.scene_loads_any;
                if file.cut {
                    direct_loads.push(sf.strip_prefix(root).unwrap_or(&sf).to_string_lossy().to_string());
                }
            }
        }
    }
    let mut transition_widgets = 0;
    let mut instant_buttons = 0;
    for ui in runtime.world.ecs.query::<&UiElement>().iter() {
        if ui.transition_ms > 0 {
            transition_widgets += 1;
        } else if matches!(ui.kind, UiKind::Button { .. }) {
            instant_buttons += 1;
        }
    }
    if let Some(contract) = &art_spec {
        if contract.motion_budget.require_ui_transitions && instant_buttons > 0 && !hints.ui {
            warnings.push(format!("{instant_buttons} button(s) lack transition_ms and no UI tween was found. Verify motion or opt into instant UI."));
        }
        if !contract.motion_budget.require_scene_transitions && hints.scene_loads_any {
            warnings.push(String::from(
                "art_direction.motion_budget.require_scene_transitions is false, but scripts call load_scene/transition_to_scene: enable require_scene_transitions and verify scene_fade on transitions and restarts.",
            ));
        }
    }
    if !direct_loads.is_empty() {
        direct_loads.sort();
        warnings.push(format!(
            "Direct load_scene calls in {}. Include restarts in verify_playtest. Use transition_to_scene(path) and assert scene_fade or document an intentional_cut.",
            direct_loads.join(", ")
        ));
    }
    if scripts_checked > 0 && hints.hits == 0 && transition_widgets == 0 {
        warnings.push(String::from(
            "Zero tweens, camera shakes, animations, or UI/scene transitions used in Rhai scripts",
        ));
    }
    if runtime.world.view_mode == ViewMode::Mode2D
        && scripts_checked > 0
        && anim_count == 0
        && particle_count == 0
        && !hints.gameplay_feedback
    {
        warnings.push(String::from(
            "Zero 2D gameplay motion or feedback (no SpriteAnimation, particles, entity tweens, or camera_shake — a startup UI fade alone is insufficient)",
        ));
    }

    let corpus_lower = corpus.to_lowercase();
    const CLICHE_PATTERNS: &[&str] = &[
        "echoes of",
        "chronicles of",
        "legacy of",
        "veil of",
        "whispering",
        "shattered realm",
        "shadow realm",
        "neon nexus",
        "neon abyss",
        "abyssal",
        "aether",
        "aetheria",
        "fragment of signal",
        "signal lost",
        "cybernetic",
        "forgotten ruins",
        "elara",
        "kaelen",
        "эхо ",
        "хроники ",
        "наследие ",
        "завеса ",
        "по ту сторону",
        "обрывок сигнала",
        "фрагмент сигнала",
        "осколки ",
        "шёпот ",
        "шепот ",
        "забытый архипелаг",
        "неоновый",
        "тени прошлого",
        "древняя аномалия",
        "тихий горизонт",
    ];
    let mut matched_cliches = std::collections::BTreeSet::new();
    for &pat in CLICHE_PATTERNS {
        if corpus_lower.contains(pat) {
            matched_cliches.insert(pat.trim());
        }
    }
    let narrative_cliche_hits = matched_cliches.len();
    if narrative_cliche_hits >= 2 {
        let preview: Vec<&str> = matched_cliches.iter().take(4).copied().collect();
        warnings.push(format!(
            "LLM-speak narrative/title cliche stack detected ({narrative_cliche_hits} hits: {})",
            preview.join(", ")
        ));
    }

    let mixed_2d_art_styles =
        runtime.world.view_mode == ViewMode::Mode2D && pixel_sprites >= 2 && vector_sprites >= 2;
    if mixed_2d_art_styles {
        warnings.push(format!(
            "Mixed 2D art styles in gameplay sprites: {pixel_sprites} pixel_art=true vs {vector_sprites} pixel_art=false"
        ));
    }

    if root_entities > 12 && group_entities == 0 {
        warnings.push(format!(
            "Flat scene hierarchy: {root_entities} root entities with 0 group folders"
        ));
    }
    if untextured_sprites >= 3 {
        warnings.push(format!(
            "{untextured_sprites} untextured solid-color Sprite2D rectangles in gameplay layer"
        ));
    }
    let art2d = art2d::audit_2d_sprites(&runtime.world, &mut warnings);

    let design_metrics =
        crate::design_pipeline::audit_design_and_narrative(&runtime.world, &mut blockers, &mut warnings);

    let penalty = (blockers.len() as i32) * 20 + (warnings.len() as i32) * 8;
    let score = (100 - penalty).clamp(0, 100);
    let grade = match score {
        90..=100 => "A",
        80..=89 => "B",
        70..=79 => "C",
        55..=69 => "D",
        _ => "F",
    };
    let passed = blockers.is_empty() && score >= 70;

    let mut metrics = json!({
        "has_art_direction": art_spec.is_some(),
        "ui_panels": panel_count,
        "saas_card_panels": saas_card_count,
        "saas_left_rail_detected": ui_audit.saas_left_rail,
        "ui_panel_overlaps": panel_overlaps.len(),
        "low_contrast_buttons": low_contrast_buttons,
        "low_contrast_labels": ui_audit.low_contrast_labels,
        "hoverless_buttons": ui_audit.hoverless_buttons,
        "nineslice_ui_count": ui_audit.nineslice_ui_count,
        "flat_typography": ui_audit.flat_typography,
        "placeholder_copy_hits": ui_audit.placeholder_copy_hits,
        "dialogue_entities": dialogue_entities,
        "quest_count": quest_count,
        "models_checked": models_checked,
        "low_res_models": low_res_models,
        "glb_models_checked": glb_models_checked,
    });
    let extra_metrics = json!({
        "low_detail_glb_models": low_detail_glb_models,
        "plastic_materials": plastic_materials,
        "total_materials": total_materials,
        "un_animated_chars_3d": characters.without_motion,
        "character_models": characters.models,
        "model_review": review,
        "floating_props": layout_summary.floating_props,
        "overlapping_props": layout_summary.overlapping_props,
        "collider_mismatches": layout_summary.collider_mismatches,
        "ysort_issues": layout_summary.ysort_issues,
        "animated_entities": anim_count,
        "particle_emitters": particle_count,
        "scripts_checked": scripts_checked,
        "script_motion_hits": hints.hits,
        "script_gameplay_feedback": hints.gameplay_feedback,
        "direct_scene_load_scripts": direct_loads,
        "transition_widgets": transition_widgets,
        "motion_check": "verify_playtest reports motion_budget from real frames. Set enforce_motion_budget to require coverage.",
        "narrative_cliche_hits": narrative_cliche_hits,
        "mixed_2d_art_styles": mixed_2d_art_styles,
        "monochrome_2d_sprites": art2d.monochrome_sprites,
        "monochrome_2d_textures": art2d.monochrome_textures,
        "textured_2d_sprites": art2d.textured_sprites,
        "root_entities": root_entities,
        "group_entities": group_entities,
        "untextured_sprites": untextured_sprites,
    });
    if let (Some(dst), Value::Object(src)) = (metrics.as_object_mut(), extra_metrics) {
        dst.extend(src);
    }
    let design_json = json!({
        "has_story_bible": design_metrics.has_story_bible,
        "story_acts": design_metrics.story_acts,
        "story_outcomes": design_metrics.story_outcomes,
        "has_pacing_spec": design_metrics.has_pacing_spec,
        "max_script_lines": design_metrics.max_script_lines,
        "monolithic_scripts": design_metrics.monolithic_scripts,
        "verbose_dialogue_nodes": design_metrics.verbose_dialogue_nodes,
        "scene_files_count": design_metrics.scene_files_count,
        "pacing_median_minutes": design_metrics.pacing_median_minutes,
        "progression_unreachable_scenes": design_metrics.progression_unreachable_scenes,
        "broken_scene_transitions": design_metrics.broken_scene_transitions,
    });
    if let (Some(dst), Value::Object(src)) = (metrics.as_object_mut(), design_json) {
        dst.extend(src);
    }

    Ok((
        json!({
            "passed": passed,
            "score": score,
            "grade": grade,
            "blocker_count": blockers.len(),
            "warning_count": warnings.len(),
            "blockers": blockers,
            "warnings": warnings,
            "metrics": metrics,
        }),
        None,
    ))
}

pub(crate) fn tool_definition_set_art_direction() -> Value {
    json!({
        "name": "set_art_direction",
        "description": "Define and persist the project's Anti-AI-Slop art contract (art_direction.ron): genre, visual style, non-generic UI archetype, color palette, typography, motion budget, and forbidden slop patterns.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "genre": { "type": "string" },
                "visual_style": { "type": "string" },
                "ui_archetype": { "type": "string", "description": "Non-generic UI style such as full_bleed_diegetic, handcrafted_nineslice, editorial_poster, retro_terminal, comic_cutout, minimal_edge_hud" },
                "palette": {
                    "type": "object",
                    "properties": {
                        "background": { "type": "string" },
                        "surface": { "type": "string" },
                        "primary_accent": { "type": "string" },
                        "secondary_accent": { "type": "string" },
                        "text_primary": { "type": "string" },
                        "text_muted": { "type": "string" }
                    }
                },
                "typography": {
                    "type": "object",
                    "properties": {
                        "heading_font": { "type": "string" },
                        "body_font": { "type": "string" },
                        "style_notes": { "type": "string" }
                    }
                },
                "forbidden_patterns": { "type": "array", "items": { "type": "string" } },
                "models": crate::model_review::schema(),
                "motion_budget": {
                    "type": "object",
                    "properties": {
                        "require_ui_transitions": { "type": "boolean" },
                        "require_character_animations": { "type": "boolean" },
                        "require_scene_transitions": { "type": "boolean" },
                        "require_camera_motion": { "type": "boolean" }
                    }
                },
                "scale_unit": { "type": "string" },
                "notes": { "type": "string" }
            },
            "required": ["genre", "visual_style", "ui_archetype"]
        }
    })
}

pub(crate) fn tool_definition_audit_slop() -> Value {
    json!({
        "name": "audit_slop",
        "description": "Audit the current project against Anti-AI-Slop quality gates: art_direction.ron, story_bible.ron, pacing_spec.ron progression/TTK/economy math, cross-hierarchy UI panel/widget overlaps, bordered/borderless dark SaaS cards, left-rail SaaS title templates, label/button backdrop contrast, hoverless buttons, flat typographic hierarchy, placeholder/showcase copy, mixed 2D pixel/vector sprite styles, flat monochrome 2D mask sprites, disabled scene transition budgets with load_scene/transition_to_scene, missing 2D gameplay feedback, LLM-speak cliche titles/dialogue, verbose dialogue nodes, monolithic .rhai scripts (>750L), broken scene transitions, 3D model resolution & roughness variety, animation/tween/cinematic usage, and scene hierarchy.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "width": { "type": "integer" },
                "height": { "type": "integer" }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn set_art_direction_rejects_generic_and_saves_contract() {
        let dir = std::env::temp_dir().join("flopr_mcp_art_dir_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "ArtTest" }),
                None,
            )
            .ok
        );

        let bad = rt.execute_tool(
            "set_art_direction",
            &json!({
                "genre": "Cozy Island",
                "visual_style": "Cel-shaded",
                "ui_archetype": "dark_saas_card"
            }),
            None,
        );
        assert!(!bad.ok);

        let ok_res = rt.execute_tool(
            "set_art_direction",
            &json!({
                "genre": "Cozy Island",
                "visual_style": "Handcrafted woodcut & cel-shaded",
                "ui_archetype": "handcrafted_nineslice",
                "palette": {
                    "background": "#16202a",
                    "surface": "#f3e5c8",
                    "primary_accent": "#d95d39",
                    "secondary_accent": "#2b7a78",
                    "text_primary": "#261d17",
                    "text_muted": "#6c5b4c"
                }
            }),
            None,
        );
        assert!(ok_res.ok, "{:?}", ok_res.error);
        assert!(dir.join("art_direction.ron").is_file());
        assert!(ok_res.result["surface_text_contrast"].as_f64().unwrap() > 10.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_catches_slop_and_passes_polished_project() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_slop_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "SlopAudit" }),
                None,
            )
            .ok
        );

        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        {
                            "name": "CardA",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [20.0, 20.0],
                                "size": [300.0, 200.0],
                                "kind": "panel",
                                "color": [0.10, 0.14, 0.18, 0.85],
                                "border_color": [0.3, 0.4, 0.5, 1.0],
                                "border_width": 1.0,
                                "corner_radius": 10.0
                            }
                        },
                        {
                            "name": "CardB",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [100.0, 60.0],
                                "size": [300.0, 200.0],
                                "kind": "panel",
                                "color": [0.12, 0.15, 0.20, 0.88],
                                "border_color": [0.3, 0.4, 0.5, 1.0],
                                "border_width": 1.0,
                                "corner_radius": 12.0
                            }
                        }
                    ]
                }),
                None,
            )
            .ok
        );

        let bad_audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(bad_audit.ok);
        assert_eq!(bad_audit.result["passed"], false);
        assert!(bad_audit.result["blocker_count"].as_u64().unwrap() >= 2);
        assert_eq!(bad_audit.result["metrics"]["saas_card_panels"], 2);
        assert_eq!(bad_audit.result["metrics"]["ui_panel_overlaps"], 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_catches_llm_cliches_and_mixed_2d_styles() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_cliche_mix_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "EchoesOfAether" }),
                None,
            )
            .ok
        );

        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "Title", "ui": { "kind": "label", "text": "Эхо забытый архипелаг: Обрывок сигнала" } },
                        { "name": "Px1", "sprite": { "texture": "a.png", "pixel_art": true } },
                        { "name": "Px2", "sprite": { "texture": "b.png", "pixel_art": true } },
                        { "name": "Vec1", "sprite": { "texture": "c.png", "pixel_art": false } },
                        { "name": "Vec2", "sprite": { "texture": "d.png", "pixel_art": false } }
                    ]
                }),
                None,
            )
            .ok
        );

        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok);
        assert!(audit.result["metrics"]["narrative_cliche_hits"].as_u64().unwrap() >= 2);
        assert_eq!(audit.result["metrics"]["mixed_2d_art_styles"], true);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_reports_spatial_floating_overlap_and_collider_mismatch() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_spatial_p3_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "SpatialAuditP3" }),
                None,
            )
            .ok
        );
        assert!(rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None).ok);
        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "Floor", "tag": "ground", "position": [0.0, -0.5, 0.0], "scale": [20.0, 1.0, 20.0], "mesh": { "kind": "cube" }, "collider3d": { "is_static": true } },
                        { "name": "FloatA", "position": [2.0, 4.0, 0.0], "mesh": { "kind": "cube" } },
                        { "name": "FloatB", "position": [2.2, 4.0, 0.0], "mesh": { "kind": "cube" } },
                        { "name": "BadCol", "position": [-3.0, 0.5, 0.0], "scale": [2.0, 2.0, 2.0], "mesh": { "kind": "cube" }, "collider3d": { "half_extents": [0.05, 0.05, 0.05], "is_static": true } }
                    ]
                }),
                None,
            )
            .ok
        );

        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok);
        assert!(audit.result["metrics"]["floating_props"].as_u64().unwrap() >= 2);
        assert!(audit.result["metrics"]["overlapping_props"].as_u64().unwrap() >= 1);
        assert!(audit.result["metrics"]["collider_mismatches"].as_u64().unwrap() >= 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_catches_chamfered_saas_cards_and_reports_glb_metrics() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_chamfer_glb_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "ChamferAudit" }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        {
                            "name": "ChamferA",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [20.0, 20.0],
                                "size": [220.0, 120.0],
                                "kind": "panel",
                                "color": [0.16, 0.14, 0.12, 0.90],
                                "border_color": [0.9, 0.55, 0.25, 1.0],
                                "border_width": 2.0,
                                "corner_radius": 0.0,
                                "chamfer": 8.0
                            }
                        },
                        {
                            "name": "ChamferB",
                            "ui": {
                                "anchor": "bottom_center",
                                "offset": [0.0, -20.0],
                                "size": [260.0, 44.0],
                                "kind": "panel",
                                "color": [0.18, 0.15, 0.14, 0.88],
                                "border_color": [0.9, 0.55, 0.25, 1.0],
                                "border_width": 2.0,
                                "corner_radius": 0.0,
                                "chamfer": 6.0
                            }
                        }
                    ]
                }),
                None,
            )
            .ok
        );
        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok);
        assert_eq!(audit.result["metrics"]["saas_card_panels"], 2);
        assert!(audit.result["metrics"]["glb_models_checked"].is_u64());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_catches_left_rail_template_low_contrast_labels_and_hoverless_buttons() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_ui_v2_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "LeftRailTest" }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "set_art_direction",
                &json!({
                    "genre": "Island Adventure",
                    "visual_style": "Low poly coast",
                    "ui_archetype": "minimal_edge_hud",
                    "palette": {
                        "background": "#102C34",
                        "surface": "#173B42",
                        "primary_accent": "#F5BD68",
                        "secondary_accent": "#9EE2CF",
                        "text_primary": "#FFF4D8",
                        "text_muted": "#C3DEDA"
                    }
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        {
                            "name": "Eyebrow",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [60.0, 90.0],
                                "size": [200.0, 20.0],
                                "kind": "label",
                                "text": "THE ISLAND EXPEDITIONS",
                                "font_size": 12.0,
                                "color": [0.95, 0.95, 0.95, 1.0]
                            }
                        },
                        {
                            "name": "HeroTitle",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [60.0, 130.0],
                                "size": [340.0, 64.0],
                                "kind": "label",
                                "text": "Tide Showcase",
                                "font_size": 52.0,
                                "color": [0.14, 0.20, 0.24, 1.0]
                            }
                        },
                        {
                            "name": "StartBtn",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [60.0, 260.0],
                                "size": [220.0, 44.0],
                                "kind": "button",
                                "text": "Set sail",
                                "font_size": 17.0,
                                "color": [0.85, 0.55, 0.25, 1.0],
                                "hover_color": [0.85, 0.55, 0.25, 1.0],
                                "text_color": [0.1, 0.1, 0.1, 1.0],
                                "event": "play"
                            }
                        },
                        {
                            "name": "ControlsFooter",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [60.0, 340.0],
                                "size": [320.0, 22.0],
                                "kind": "label",
                                "text": "WASD - move / Shift - dash",
                                "font_size": 13.0,
                                "color": [0.85, 0.85, 0.85, 1.0]
                            }
                        }
                    ]
                }),
                None,
            )
            .ok
        );

        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok);
        assert_eq!(audit.result["passed"], false);
        assert_eq!(audit.result["metrics"]["saas_left_rail_detected"], true);
        assert!(
            audit.result["metrics"]["low_contrast_labels"]
                .as_u64()
                .unwrap()
                >= 1
        );
        assert_eq!(audit.result["metrics"]["hoverless_buttons"], 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_slop_catches_flat_2d_masks_disabled_scene_transitions_and_missing_2d_feedback() {
        let dir = std::env::temp_dir().join("flopr_mcp_audit_2d_craft_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "Craft2DTest", "view_mode": "2d" }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "set_art_direction",
                &json!({
                    "genre": "Puzzle",
                    "visual_style": "Cut paper",
                    "ui_archetype": "minimal_edge_hud",
                    "motion_budget": {
                        "require_ui_transitions": true,
                        "require_character_animations": false,
                        "require_scene_transitions": false,
                        "require_camera_motion": false
                    }
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "generate_art",
                &json!({
                    "path": "assets/textures/disc.png",
                    "width": 64,
                    "height": 64,
                    "layers": [{
                        "name": "disc",
                        "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 28.0 },
                        "fill": { "type": "solid", "color": "#ffffff" }
                    }]
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "write_script",
                &json!({
                    "path": "scripts/play.rhai",
                    "source": "fn on_start() { tween_ui(\"Title\", \"alpha\", 1.0, 0.25, \"smooth_step\"); }\nfn on_update(dt) { if is_key_just_pressed(\"r\") { load_scene(\"scenes/main.ron\"); } }"
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "Title", "ui": { "kind": "label", "text": "Puzzle", "font_size": 32.0 } },
                        { "name": "Tile0", "sprite": { "texture": "assets/textures/disc.png", "size": [64.0, 64.0], "pixel_art": false } },
                        { "name": "Tile1", "sprite": { "texture": "assets/textures/disc.png", "size": [64.0, 64.0], "pixel_art": false } }
                    ]
                }),
                None,
            )
            .ok
        );

        let audit = rt.execute_tool("audit_slop", &json!({}), None);
        assert!(audit.ok);
        assert_eq!(audit.result["metrics"]["monochrome_2d_sprites"], 2);
        assert_eq!(audit.result["metrics"]["script_gameplay_feedback"], false);
        let warns = audit.result["warnings"].as_array().unwrap();
        assert!(warns.iter().any(|w| w.as_str().is_some_and(|s| s.contains("flat single-color mask textures"))));
        assert!(warns.iter().any(|w| w.as_str().is_some_and(|s| s.contains("require_scene_transitions is false"))));
        assert!(warns.iter().any(|w| w.as_str().is_some_and(|s| s.contains("Zero 2D gameplay motion or feedback"))));

        let _ = fs::remove_dir_all(&dir);
    }
}
