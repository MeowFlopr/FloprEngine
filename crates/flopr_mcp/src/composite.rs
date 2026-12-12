use crate::anti_slop::{ArtDirectionSpec, contrast_ratio_rgba, parse_hex_srgb};
use crate::{
    EngineRuntime, apply_scene_settings_patch, apply_tilemap_ops, parse_view_mode,
    spawn_entity_from_value,
};
use flopr_core::{EngineWorld, SceneData, TileMap2D};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs;

#[derive(Clone, Debug)]
struct UiTheme {
    transition_ms: u16,
    ui_archetype: String,
    bg_color: [f32; 4],
    surface_color: [f32; 4],
    accent_color: [f32; 4],
    secondary_color: [f32; 4],
    text_color: [f32; 4],
    muted_color: [f32; 4],
    border_color: [f32; 4],
    button_color: [f32; 4],
    button_text_color: [f32; 4],
    corner_radius: f32,
    chamfer: f32,
    border_width: f32,
    font_size: f32,
    font: Option<String>,
    heading_font: Option<String>,
    texture: Option<String>,
    button_texture: Option<String>,
    pixel_art: bool,
    nine_slice: Option<Vec<f32>>,
    button_nine_slice: Option<Vec<f32>>,
    shadow_color: Option<[f32; 4]>,
    shadow_offset: [f32; 2],
    gradient_bottom_color: Option<[f32; 4]>,
    outline_color: Option<[f32; 4]>,
    outline_width: f32,
}

fn load_art_direction(world: &EngineWorld) -> Option<ArtDirectionSpec> {
    let root = world.project_root.as_ref()?;
    let text = fs::read_to_string(root.join("art_direction.ron")).ok()?;
    ron::from_str::<ArtDirectionSpec>(&text).ok()
}

fn parse_rgba_opt(val: Option<&Value>) -> Option<[f32; 4]> {
    let v = val?;
    if let Some(s) = v.as_str() {
        return parse_hex_srgb(s);
    }
    let arr = v.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    let r = arr[0].as_f64()? as f32;
    let g = arr[1].as_f64()? as f32;
    let b = arr[2].as_f64()? as f32;
    let a = arr.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
    Some([r, g, b, a])
}

fn pick_readable_text(bg: [f32; 4], light_candidate: [f32; 4], dark_candidate: [f32; 4]) -> [f32; 4] {
    let c_light = contrast_ratio_rgba(bg, light_candidate);
    let c_dark = contrast_ratio_rgba(bg, dark_candidate);
    if c_light >= c_dark {
        light_candidate
    } else {
        dark_candidate
    }
}

fn shift_rgba(c: [f32; 4], delta: f32, alpha_floor: f32) -> [f32; 4] {
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let dir = if delta > 0.0 && lum > 0.78 { -delta } else { delta };
    [
        (c[0] + dir).clamp(0.0, 1.0),
        (c[1] + dir).clamp(0.0, 1.0),
        (c[2] + dir).clamp(0.0, 1.0),
        c[3].max(alpha_floor).clamp(0.0, 1.0),
    ]
}

impl UiTheme {
    fn from_world_and_args(world: &EngineWorld, theme: Option<&Value>) -> Self {
        let art = load_art_direction(world);
        let default_font = world
            .project_config
            .as_ref()
            .and_then(|c| c.default_font.clone())
            .filter(|s| !s.trim().is_empty());

        let body_font = art
            .as_ref()
            .map(|a| a.typography.body_font.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| default_font.clone());
        let heading_font = art
            .as_ref()
            .map(|a| a.typography.heading_font.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| body_font.clone());

        let bg = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.background))
            .unwrap_or([0.08, 0.10, 0.14, 1.0]);
        let mut surface: [f32; 4] = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.surface))
            .unwrap_or([0.13, 0.16, 0.21, 0.94]);
        surface[3] = surface[3].min(0.96);

        let accent = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.primary_accent))
            .unwrap_or([0.88, 0.62, 0.24, 1.0]);
        let secondary = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.secondary_accent))
            .unwrap_or([0.22, 0.68, 0.65, 1.0]);
        let text = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.text_primary))
            .unwrap_or([0.95, 0.96, 0.98, 1.0]);
        let muted = art
            .as_ref()
            .and_then(|a| parse_hex_srgb(&a.palette.text_muted))
            .unwrap_or([0.74, 0.78, 0.84, 1.0]);

        let archetype = theme
            .and_then(|t| t.get("ui_archetype"))
            .and_then(|v| v.as_str())
            .or_else(|| art.as_ref().map(|a| a.ui_archetype.as_str()))
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let mut out = Self {
            transition_ms: 0,
            ui_archetype: archetype,
            bg_color: bg,
            surface_color: surface,
            accent_color: accent,
            secondary_color: secondary,
            text_color: text,
            muted_color: muted,
            border_color: accent,
            button_color: surface,
            button_text_color: text,
            corner_radius: 0.0,
            chamfer: 0.0,
            border_width: 2.0,
            font_size: 18.0,
            font: body_font,
            heading_font,
            texture: None,
            button_texture: None,
            pixel_art: true,
            nine_slice: None,
            button_nine_slice: None,
            shadow_color: None,
            shadow_offset: [0.0, 2.0],
            gradient_bottom_color: None,
            outline_color: None,
            outline_width: 0.0,
        };
        out.apply_archetype_defaults();

        if let Some(t) = theme {
            if let Some(c) = parse_rgba_opt(t.get("surface_color").or_else(|| t.get("bg_color"))) {
                out.surface_color = c;
                out.button_color = c;
            }
            if let Some(c) = parse_rgba_opt(t.get("accent_color")) {
                out.accent_color = c;
                out.border_color = c;
            }
            if let Some(c) = parse_rgba_opt(t.get("secondary_color")) {
                out.secondary_color = c;
            }
            if let Some(c) = parse_rgba_opt(t.get("border_color")) {
                out.border_color = c;
            }
            if let Some(c) = parse_rgba_opt(t.get("text_color")) {
                out.text_color = c;
                out.button_text_color = pick_readable_text(out.button_color, c, out.bg_color);
            }
            if let Some(c) = parse_rgba_opt(t.get("muted_color")) {
                out.muted_color = c;
            }
            if let Some(c) = parse_rgba_opt(t.get("button_color")) {
                out.button_color = c;
                out.button_text_color =
                    pick_readable_text(c, out.text_color, out.bg_color);
            }
            if let Some(c) = parse_rgba_opt(t.get("button_text_color")) {
                out.button_text_color = c;
            }
            if let Some(r) = t.get("corner_radius").and_then(|v| v.as_f64()) {
                out.corner_radius = r.max(0.0) as f32;
            }
            if let Some(ch) = t.get("chamfer").and_then(|v| v.as_f64()) {
                out.chamfer = ch.max(0.0) as f32;
            }
            if let Some(bw) = t.get("border_width").and_then(|v| v.as_f64()) {
                out.border_width = bw.max(0.0) as f32;
            }
            if let Some(fs) = t.get("font_size").and_then(|v| v.as_f64()) {
                out.font_size = fs.max(8.0) as f32;
            }
            if let Some(f) = t.get("font").and_then(|v| v.as_str()) {
                let f = f.trim();
                if !f.is_empty() {
                    out.font = Some(f.to_string());
                }
            }
            if let Some(hf) = t.get("heading_font").and_then(|v| v.as_str()) {
                let hf = hf.trim();
                if !hf.is_empty() {
                    out.heading_font = Some(hf.to_string());
                }
            }
            if let Some(tex) = t.get("texture").and_then(|v| v.as_str()) {
                let tex = tex.trim();
                if !tex.is_empty() {
                    out.texture = Some(tex.to_string());
                }
            }
            if let Some(tex) = t.get("button_texture").and_then(|v| v.as_str()) {
                let tex = tex.trim();
                if !tex.is_empty() {
                    out.button_texture = Some(tex.to_string());
                }
            }
            if let Some(pa) = t.get("pixel_art").and_then(|v| v.as_bool()) {
                out.pixel_art = pa;
            }
            if let Some(ns) = t.get("nine_slice").and_then(|v| v.as_array()) {
                let nums: Vec<f32> = ns
                    .iter()
                    .filter_map(|v| v.as_f64().map(|x| x as f32))
                    .collect();
                if !nums.is_empty() {
                    out.nine_slice = Some(nums);
                }
            }
            if let Some(ns) = t.get("button_nine_slice").and_then(|v| v.as_array()) {
                let nums: Vec<f32> = ns
                    .iter()
                    .filter_map(|v| v.as_f64().map(|x| x as f32))
                    .collect();
                if !nums.is_empty() {
                    out.button_nine_slice = Some(nums);
                }
            }
            if let Some(c) = parse_rgba_opt(t.get("shadow_color")) {
                out.shadow_color = Some(c);
            }
            if let Some(c) = parse_rgba_opt(t.get("gradient_bottom_color")) {
                out.gradient_bottom_color = Some(c);
            }
        }
        out
    }

    fn apply_archetype_defaults(&mut self) {
        match self.ui_archetype.as_str() {
            "full_bleed_diegetic" => {
                self.surface_color[3] = 0.0;
                self.border_width = 0.0;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
                self.button_color = [self.bg_color[0], self.bg_color[1], self.bg_color[2], 0.58];
                self.button_text_color = pick_readable_text(
                    self.button_color,
                    self.text_color,
                    self.bg_color,
                );
                self.shadow_color = Some([0.02, 0.03, 0.05, 0.88]);
                self.shadow_offset = [1.5, 2.5];
                self.outline_color = Some([self.bg_color[0], self.bg_color[1], self.bg_color[2], 0.90]);
                self.outline_width = 2.0;
            }
            "minimal_edge_hud" => {
                self.surface_color[3] = 0.90;
                self.border_width = 0.0;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
                self.button_color = [self.surface_color[0], self.surface_color[1], self.surface_color[2], 0.92];
                self.button_text_color = pick_readable_text(
                    self.button_color,
                    self.text_color,
                    self.bg_color,
                );
                self.shadow_color = Some([0.02, 0.03, 0.05, 0.78]);
                self.shadow_offset = [1.0, 2.0];
            }
            "editorial_poster" => {
                self.surface_color[3] = 0.97;
                self.border_width = 2.0;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
                self.button_color = self.accent_color;
                self.button_text_color = pick_readable_text(
                    self.button_color,
                    self.text_color,
                    self.bg_color,
                );
                self.shadow_color = Some([self.bg_color[0], self.bg_color[1], self.bg_color[2], 0.95]);
                self.shadow_offset = [4.0, 4.0];
            }
            "retro_terminal" => {
                self.surface_color = [self.bg_color[0], self.bg_color[1], self.bg_color[2], 0.96];
                self.border_width = 1.5;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
                self.button_color = [self.surface_color[0], self.surface_color[1], self.surface_color[2], 0.96];
                self.button_text_color = self.accent_color;
            }
            "comic_cutout" => {
                self.surface_color[3] = 0.98;
                self.border_color = [self.bg_color[0], self.bg_color[1], self.bg_color[2], 1.0];
                self.border_width = 3.0;
                self.corner_radius = 2.0;
                self.chamfer = 0.0;
                self.button_color = self.accent_color;
                self.button_text_color = pick_readable_text(
                    self.button_color,
                    self.text_color,
                    self.bg_color,
                );
                self.shadow_color = Some([0.03, 0.03, 0.05, 0.95]);
                self.shadow_offset = [5.0, 5.0];
                self.outline_color = Some([self.bg_color[0], self.bg_color[1], self.bg_color[2], 1.0]);
                self.outline_width = 2.0;
            }
            "handcrafted_nineslice" => {
                self.surface_color[3] = 0.96;
                self.border_width = 2.0;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
                self.button_color = [self.surface_color[0], self.surface_color[1], self.surface_color[2], 0.97];
                self.button_text_color = pick_readable_text(
                    self.button_color,
                    self.text_color,
                    self.bg_color,
                );
                self.shadow_color = Some([0.02, 0.02, 0.04, 0.65]);
                self.shadow_offset = [0.0, 5.0];
            }
            _ => {
                self.surface_color[3] = 0.96;
                self.border_width = 2.0;
                self.corner_radius = 0.0;
                self.chamfer = 0.0;
            }
        }
    }
}

const ENTITY_TOP_FIELDS: &[&str] = &[
    "name",
    "new_name",
    "tag",
    "active",
    "persistent",
    "parent",
    "transform",
    "position",
    "rotation_deg",
    "scale",
    "script_path",
    "script_params",
];

fn normalize_ui_node_payload(
    node: &Value,
    parent_id: Option<u64>,
    inherited_layer: i32,
    theme: &UiTheme,
) -> Value {
    let mut top = Map::new();
    if let Some(obj) = node.as_object() {
        for key in ENTITY_TOP_FIELDS {
            if let Some(v) = obj.get(*key) {
                top.insert((*key).to_string(), v.clone());
            }
        }
        if let Some(pid) = parent_id
            && !top.contains_key("parent")
        {
            top.insert(String::from("parent"), Value::from(pid));
        }

        let mut ui = obj
            .get("ui")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();

        for (k, v) in obj {
            if k == "ui" || k == "children" || k == "heading" || ENTITY_TOP_FIELDS.contains(&k.as_str()) {
                continue;
            }
            ui.entry(k.clone()).or_insert_with(|| v.clone());
        }
        ui.entry(String::from("transition_ms")).or_insert(Value::from(theme.transition_ms));
        let is_heading = obj
            .get("heading")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        if !ui.contains_key("kind") {
            if ui.contains_key("event") && ui.contains_key("text") {
                ui.insert(String::from("kind"), Value::from("button"));
            } else if ui.contains_key("text") {
                ui.insert(String::from("kind"), Value::from("label"));
            } else if ui.contains_key("value") && ui.contains_key("max") {
                ui.insert(String::from("kind"), Value::from("progress_bar"));
            } else {
                ui.insert(String::from("kind"), Value::from("panel"));
            }
        }
        ui.entry(String::from("layer"))
            .or_insert_with(|| Value::from(inherited_layer));

        let kind_lower = ui
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("panel")
            .to_ascii_lowercase();

        match kind_lower.as_str() {
            "panel" => {
                ui.entry(String::from("color"))
                    .or_insert_with(|| json!(theme.surface_color));
                ui.entry(String::from("border_color"))
                    .or_insert_with(|| json!(theme.border_color));
                ui.entry(String::from("border_width"))
                    .or_insert_with(|| json!(theme.border_width));
                ui.entry(String::from("corner_radius"))
                    .or_insert_with(|| json!(theme.corner_radius));
                ui.entry(String::from("chamfer"))
                    .or_insert_with(|| json!(theme.chamfer));
                if let Some(sc) = theme.shadow_color {
                    let panel_alpha = ui
                        .get("color")
                        .and_then(|c| c.as_array())
                        .and_then(|a| a.get(3))
                        .and_then(|x| x.as_f64())
                        .unwrap_or(1.0);
                    if panel_alpha > 0.25 {
                        ui.entry(String::from("shadow_color"))
                            .or_insert_with(|| json!(sc));
                        ui.entry(String::from("shadow_offset"))
                            .or_insert_with(|| json!(theme.shadow_offset));
                    }
                }
                if let Some(gb) = theme.gradient_bottom_color {
                    ui.entry(String::from("gradient_bottom_color"))
                        .or_insert_with(|| json!(gb));
                }
                let panel_alpha = ui
                    .get("color")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.get(3))
                    .and_then(|x| x.as_f64())
                    .unwrap_or(1.0);
                if panel_alpha > 0.05
                    && let Some(tex) = &theme.texture
                {
                    ui.entry(String::from("texture"))
                        .or_insert_with(|| Value::from(tex.as_str()));
                    ui.entry(String::from("pixel_art"))
                        .or_insert_with(|| Value::from(theme.pixel_art));
                    if let Some(ns) = &theme.nine_slice {
                        ui.entry(String::from("nine_slice"))
                            .or_insert_with(|| json!(ns));
                    }
                }
            }
            "label" => {
                let fs = ui
                    .get("font_size")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(theme.font_size as f64) as f32;
                let use_heading = is_heading || fs >= 22.0;
                ui.entry(String::from("color"))
                    .or_insert_with(|| json!(theme.text_color));
                ui.entry(String::from("font_size"))
                    .or_insert_with(|| json!(theme.font_size));
                if let Some(font) = if use_heading {
                    theme.heading_font.as_ref().or(theme.font.as_ref())
                } else {
                    theme.font.as_ref()
                } {
                    ui.entry(String::from("font"))
                        .or_insert_with(|| Value::from(font.as_str()));
                }
                if let Some(sc) = theme.shadow_color.or_else(|| {
                    (fs >= 22.0).then_some([0.02, 0.03, 0.05, 0.85])
                }) {
                    ui.entry(String::from("shadow_color"))
                        .or_insert_with(|| json!(sc));
                    ui.entry(String::from("shadow_offset"))
                        .or_insert_with(|| json!(theme.shadow_offset));
                }
                if fs >= 24.0
                    && theme.outline_width > 0.0
                    && let Some(oc) = theme.outline_color
                {
                    ui.entry(String::from("outline_color"))
                        .or_insert_with(|| json!(oc));
                    ui.entry(String::from("outline_width"))
                        .or_insert_with(|| json!(theme.outline_width));
                }
            }
            "button" => {
                ui.entry(String::from("color"))
                    .or_insert_with(|| json!(theme.button_color));
                let btn_bg = parse_rgba_opt(ui.get("color")).unwrap_or(theme.button_color);
                ui.entry(String::from("hover_color"))
                    .or_insert_with(|| json!(shift_rgba(btn_bg, 0.11, 0.90)));
                ui.entry(String::from("pressed_color"))
                    .or_insert_with(|| json!(shift_rgba(btn_bg, -0.09, 0.95)));
                ui.entry(String::from("border_color"))
                    .or_insert_with(|| json!(theme.border_color));
                ui.entry(String::from("border_width"))
                    .or_insert_with(|| json!(theme.border_width));
                ui.entry(String::from("corner_radius"))
                    .or_insert_with(|| json!(theme.corner_radius));
                ui.entry(String::from("text_color")).or_insert_with(|| {
                    json!(pick_readable_text(
                        btn_bg,
                        theme.button_text_color,
                        theme.bg_color
                    ))
                });
                ui.entry(String::from("font_size"))
                    .or_insert_with(|| json!(theme.font_size));
                if let Some(font) = &theme.font {
                    ui.entry(String::from("font"))
                        .or_insert_with(|| Value::from(font.as_str()));
                }
                if let Some(tex) = &theme.button_texture {
                    ui.entry(String::from("texture"))
                        .or_insert_with(|| Value::from(tex.as_str()));
                    ui.entry(String::from("pixel_art"))
                        .or_insert_with(|| Value::from(theme.pixel_art));
                    if let Some(ns) = &theme.button_nine_slice {
                        ui.entry(String::from("nine_slice"))
                            .or_insert_with(|| json!(ns));
                    }
                }
            }
            "progress_bar" | "progressbar" => {
                ui.entry(String::from("fill_color"))
                    .or_insert_with(|| json!(theme.accent_color));
                ui.entry(String::from("bg_color"))
                    .or_insert_with(|| json!(theme.surface_color));
            }
            "toggle" | "text_input" | "textinput" => {
                ui.entry(String::from("text_color"))
                    .or_insert_with(|| json!(theme.text_color));
                ui.entry(String::from("font_size"))
                    .or_insert_with(|| json!(theme.font_size));
                if let Some(font) = &theme.font {
                    ui.entry(String::from("font"))
                        .or_insert_with(|| Value::from(font.as_str()));
                }
            }
            _ => {}
        }

        top.insert(String::from("ui"), Value::Object(ui));
    }
    Value::Object(top)
}

fn despawn_by_name_all(world: &mut EngineWorld, name: &str) -> usize {
    let mut removed = 0usize;
    while let Some(id) = world.find_id_by_name(name) {
        if world.despawn(id).is_ok() {
            removed += 1;
        } else {
            break;
        }
    }
    removed
}

fn spawn_ui_subtree(
    world: &mut EngineWorld,
    node: &Value,
    parent_id: Option<u64>,
    default_layer: i32,
    theme: &UiTheme,
    replace: bool,
    spawned: &mut Vec<Value>,
) -> Result<u64, String> {
    let name = node
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("UiElement");
    if replace && parent_id.is_none() {
        despawn_by_name_all(world, name);
    }

    let node_layer = node
        .get("layer")
        .or_else(|| node.get("ui").and_then(|u| u.get("layer")))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or(default_layer);

    let payload = normalize_ui_node_payload(node, parent_id, node_layer, theme);
    let id = spawn_entity_from_value(world, &payload, name)?;
    let final_name = world
        .get_entity_data(id)
        .map(|d| d.name)
        .unwrap_or_else(|| name.to_string());
    spawned.push(json!({ "id": id, "name": final_name, "parent": parent_id }));

    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            spawn_ui_subtree(
                world,
                child,
                Some(id),
                node_layer + 1,
                theme,
                replace,
                spawned,
            )?;
        }
    }
    Ok(id)
}

fn extract_menu_buttons(is_pause: bool, args: &Value) -> Vec<(String, String, String)> {
    if let Some(arr) = args.get("buttons").and_then(|v| v.as_array()) {
        return arr
            .iter()
            .enumerate()
            .map(|(idx, b)| {
                let name = b
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("MenuBtn{idx}"));
                let text = b
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ACTION")
                    .to_string();
                let event = b
                    .get("event")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ui_action")
                    .to_string();
                (name, text, event)
            })
            .collect();
    }
    if is_pause {
        vec![
            (String::from("ResumeButton"), String::from("RESUME"), String::from("resume_game")),
            (String::from("RestartButton"), String::from("RESTART"), String::from("restart_game")),
        ]
    } else {
        vec![
            (String::from("PlayButton"), String::from("PLAY"), String::from("start_game")),
            (String::from("QuitButton"), String::from("QUIT"), String::from("quit_game")),
        ]
    }
}

fn accent_rule_node(name: String, w: f32, h: f32, color: [f32; 4]) -> Value {
    json!({
        "name": name,
        "kind": "panel",
        "size": [w, h],
        "color": color,
        "border_width": 0.0,
        "corner_radius": 0.0,
        "chamfer": 0.0,
    })
}

fn build_hud_minimal_preset(args: &Value, theme: &UiTheme) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(|v| v.as_str())
        .unwrap_or("HudPanel");
    let is_diegetic = theme.ui_archetype == "full_bleed_diegetic";
    let is_edge = theme.ui_archetype == "minimal_edge_hud";
    let is_terminal = theme.ui_archetype == "retro_terminal";
    let mut rows = Vec::new();
    if let Some(title) = args.get("title").and_then(|v| v.as_str()) {
        let formatted = if is_terminal {
            format!("[ {title} ]")
        } else {
            title.to_string()
        };
        rows.push(json!({
            "name": format!("{root_name}Title"),
            "kind": "label",
            "size": [220, 24],
            "text": formatted,
            "font_size": 15,
            "color": theme.accent_color,
        }));
        if theme.ui_archetype == "editorial_poster" || is_edge {
            rows.push(accent_rule_node(format!("{root_name}Rule"), 220.0, 2.0, theme.accent_color));
        }
    }
    if let Some(counters) = args.get("counters").and_then(|v| v.as_array()) {
        for (i, c) in counters.iter().enumerate() {
            let cname = c
                .get("name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("HudCounter{i}"));
            let ctext = c.get("text").and_then(|v| v.as_str()).unwrap_or("0");
            let fs = c.get("font_size").and_then(|v| v.as_f64()).unwrap_or(18.0);
            rows.push(json!({
                "name": cname,
                "kind": "label",
                "size": [220, 26],
                "text": ctext,
                "font_size": fs,
                "color": theme.text_color,
            }));
        }
    } else {
        rows.push(json!({
            "name": "HudStatusLabel",
            "kind": "label",
            "size": [220, 26],
            "text": args.get("status_text").and_then(|v| v.as_str()).unwrap_or("READY"),
            "font_size": 18,
        }));
    }
    if let Some(bar) = args.get("health_bar").and_then(|v| v.as_object()) {
        let bname = bar
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("HealthBar");
        let val = bar.get("value").and_then(|v| v.as_f64()).unwrap_or(100.0);
        let max = bar.get("max").and_then(|v| v.as_f64()).unwrap_or(100.0);
        rows.push(json!({
            "name": bname,
            "kind": "progress_bar",
            "size": [220, 14],
            "value": val,
            "max": max,
            "fill_color": theme.accent_color,
            "bg_color": [theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.85],
        }));
    }
    let h = 24.0 + rows.len() as f32 * 28.0;
    let mut panel = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(|v| v.as_str()).unwrap_or("top_left"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([18, 18])),
        "size": [256, h.max(54.0)],
        "layer": 5,
        "children": [{
            "name": format!("{root_name}Box"),
            "kind": "vbox",
            "anchor": "center",
            "size": [232, (h - 14.0).max(36.0)],
            "spacing": 6,
            "align": "start",
            "children": rows,
        }]
    });
    if is_diegetic {
        panel["color"] = json!([0.0, 0.0, 0.0, 0.0]);
        panel["border_width"] = json!(0.0);
    }
    vec![panel]
}

fn build_dialogue_box_preset(args: &Value, theme: &UiTheme) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(|v| v.as_str())
        .unwrap_or("DialoguePanel");
    let choice_count = args
        .get("choice_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(3)
        .clamp(1, 6);
    let is_diegetic = theme.ui_archetype == "full_bleed_diegetic";
    let mut vbox_children = vec![
        json!({
            "name": "DialogueSpeaker",
            "kind": "label",
            "size": [620, 26],
            "text": "",
            "font_size": 19,
            "heading": true,
            "color": theme.accent_color,
        }),
        json!({
            "name": "DialogueText",
            "kind": "label",
            "size": [620, 52],
            "text": "",
            "font_size": 16,
            "wrap": true,
            "color": theme.text_color,
        }),
    ];
    for i in 0..choice_count {
        vbox_children.push(json!({
            "name": format!("DialogueChoice{i}"),
            "kind": "button",
            "size": [420, 28],
            "text": "",
            "font_size": 15,
            "visible": false,
            "event": format!("dialogue_choice_{i}"),
        }));
    }
    let panel_h = 104.0 + choice_count as f32 * 34.0;
    let mut root_panel = if is_diegetic {
        json!({
            "name": root_name,
            "kind": "panel",
            "anchor": "bottom_center",
            "offset": [0, 0],
            "size": [1280, panel_h + 18.0],
            "color": [theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.38],
            "gradient_bottom_color": [theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.94],
            "border_width": 0.0,
            "corner_radius": 0.0,
            "chamfer": 0.0,
            "layer": 15,
            "visible": false,
            "children": [{
                "name": format!("{root_name}Layout"),
                "kind": "vbox",
                "anchor": "center",
                "offset": [0, 4],
                "size": [660, panel_h - 12.0],
                "spacing": 6,
                "align": "start",
                "children": vbox_children,
            }]
        })
    } else {
        json!({
            "name": root_name,
            "kind": "panel",
            "anchor": "bottom_center",
            "offset": [0, -20],
            "size": [660, panel_h],
            "layer": 15,
            "visible": false,
            "children": [{
                "name": format!("{root_name}Layout"),
                "kind": "vbox",
                "anchor": "top_left",
                "offset": [20, 14],
                "size": [620, panel_h - 24.0],
                "spacing": 6,
                "align": "start",
                "children": vbox_children,
            }]
        })
    };
    if theme.ui_archetype == "retro_terminal" {
        root_panel["color"] = json!([theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.96]);
    }
    let mut roots = vec![root_panel];
    if args
        .get("include_prompt")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
    {
        roots.push(json!({
            "name": "InteractPrompt",
            "kind": "label",
            "anchor": "bottom_center",
            "offset": [0, -(panel_h + 36.0)],
            "size": [320, 28],
            "align": "center",
            "text": "[E] Interact",
            "font_size": 16,
            "color": theme.text_color,
            "visible": false,
            "layer": 12,
        }));
    }
    roots
}

fn build_quest_hud_preset(args: &Value, theme: &UiTheme) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(|v| v.as_str())
        .unwrap_or("QuestPanel");
    let raw_title = args.get("title").and_then(|v| v.as_str()).unwrap_or("OBJECTIVE");
    let title = if theme.ui_archetype == "retro_terminal" {
        format!(":: {raw_title}")
    } else {
        raw_title.to_string()
    };
    let mut children = vec![
        json!({
            "name": "QuestHeader",
            "kind": "label",
            "size": [260, 22],
            "text": title,
            "font_size": 15,
            "color": theme.accent_color,
        }),
        json!({
            "name": "QuestSummaryLabel",
            "kind": "label",
            "size": [260, 54],
            "text": args.get("summary_text").and_then(|v| v.as_str()).unwrap_or(""),
            "font_size": 14,
            "wrap": true,
            "color": theme.text_color,
        }),
    ];
    if theme.ui_archetype == "editorial_poster" || theme.ui_archetype == "minimal_edge_hud" {
        children.insert(1, accent_rule_node(format!("{root_name}Rule"), 240.0, 2.0, theme.accent_color));
    }
    let mut panel = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": "top_right",
        "offset": [-18, 18],
        "size": [288, 114],
        "layer": 6,
        "children": [{
            "name": format!("{root_name}Box"),
            "kind": "vbox",
            "anchor": "top_left",
            "offset": [14, 12],
            "size": [260, 90],
            "spacing": 5,
            "align": "start",
            "children": children,
        }]
    });
    if theme.ui_archetype == "full_bleed_diegetic" {
        panel["color"] = json!([0.0, 0.0, 0.0, 0.0]);
        panel["border_width"] = json!(0.0);
    }
    vec![panel]
}

fn menu_title(world: &EngineWorld, is_pause: bool, args: &Value) -> String {
    if let Some(title) = args.get("title").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        return title.to_owned();
    }
    if is_pause {
        return "PAUSED".into();
    }
    world.read_project_string("story_bible.ron").ok()
        .and_then(|raw| ron::from_str::<crate::design_pipeline::StoryBibleSpec>(&raw).ok())
        .map(|spec| spec.title)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| world.project_config.as_ref().map(|cfg| cfg.name.clone()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "UNTITLED".into())
}

fn build_menu_preset(world: &EngineWorld, is_pause: bool, args: &Value, theme: &UiTheme) -> Vec<Value> {
    let fit_label = |text: &str, width: f32, size: f32, heading: bool| {
        let font = if heading {
            theme.heading_font.as_ref().or(theme.font.as_ref())
        } else {
            theme.font.as_ref()
        };
        if font.is_some() {
            return size;
        }
        // The built-in bitmap font advances by one font size per glyph.
        let columns = text.lines().map(|line| line.chars().count()).max().unwrap_or(0);
        size.min(((width - 4.0) / columns.max(1) as f32).floor().max(8.0))
    };
    let root_name = args
        .get("root_name")
        .and_then(|v| v.as_str())
        .unwrap_or(if is_pause { "PauseModal" } else { "TitleMenu" });
    let title = menu_title(world, is_pause, args);
    let subtitle = args
        .get("subtitle")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let visible = args.get("visible").and_then(|v| v.as_bool()).unwrap_or(!is_pause);
    let layer = if is_pause { 25 } else { 10 };
    let buttons = extract_menu_buttons(is_pause, args);

    if !is_pause && theme.ui_archetype == "full_bleed_diegetic" {
        let mut btn_nodes = Vec::new();
        for (idx, (bname, btext, bevent)) in buttons.iter().enumerate() {
            let is_primary = idx == 0;
            btn_nodes.push(json!({
                "name": bname,
                "kind": "button",
                "size": [190, 40],
                "text": btext,
                "event": bevent,
                "font_size": 18,
                "color": if is_primary {
                    [theme.accent_color[0], theme.accent_color[1], theme.accent_color[2], 0.94]
                } else {
                    [theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.56]
                },
                "text_color": if is_primary {
                    pick_readable_text(theme.accent_color, theme.text_color, theme.bg_color)
                } else {
                    theme.text_color
                },
                "border_width": if is_primary { 0.0 } else { 1.0 },
                "border_color": [theme.text_color[0], theme.text_color[1], theme.text_color[2], 0.35],
                "corner_radius": 0.0,
            }));
        }
        let btn_row_w = (buttons.len() as f32 * 204.0).max(220.0);
        let mut stack_items = vec![json!({
            "name": format!("{root_name}Title"),
            "kind": "label",
            "size": [780, 56],
            "align": "center",
            "text": title,
            "font_size": fit_label(&title, 780.0, 46.0, true),
            "heading": true,
            "color": theme.text_color,
        })];
        if !subtitle.is_empty() {
            stack_items.push(json!({
                "name": format!("{root_name}Subtitle"),
                "kind": "label",
                "size": [640, 26],
                "align": "center",
                "text": subtitle,
                "font_size": fit_label(subtitle, 640.0, 17.0, false),
                "color": theme.accent_color,
            }));
        }
        stack_items.push(json!({
            "name": format!("{root_name}Actions"),
            "kind": "hbox",
            "size": [btn_row_w, 44],
            "spacing": 14,
            "align": "center",
            "justify": "center",
            "children": btn_nodes,
        }));
        let h = 110.0 + if subtitle.is_empty() { 0.0 } else { 36.0 };
        return vec![json!({
            "name": root_name,
            "kind": "panel",
            "anchor": args.get("anchor").and_then(|v| v.as_str()).unwrap_or("bottom_center"),
            "offset": args.get("offset").cloned().unwrap_or_else(|| json!([0, -42])),
            "size": [btn_row_w.max(780.0), h],
            "color": [0.0, 0.0, 0.0, 0.0],
            "border_width": 0.0,
            "layer": layer,
            "visible": visible,
            "children": [{
                "name": format!("{root_name}Stack"),
                "kind": "vbox",
                "anchor": "center",
                "size": [btn_row_w.max(780.0), h],
                "spacing": 10,
                "align": "center",
                "children": stack_items,
            }]
        })];
    }

    if !is_pause && theme.ui_archetype == "minimal_edge_hud" {
        let mut btn_nodes = Vec::new();
        for (idx, (bname, btext, bevent)) in buttons.iter().enumerate() {
            let is_primary = idx == 0;
            btn_nodes.push(json!({
                "name": bname,
                "kind": "button",
                "size": [156, 40],
                "text": btext,
                "event": bevent,
                "font_size": 16,
                "color": if is_primary { theme.accent_color } else { theme.surface_color },
                "text_color": if is_primary {
                    pick_readable_text(theme.accent_color, theme.text_color, theme.bg_color)
                } else {
                    theme.text_color
                },
                "border_width": 0.0,
                "corner_radius": 0.0,
            }));
        }
        let bar_w = 940.0;
        let btn_w = (buttons.len() as f32 * 168.0).max(170.0);
        let mut title_col = vec![json!({
            "name": format!("{root_name}Title"),
            "kind": "label",
            "size": [bar_w - btn_w - 64.0, 38],
            "align": "left",
            "text": title,
            "font_size": fit_label(&title, bar_w - btn_w - 64.0, 30.0, true),
            "heading": true,
            "color": theme.text_color,
        })];
        if !subtitle.is_empty() {
            title_col.push(json!({
                "name": format!("{root_name}Subtitle"),
                "kind": "label",
                "size": [bar_w - btn_w - 64.0, 22],
                "align": "left",
                "text": subtitle,
                "font_size": fit_label(subtitle, bar_w - btn_w - 64.0, 14.0, false),
                "color": theme.muted_color,
            }));
        }
        return vec![json!({
            "name": root_name,
            "kind": "panel",
            "anchor": args.get("anchor").and_then(|v| v.as_str()).unwrap_or("bottom_center"),
            "offset": args.get("offset").cloned().unwrap_or_else(|| json!([0, -24])),
            "size": [bar_w, 92],
            "color": [theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.90],
            "border_width": 0.0,
            "layer": layer,
            "visible": visible,
            "children": [
                {
                    "name": format!("{root_name}TopRule"),
                    "kind": "panel",
                    "anchor": "top_center",
                    "offset": [0, 0],
                    "size": [bar_w, 2],
                    "color": theme.accent_color,
                    "border_width": 0.0,
                    "corner_radius": 0.0,
                    "chamfer": 0.0,
                },
                {
                    "name": format!("{root_name}Bar"),
                    "kind": "hbox",
                    "anchor": "center",
                    "size": [bar_w - 36.0, 68],
                    "spacing": 20,
                    "align": "center",
                    "children": [
                        {
                            "name": format!("{root_name}TitleCol"),
                            "kind": "vbox",
                            "size": [bar_w - btn_w - 64.0, 64],
                            "spacing": 4,
                            "align": "start",
                            "children": title_col,
                        },
                        {
                            "name": format!("{root_name}Actions"),
                            "kind": "hbox",
                            "size": [btn_w, 44],
                            "spacing": 12,
                            "align": "center",
                            "children": btn_nodes,
                        }
                    ]
                }
            ]
        })];
    }

    let is_poster = theme.ui_archetype == "editorial_poster";
    let is_terminal = theme.ui_archetype == "retro_terminal";
    let is_comic = theme.ui_archetype == "comic_cutout";
    let display_title = if is_terminal {
        format!("[ {title} ]")
    } else {
        title.to_string()
    };
    let panel_w = if is_poster { 460.0 } else { 400.0 };
    let inner_w = panel_w - 44.0;
    let align_str = if is_poster || is_terminal { "left" } else { "center" };
    let box_align = if is_poster || is_terminal { "start" } else { "center" };

    let mut items = vec![json!({
        "name": format!("{root_name}Title"),
        "kind": "label",
        "size": [inner_w, if is_poster || is_comic { 46 } else { 38 }],
        "align": align_str,
        "text": display_title,
        "font_size": fit_label(&display_title, inner_w, if is_poster || is_comic { 36.0 } else { 28.0 }, true),
        "heading": true,
        "color": if is_comic || is_poster { theme.text_color } else { theme.accent_color },
    })];
    if is_poster || is_terminal {
        items.push(accent_rule_node(
            format!("{root_name}Rule"),
            inner_w,
            if is_poster { 3.0 } else { 1.5 },
            theme.accent_color,
        ));
    }
    if !subtitle.is_empty() {
        items.push(json!({
            "name": format!("{root_name}Subtitle"),
            "kind": "label",
            "size": [inner_w, 24],
            "align": align_str,
            "text": subtitle,
            "font_size": fit_label(subtitle, inner_w, 15.0, false),
            "color": theme.muted_color,
        }));
    }
    for (idx, (bname, btext, bevent)) in buttons.iter().enumerate() {
        let label_text = if is_terminal {
            format!("> {btext}")
        } else {
            btext.clone()
        };
        let is_primary = idx == 0;
        let btn_bg = if is_primary && (is_poster || is_comic) {
            theme.accent_color
        } else {
            theme.button_color
        };
        let btn_fg = pick_readable_text(btn_bg, theme.text_color, theme.bg_color);
        items.push(json!({
            "name": bname,
            "kind": "button",
            "size": [if is_poster { inner_w } else { 236.0 }, 40],
            "text": label_text,
            "event": bevent,
            "font_size": 17,
            "color": btn_bg,
            "text_color": btn_fg,
        }));
    }
    let h = 56.0 + items.len() as f32 * 48.0;
    let default_anchor = if !is_pause && is_poster { "bottom_left" } else { "center" };
    let default_offset = if !is_pause && is_poster {
        json!([36, -36])
    } else {
        json!([0, 0])
    };
    let mut panel = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(|v| v.as_str()).unwrap_or(default_anchor),
        "offset": args.get("offset").cloned().unwrap_or(default_offset),
        "size": [panel_w, h],
        "layer": layer,
        "visible": visible,
        "children": [{
            "name": format!("{root_name}Stack"),
            "kind": "vbox",
            "anchor": "center",
            "size": [inner_w, h - 28.0],
            "spacing": 10,
            "align": box_align,
            "children": items,
        }]
    });
    if is_pause && (theme.ui_archetype == "full_bleed_diegetic" || theme.ui_archetype == "minimal_edge_hud") {
        panel["color"] = json!([theme.bg_color[0], theme.bg_color[1], theme.bg_color[2], 0.94]);
        panel["border_width"] = json!(1.5);
    }
    vec![panel]
}

fn align_preset_children(node: &mut Value) {
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            if let Some(fields) = child.as_object_mut() {
                fields.entry("offset").or_insert_with(|| json!([0, 0]));
                if matches!(fields.get("kind").and_then(Value::as_str), Some("vbox" | "hbox")) {
                    fields.entry("padding").or_insert_with(|| json!(0));
                }
            }
            align_preset_children(child);
        }
    }
}

fn build_preset_ui_roots(world: &EngineWorld, preset: &str, args: &Value, theme: &UiTheme) -> Result<Vec<Value>, String> {
    match preset.to_ascii_lowercase().as_str() {
        "hud_minimal" => Ok(build_hud_minimal_preset(args, theme)),
        "dialogue_box" => Ok(build_dialogue_box_preset(args, theme)),
        "quest_hud" => Ok(build_quest_hud_preset(args, theme)),
        "title_menu" => Ok(build_menu_preset(world, false, args, theme)),
        "pause_modal" => Ok(build_menu_preset(world, true, args, theme)),
        other => Err(format!("Unknown UI preset '{other}'")),
    }
}

pub(crate) fn build_ui_tree_inner(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<Value, String> {
    if args
        .get("clear_existing_ui")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let ui_ids: Vec<u64> = runtime
            .world
            .ecs
            .query::<(&flopr_core::EntityMeta, &flopr_core::UiElement)>()
            .iter()
            .map(|(m, _)| m.id)
            .collect();
        for id in ui_ids {
            let _ = runtime.world.despawn(id);
        }
    }

    let replace = args
        .get("replace")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut theme = UiTheme::from_world_and_args(&runtime.world, args.get("theme"));
    let preset = args.get("preset").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
    theme.transition_ms = match args.get("transition_ms") {
        Some(ms) => crate::ui_transition_ms(ms)?,
        None => match preset.as_str() {
            "title_menu" => 200,
            "pause_modal" => 160,
            "dialogue_box" => 140,
            _ => 0,
        },
    };

    let mut roots = Vec::new();
    if let Some(preset) = args.get("preset").and_then(|v| v.as_str()) {
        roots.extend(build_preset_ui_roots(&runtime.world, preset, args, &theme)?);
        for root in &mut roots {
            align_preset_children(root);
        }
    }
    if let Some(root) = args.get("root") {
        roots.push(root.clone());
    }
    if let Some(arr) = args.get("elements").and_then(|v| v.as_array()) {
        roots.extend(arr.iter().cloned());
    }
    if roots.is_empty() {
        return Err(String::from(
            "Provide 'preset', 'root', or non-empty 'elements' array",
        ));
    }

    let mut spawned = Vec::new();
    for r in &roots {
        spawn_ui_subtree(
            &mut runtime.world,
            r,
            None,
            0,
            &theme,
            replace,
            &mut spawned,
        )?;
    }

    if let Some(prompt_name) = args.get("bind_interact_prompt").and_then(|v| v.as_str()) {
        runtime.world.interact_prompt_ui = Some(prompt_name.to_string());
    } else if args
        .get("preset")
        .and_then(|v| v.as_str())
        .is_some_and(|p| p.eq_ignore_ascii_case("dialogue_box"))
        && args
            .get("include_prompt")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    {
        runtime.world.interact_prompt_ui = Some(String::from("InteractPrompt"));
    }

    if let Some(bind) = args.get("bind_dialogue") {
        if bind.as_bool() == Some(true) {
            let choice_count = args
                .get("choice_count")
                .and_then(|v| v.as_u64())
                .unwrap_or(3)
                .clamp(1, 6);
            let root_name = args
                .get("root_name")
                .and_then(|v| v.as_str())
                .unwrap_or("DialoguePanel");
            runtime.world.dialogue.ui_binding.root_ui = Some(root_name.to_string());
            runtime.world.dialogue.ui_binding.speaker_ui = Some(String::from("DialogueSpeaker"));
            runtime.world.dialogue.ui_binding.text_ui = Some(String::from("DialogueText"));
            runtime.world.dialogue.ui_binding.choice_uis =
                (0..choice_count).map(|i| format!("DialogueChoice{i}")).collect();
        } else if let Some(obj) = bind.as_object() {
            if let Some(r) = obj.get("root_ui").and_then(|v| v.as_str()) {
                runtime.world.dialogue.ui_binding.root_ui = Some(r.to_string());
            }
            if let Some(s) = obj.get("speaker_ui").and_then(|v| v.as_str()) {
                runtime.world.dialogue.ui_binding.speaker_ui = Some(s.to_string());
            }
            if let Some(t) = obj.get("text_ui").and_then(|v| v.as_str()) {
                runtime.world.dialogue.ui_binding.text_ui = Some(t.to_string());
            }
            if let Some(cs) = obj.get("choice_uis").and_then(|v| v.as_array()) {
                runtime.world.dialogue.ui_binding.choice_uis = cs
                    .iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect();
            }
        }
    }

    let mut archetype_warnings = Vec::new();
    if theme.ui_archetype == "handcrafted_nineslice" && theme.texture.is_none() {
        archetype_warnings.push(String::from(
            "ui_archetype is 'handcrafted_nineslice' but theme.texture/nine_slice was not supplied; generate a frame via generate_art/generate_pixel_sprite and pass theme.texture + theme.nine_slice",
        ));
    }

    let layout = if args
        .get("run_layout_check")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
    {
        Some(runtime.inspect_ui_layout_impl(&json!({})))
    } else {
        None
    };

    let saved_path = save_scene_if_requested(runtime, args.get("save_scene"))?;

    Ok(json!({
        "spawned_count": spawned.len(),
        "ui_archetype": theme.ui_archetype,
        "archetype_warnings": archetype_warnings,
        "entities": spawned,
        "layout_warnings": layout.as_ref().and_then(|l| l.get("warnings")).cloned(),
        "overlaps": layout.as_ref().and_then(|l| l.get("overlaps")).cloned(),
        "panel_overlaps": layout.as_ref().and_then(|l| l.get("panel_overlaps")).cloned(),
        "saved_path": saved_path,
    }))
}

pub(crate) fn execute_build_ui_screen(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let out = build_ui_tree_inner(runtime, args)?;
    Ok((out, None))
}

fn spawn_scene_entity_tree(
    world: &mut EngineWorld,
    spec: &Value,
    parent_id: Option<u64>,
    replace: bool,
    spawned: &mut Vec<Value>,
) -> Result<u64, String> {
    let name = spec
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Entity");
    if replace && parent_id.is_none() {
        despawn_by_name_all(world, name);
    }
    let mut payload = spec.as_object().cloned().unwrap_or_default();
    payload.remove("children");
    if let Some(pid) = parent_id
        && !payload.contains_key("parent")
    {
        payload.insert(String::from("parent"), Value::from(pid));
    }
    let id = spawn_entity_from_value(world, &Value::Object(payload), name)?;
    let final_name = world
        .get_entity_data(id)
        .map(|d| d.name)
        .unwrap_or_else(|| name.to_string());
    spawned.push(json!({ "id": id, "name": final_name, "parent": parent_id }));

    if let Some(children) = spec.get("children").and_then(|v| v.as_array()) {
        for ch in children {
            spawn_scene_entity_tree(world, ch, Some(id), replace, spawned)?;
        }
    }
    Ok(id)
}

fn save_scene_if_requested(
    runtime: &EngineRuntime,
    opt: Option<&Value>,
) -> Result<Option<String>, String> {
    let Some(val) = opt else {
        return Ok(None);
    };
    if val.as_bool() == Some(true) {
        let saved = runtime
            .world
            .save_scene_file(None)
            .map_err(|e| e.to_string())?;
        return Ok(Some(saved.display().to_string()));
    }
    if let Some(path_str) = val.as_str() {
        let full = runtime.resolve_project_path(path_str)?;
        let saved = runtime
            .world
            .save_scene_file(Some(full.as_path()))
            .map_err(|e| e.to_string())?;
        return Ok(Some(saved.display().to_string()));
    }
    Ok(None)
}

pub(crate) fn execute_build_scene_blueprint(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    if args
        .get("clear_scene")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let fresh = SceneData {
            name: args
                .get("scene_name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| runtime.world.scene_name.clone()),
            view_mode: parse_view_mode(args.get("view_mode").and_then(|v| v.as_str())),
            ..Default::default()
        };
        runtime.world.load_scene_data(&fresh);
        runtime.scripts.reset_runtime();
    }

    if let Some(name) = args.get("scene_name").and_then(|v| v.as_str()) {
        runtime.world.scene_name = name.to_string();
    }
    if let Some(vm) = args.get("view_mode").and_then(|v| v.as_str()) {
        runtime.world.view_mode = parse_view_mode(Some(vm));
    }
    if let Some(settings) = args.get("scene_settings") {
        apply_scene_settings_patch(&mut runtime.world, settings);
    }

    let replace = args
        .get("replace")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut spawned = Vec::new();
    let mut tilemap_count = 0usize;
    let mut scatter_total = 0usize;

    if let Some(ter) = args.get("terrain3d") {
        let wrapped = if ter.get("terrain3d").is_some() {
            ter.clone()
        } else {
            let mut obj = Map::new();
            obj.insert(
                String::from("name"),
                Value::from(
                    ter.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Terrain3D"),
                ),
            );
            if let Some(pos) = ter.get("position") {
                obj.insert(String::from("position"), pos.clone());
            }
            obj.insert(String::from("terrain3d"), ter.clone());
            Value::Object(obj)
        };
        spawn_scene_entity_tree(&mut runtime.world, &wrapped, None, replace, &mut spawned)?;
    }

    if let Some(tms) = args.get("tilemaps").and_then(|v| v.as_array()) {
        for (idx, tm_spec) in tms.iter().enumerate() {
            let name = tm_spec
                .get("name")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("TileMap_{idx}"));
            if replace {
                despawn_by_name_all(&mut runtime.world, &name);
            }
            let mut entity_patch = tm_spec.as_object().cloned().unwrap_or_default();
            if !entity_patch.contains_key("tilemap") {
                let mut inner_tm = Map::new();
                for k in [
                    "tile_size",
                    "tileset",
                    "sheet_grid",
                    "pixel_art",
                    "layer",
                    "solid",
                    "solid_tiles",
                    "tiles",
                ] {
                    if let Some(v) = entity_patch.get(k) {
                        inner_tm.insert(k.to_string(), v.clone());
                    }
                }
                entity_patch.insert(String::from("tilemap"), Value::Object(inner_tm));
            }
            entity_patch.insert(String::from("name"), Value::from(name.clone()));
            let id = spawn_entity_from_value(&mut runtime.world, &Value::Object(entity_patch), &name)?;
            let mut data = runtime
                .world
                .get_entity_data(id)
                .ok_or_else(|| format!("Spawned tilemap {id} missing"))?;
            let tm = data.tilemap.get_or_insert_with(TileMap2D::default);
            let autotiled = apply_tilemap_ops(tm, tm_spec);
            let tile_count = tm.tiles.len();
            runtime
                .world
                .update_entity_data(data)
                .map_err(|e| e.to_string())?;
            tilemap_count += 1;
            spawned.push(json!({
                "id": id,
                "name": name,
                "tile_count": tile_count,
                "autotiled": autotiled,
            }));
        }
    }

    if let Some(groups) = args.get("groups").and_then(|v| v.as_array()) {
        for g in groups {
            let gname = g
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Group");
            if replace || g.get("replace").and_then(|v| v.as_bool()).unwrap_or(false) {
                despawn_by_name_all(&mut runtime.world, gname);
            }
            let mut g_payload = Map::new();
            g_payload.insert(String::from("name"), Value::from(gname));
            if let Some(pos) = g.get("position") {
                g_payload.insert(String::from("position"), pos.clone());
            }
            if let Some(active) = g.get("active") {
                g_payload.insert(String::from("active"), active.clone());
            }
            let gid = spawn_entity_from_value(&mut runtime.world, &Value::Object(g_payload), gname)?;
            spawned.push(json!({ "id": gid, "name": gname, "group": true }));
            if let Some(children) = g.get("entities").and_then(|v| v.as_array()) {
                for ch in children {
                    spawn_scene_entity_tree(&mut runtime.world, ch, Some(gid), false, &mut spawned)?;
                }
            }
        }
    }

    if let Some(entities) = args.get("entities").and_then(|v| v.as_array()) {
        for ent in entities {
            spawn_scene_entity_tree(&mut runtime.world, ent, None, replace, &mut spawned)?;
        }
    }

    let mut scatter_results = Vec::new();
    if let Some(scatters) = args.get("scatter_groups").and_then(|v| v.as_array()) {
        let mut used_names = HashSet::new();
        for (i, sg) in scatters.iter().enumerate() {
            let mut sg_obj = sg.as_object().cloned().unwrap_or_default();
            if !sg_obj.contains_key("bounds_min")
                && let Some(reg) = sg_obj.get("region").and_then(|v| v.as_array()).cloned()
                && reg.len() >= 4
            {
                sg_obj.insert(
                    String::from("bounds_min"),
                    json!([reg[0], reg[1]]),
                );
                sg_obj.insert(
                    String::from("bounds_max"),
                    json!([reg[2], reg[3]]),
                );
            }
            if !sg_obj.contains_key("name_prefix") {
                let mut prefix = format!("Scatter_{i}");
                while !used_names.insert(prefix.clone()) {
                    prefix.push('_');
                }
                sg_obj.insert(String::from("name_prefix"), Value::from(prefix));
            }
            let (res, _) =
                crate::spatial::execute_scatter_entities(&mut runtime.world, &Value::Object(sg_obj))?;
            scatter_total += res
                .get("placed_count")
                .or_else(|| res.get("spawned_count"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            scatter_results.push(res);
        }
    }

    let ui_summary = if let Some(ui_val) = args.get("ui") {
        Some(build_ui_tree_inner(runtime, ui_val)?)
    } else {
        None
    };

    runtime.scripts.reload_if_changed(&mut runtime.world);

    let inspect = args
        .get("inspect_layout")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let scene_layout = if inspect {
        Some(crate::spatial::inspect_scene_layout_data(&mut runtime.world, None, 20).0)
    } else {
        None
    };

    let saved_path = save_scene_if_requested(runtime, args.get("save_scene"))?;

    Ok((
        json!({
            "scene_name": runtime.world.scene_name,
            "view_mode": format!("{:?}", runtime.world.view_mode),
            "spawned_count": spawned.len(),
            "tilemap_count": tilemap_count,
            "scatter_spawned": scatter_total,
            "entities": spawned,
            "scatter_results": scatter_results,
            "ui": ui_summary,
            "scene_layout": scene_layout,
            "saved_path": saved_path,
        }),
        None,
    ))
}

pub(crate) fn tool_definition_build_ui_screen() -> Value {
    json!({
        "name": "build_ui_screen",
        "description": "Build a complete UI hierarchy (HUD, dialogue box, quest tracker, title menu, pause modal, or custom nested containers/widgets) in one call, inheriting art_direction.ron theme and optionally running layout checks.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "preset": { "type": "string", "description": "Optional template: 'hud_minimal', 'dialogue_box', 'quest_hud', 'title_menu', or 'pause_modal'" },
                "transition_ms": {"type":"integer","minimum":0,"maximum":65535,"description":"Fade and button feedback on all nodes. Defaults: title 200 ms, pause 160, dialogue 140, others 0. Override per node. Set 0 for instant."},
                "replace": { "type": "boolean", "description": "Replace existing UI roots with matching names (default true)" },
                "clear_existing_ui": { "type": "boolean" },
                "theme": { "type": "object", "description": "Optional theme overrides (ui_archetype, surface_color, accent_color, secondary_color, text_color, muted_color, border_color, button_color, button_text_color, corner_radius, chamfer, font, heading_font, texture, button_texture, pixel_art, nine_slice, button_nine_slice, shadow_color, gradient_bottom_color)" },
                "root": { "type": "object", "description": "Root UI node with recursive 'children' array and flat or nested 'ui' properties" },
                "elements": { "type": "array", "items": { "type": "object" }, "description": "One or more root UI trees" },
                "title": { "type": "string" },
                "subtitle": { "type": "string" },
                "counters": { "type": "array", "items": { "type": "object" } },
                "health_bar": { "type": "object" },
                "buttons": { "type": "array", "items": { "type": "object" } },
                "choice_count": { "type": "integer" },
                "include_prompt": { "type": "boolean" },
                "bind_dialogue": { "description": "true to auto-bind preset dialogue_box UI, or object { root_ui, speaker_ui, text_ui, choice_uis }" },
                "bind_interact_prompt": { "type": "string" },
                "run_layout_check": { "type": "boolean", "description": "Run inspect_ui_layout after spawning (default true)" },
                "save_scene": { "description": "true to save active scene or relative path string" }
            }
        }
    })
}

pub(crate) fn tool_definition_build_scene_blueprint() -> Value {
    json!({
        "name": "build_scene_blueprint",
        "description": "Build an entire 2D or 3D scene/level in one composite call: view mode, scene settings/env3d, Terrain3D, autotiled TileMap2D, grouped entity trees with children/snap_to_surface/auto_collider3d/controllers/narrative, scatter_groups, UI, layout audit, and optional save_scene.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "clear_scene": { "type": "boolean" },
                "replace": { "type": "boolean" },
                "scene_name": { "type": "string" },
                "view_mode": { "type": "string", "enum": ["2d", "3d"] },
                "scene_settings": { "type": "object" },
                "terrain3d": { "type": "object" },
                "tilemaps": { "type": "array", "items": { "type": "object" } },
                "groups": { "type": "array", "items": { "type": "object" } },
                "entities": { "type": "array", "items": { "type": "object" } },
                "scatter_groups": { "type": "array", "items": { "type": "object" } },
                "ui": { "type": "object", "description": "Arguments passed to build_ui_screen" },
                "inspect_layout": { "type": "boolean", "description": "Run inspect_scene_layout summary (default true)" },
                "save_scene": { "description": "true to save active scene or relative path string" }
            }
        }
    })
}

pub(crate) fn engine_api_composite_section() -> Value {
    json!({
        "composite_builders": {
            "build_ui_screen": "Assemble themed HUD/dialogue/quest/menu hierarchies in 1 call from presets or nested 'root'/'elements' with 'children', reading art_direction.ron defaults and checking layout.",
            "build_scene_blueprint": "Assemble a complete 2D or 3D level in 1 call (view_mode, scene_settings, terrain3d, autotiled tilemaps, grouped entity trees with children, scatter_groups, ui, layout check, save_scene)."
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn build_ui_screen_presets_and_nested_children_pass_layout() {
        let mut rt = EngineRuntime::new_headless();
        let hud = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "preset": "hud_minimal",
                "title": "SECTOR 4",
                "counters": [{ "name": "CellsLabel", "text": "CELLS 0/5" }],
                "health_bar": { "name": "HullBar", "value": 80.0, "max": 100.0 }
            }),
            None,
        );
        assert!(hud.ok, "{:?}", hud.error);
        assert!(rt.world.find_id_by_name("HudPanel").is_some());
        assert!(rt.world.find_id_by_name("CellsLabel").is_some());
        assert!(rt.world.find_id_by_name("HullBar").is_some());

        let dlg = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "preset": "dialogue_box",
                "choice_count": 2,
                "bind_dialogue": true
            }),
            None,
        );
        assert!(dlg.ok, "{:?}", dlg.error);
        assert_eq!(
            rt.world.dialogue.ui_binding.root_ui.as_deref(),
            Some("DialoguePanel")
        );
        assert_eq!(rt.world.dialogue.ui_binding.choice_uis.len(), 2);
        assert_eq!(
            rt.world.interact_prompt_ui.as_deref(),
            Some("InteractPrompt")
        );

        let re_hud = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "preset": "hud_minimal",
                "title": "UPDATED",
                "counters": [{ "name": "CellsLabel", "text": "CELLS 2/5" }]
            }),
            None,
        );
        assert!(re_hud.ok, "{:?}", re_hud.error);
        let panels = rt
            .world
            .ecs
            .query::<&flopr_core::EntityMeta>()
            .iter()
            .filter(|m| m.name == "HudPanel")
            .count();
        assert_eq!(panels, 1);
    }

    #[test]
    fn build_scene_blueprint_2d_and_3d_constructs_level() {
        let mut rt = EngineRuntime::new_headless();
        let bp3d = rt.execute_tool(
            "build_scene_blueprint",
            &json!({
                "clear_scene": true,
                "scene_name": "Blueprint3D",
                "view_mode": "3d",
                "scene_settings": { "env3d": { "preset": "daylight", "cloud_coverage": 0.45, "horizon_haze": 0.35 } },
                "terrain3d": {
                    "name": "Valley",
                    "preset": "rolling_hills",
                    "width": 60.0,
                    "depth": 60.0,
                    "resolution_x": 33,
                    "resolution_z": 33,
                    "height_scale": 4.0
                },
                "groups": [
                    {
                        "name": "Props",
                        "entities": [
                            {
                                "name": "CratesCluster",
                                "position": [4.0, 10.0, 4.0],
                                "mesh": { "kind": "cube", "size": [1.0, 1.0, 1.0] },
                                "snap_to_surface": true,
                                "auto_collider3d": true,
                                "children": [
                                    {
                                        "name": "CrateTopBeacon",
                                        "position": [0.0, 1.0, 0.0],
                                        "light3d": { "kind": "point", "color": [1.0, 0.7, 0.3], "intensity": 2.0, "range": 6.0 }
                                    }
                                ]
                            }
                        ]
                    }
                ],
                "scatter_groups": [
                    {
                        "name_prefix": "Rock",
                        "count": 4,
                        "bounds_min": [-20.0, -20.0],
                        "bounds_max": [20.0, 20.0],
                        "min_spacing": 4.0,
                        "snap_to_surface": true,
                        "template": { "mesh": { "kind": "cube", "size": [0.8, 0.6, 0.8] }, "auto_collider3d": true }
                    }
                ],
                "ui": {
                    "preset": "quest_hud",
                    "title": "SURVEY",
                    "summary_text": "Inspect the outpost crates"
                }
            }),
            None,
        );
        assert!(bp3d.ok, "{:?}", bp3d.error);
        assert!(rt.world.find_id_by_name("Valley").is_some());
        assert!(rt.world.find_id_by_name("CrateTopBeacon").is_some());
        assert!(rt.world.find_id_by_name("QuestPanel").is_some());
        assert_eq!(
            bp3d.result.get("scatter_spawned").and_then(|v| v.as_u64()),
            Some(4)
        );

        let bp2d = rt.execute_tool(
            "build_scene_blueprint",
            &json!({
                "clear_scene": true,
                "scene_name": "Blueprint2D",
                "view_mode": "2d",
                "tilemaps": [
                    {
                        "name": "LevelTiles",
                        "tile_size": [16.0, 16.0],
                        "solid": true,
                        "fill_rects": [
                            { "x0": -4, "y0": -2, "x1": 4, "y1": 0, "tile": 5 }
                        ],
                        "autotile": {
                            "nine_slice": [1, 2, 3, 4, 5, 6, 7, 8, 9],
                            "match_tiles": [5]
                        }
                    }
                ]
            }),
            None,
        );
        assert!(bp2d.ok, "{:?}", bp2d.error);
        assert_eq!(
            bp2d.result.get("tilemap_count").and_then(|v| v.as_u64()),
            Some(1)
        );
        let tm_id = rt.world.find_id_by_name("LevelTiles").unwrap();
        let tm_data = rt.world.get_entity_data(tm_id).unwrap();
        let tm = tm_data.tilemap.unwrap();
        assert_eq!(tm.tiles.get(&(-4, 0)), Some(&1));
        assert_eq!(tm.tiles.get(&(0, -1)), Some(&5));
        assert_eq!(tm.tiles.get(&(4, -2)), Some(&9));
    }

    #[test]
    fn build_ui_screen_adapts_layout_to_ui_archetype() {
        let mut rt = EngineRuntime::new_headless();

        let diegetic = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "clear_existing_ui": true,
                "preset": "title_menu",
                "title": "BRASS SHAFT",
                "subtitle": "Sublevel 04",
                "theme": {
                    "ui_archetype": "full_bleed_diegetic",
                    "heading_font": "assets/fonts/Display.ttf",
                    "font": "assets/fonts/Body.ttf"
                }
            }),
            None,
        );
        assert!(diegetic.ok, "{:?}", diegetic.error);
        assert_eq!(diegetic.result["ui_archetype"], "full_bleed_diegetic");
        let title_menu = rt
            .world
            .get_entity_data(rt.world.find_id_by_name("TitleMenu").unwrap())
            .unwrap();
        match title_menu.ui.unwrap().kind {
            flopr_core::UiKind::Panel {
                color,
                border_width,
                ..
            } => {
                assert!(color[3] <= 0.01, "diegetic title wrapper must be borderless/transparent");
                assert!(border_width <= 0.01);
            }
            other => panic!("expected Panel, got {other:?}"),
        }
        let actions = rt
            .world
            .get_entity_data(rt.world.find_id_by_name("TitleMenuActions").unwrap())
            .unwrap();
        assert!(matches!(actions.ui.unwrap().kind, flopr_core::UiKind::HBox { .. }));
        let play_btn = rt
            .world
            .get_entity_data(rt.world.find_id_by_name("PlayButton").unwrap())
            .unwrap();
        match play_btn.ui.unwrap().kind {
            flopr_core::UiKind::Button {
                color,
                hover_color,
                pressed_color,
                ..
            } => {
                assert_ne!(color, hover_color);
                assert!(pressed_color.is_some());
            }
            other => panic!("expected Button, got {other:?}"),
        }

        let poster = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "clear_existing_ui": true,
                "preset": "title_menu",
                "title": "DOCKYARD 17",
                "theme": { "ui_archetype": "editorial_poster" }
            }),
            None,
        );
        assert!(poster.ok, "{:?}", poster.error);
        assert!(rt.world.find_id_by_name("TitleMenuRule").is_some());
        let poster_root = rt
            .world
            .get_entity_data(rt.world.find_id_by_name("TitleMenu").unwrap())
            .unwrap()
            .ui
            .unwrap();
        assert_eq!(poster_root.anchor, flopr_core::UiAnchor::BottomLeft);
        if let flopr_core::UiKind::Panel {
            corner_radius,
            chamfer,
            ..
        } = poster_root.kind
        {
            assert_eq!(corner_radius, 0.0);
            assert_eq!(chamfer, 0.0);
        }

        let nineslice_warn = rt.execute_tool(
            "build_ui_screen",
            &json!({
                "clear_existing_ui": true,
                "preset": "hud_minimal",
                "theme": { "ui_archetype": "handcrafted_nineslice" }
            }),
            None,
        );
        assert!(nineslice_warn.ok);
        assert!(
            !nineslice_warn.result["archetype_warnings"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
