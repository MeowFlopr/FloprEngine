use crate::parse_helpers::{
    parse_color, parse_padding, parse_u32_pair, parse_ui_anchor, parse_ui_text_align, parse_vec2,
    parse_vec2_spacing, parse_vec3,
};
use crate::ui_transition_ms;
use flopr_core::{EntityData, UiKind, UiTextAlign, UiTextOutline, UiTextShadow};
use serde_json::Value;

fn parse_text_shadow(v: &Value) -> Option<UiTextShadow> {
    if v.is_null() {
        return None;
    }
    let obj = v.as_object()?;
    let mut shadow = UiTextShadow::default();
    if let Some(off) = obj.get("offset").and_then(parse_vec2) {
        shadow.offset = off;
    }
    if let Some(col) = obj.get("color").and_then(parse_color) {
        shadow.color = col;
    }
    Some(shadow)
}

fn parse_text_outline(v: &Value) -> Option<UiTextOutline> {
    if v.is_null() {
        return None;
    }
    let obj = v.as_object()?;
    let mut outline = UiTextOutline::default();
    if let Some(w) = obj.get("width").and_then(|v| v.as_f64()) {
        outline.width = (w as f32).max(0.0);
    }
    if let Some(col) = obj.get("color").and_then(parse_color) {
        outline.color = col;
    }
    Some(outline)
}

pub(crate) fn apply_ui_patch(data: &mut EntityData, ui_val: &Value) -> Result<(), String> {
        if ui_val.is_null() {
            data.ui = None;
        } else {
            let mut ui = data.ui.clone().unwrap_or_default();
            if let Some(anc) = ui_val.get("anchor").and_then(|v| v.as_str()) {
                ui.anchor = parse_ui_anchor(anc);
            }
            if let Some(off) = ui_val.get("offset").and_then(parse_vec2) {
                ui.offset = off;
            }
            if let Some(sz) = ui_val.get("size").and_then(parse_vec2) {
                ui.size = sz;
            }
            if let Some(layer) = ui_val.get("layer").and_then(|v| v.as_i64()) {
                ui.layer = layer as i32;
            }
            if let Some(vis) = ui_val.get("visible").and_then(|v| v.as_bool()) {
                ui.visible = vis;
            }
            if let Some(sfr) = ui_val.get("show_focus_ring").and_then(|v| v.as_bool()) {
                ui.show_focus_ring = sfr;
            }
            if let Some(fc) = ui_val.get("focus_color") {
                ui.focus_color = if fc.is_null() { None } else { parse_color(fc) };
            }
            if let Some(us) = ui_val.get("ui_scale").and_then(|v| v.as_f64()) {
                ui.ui_scale = us as f32;
            }
            if let Some(ms) = ui_val.get("transition_ms") {
                ui.transition_ms = ui_transition_ms(ms)?;
            }
            if let Some(ls) = ui_val.get("letter_spacing").and_then(|v| v.as_f64()) {
                ui.letter_spacing = ls as f32;
            }
            if let Some(ts) = ui_val.get("text_shadow") {
                ui.text_shadow = parse_text_shadow(ts);
            }
            if let Some(to) = ui_val.get("text_outline") {
                ui.text_outline = parse_text_outline(to);
            }
            if let Some(tn) = ui_val.get("tabular_nums").and_then(|v| v.as_bool()) {
                ui.tabular_nums = tn;
            }
            if let Some(wa) = ui_val.get("world_anchor_3d") {
                ui.world_anchor_3d = if wa.is_null() { None } else { parse_vec3(wa) };
            }
            if let Some(we) = ui_val.get("world_anchor_entity") {
                ui.world_anchor_entity = we
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string);
            }
            if let Some(wo) = ui_val.get("world_anchor_offset").and_then(parse_vec3) {
                ui.world_anchor_offset = wo;
            }
            let kind_name = ui_val.get("kind").and_then(|v| v.as_str());
            if let Some(kn) = kind_name {
                ui.kind = match kn.to_ascii_lowercase().as_str() {
                    "panel" => UiKind::Panel {
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.82]),
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.45, 0.50, 0.68, 1.0]),
                        border_width: ui_val
                            .get("border_width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(2.0) as f32,
                        corner_radius: ui_val
                            .get("corner_radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                        shadow_color: ui_val.get("shadow_color").and_then(parse_color),
                        shadow_offset: ui_val
                            .get("shadow_offset")
                            .and_then(parse_vec2)
                            .unwrap_or([0.0, 2.0]),
                        gradient_bottom_color: ui_val.get("gradient_bottom_color").and_then(parse_color),
                        chamfer: ui_val
                            .get("chamfer")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                    },
                    "progress_bar" | "progressbar" => UiKind::ProgressBar {
                        value: ui_val.get("value").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
                        max: ui_val.get("max").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32,
                        fill_color: ui_val
                            .get("fill_color")
                            .and_then(parse_color)
                            .unwrap_or([0.28, 0.85, 0.42, 1.0]),
                        bg_color: ui_val
                            .get("bg_color")
                            .and_then(parse_color)
                            .unwrap_or([0.16, 0.18, 0.24, 0.92]),
                        trail_value: ui_val
                            .get("trail_value")
                            .and_then(|v| v.as_f64())
                            .map(|f| (f as f32).clamp(0.0, 1.0)),
                        trail_color: ui_val
                            .get("trail_color")
                            .and_then(parse_color)
                            .unwrap_or([0.95, 0.90, 0.78, 0.85]),
                        segments: ui_val
                            .get("segments")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0)
                            .min(u16::MAX as u64) as u16,
                        slant_deg: ui_val
                            .get("slant_deg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                    },
                    "keycap" => UiKind::Keycap {
                        key: ui_val
                            .get("key")
                            .and_then(|v| v.as_str())
                            .unwrap_or("E")
                            .to_string(),
                        label: ui_val
                            .get("label")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        bg_color: ui_val
                            .get("bg_color")
                            .and_then(parse_color)
                            .unwrap_or([0.16, 0.17, 0.20, 0.96]),
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.62, 0.64, 0.68, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(15.0) as f32,
                    },
                    "button" => UiKind::Button {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Button")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([0.28, 0.24, 0.56, 1.0]),
                        hover_color: ui_val
                            .get("hover_color")
                            .and_then(parse_color)
                            .unwrap_or([0.40, 0.34, 0.78, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("ui_click")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                        corner_radius: ui_val
                            .get("corner_radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.0; 4]),
                        border_width: ui_val
                            .get("border_width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                        pressed_color: ui_val.get("pressed_color").and_then(parse_color),
                    },
                    "image" => UiKind::Image {
                        texture: ui_val
                            .get("texture")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        pixel_art: ui_val
                            .get("pixel_art")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        sheet_grid: ui_val
                            .get("sheet_grid")
                            .and_then(parse_u32_pair)
                            .unwrap_or([1, 1]),
                        frame: ui_val
                            .get("frame")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0) as u32,
                        nine_slice: parse_padding(ui_val.get("nine_slice")),
                    },
                    "hbox" => UiKind::HBox {
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0) as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                        align: ui_val
                            .get("align")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                            .unwrap_or_default(),
                        justify: ui_val
                            .get("justify")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                            .unwrap_or_default(),
                    },
                    "vbox" => UiKind::VBox {
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0) as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                        align: ui_val
                            .get("align")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                            .unwrap_or_default(),
                        justify: ui_val
                            .get("justify")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                            .unwrap_or_default(),
                    },
                    "margin" => UiKind::Margin {
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([12.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]),
                    },
                    "scroll" | "scroll_container" | "scrollcontainer" => UiKind::ScrollContainer {
                        scroll_y: ui_val.get("scroll_y").and_then(|v| v.as_f64()).unwrap_or(0.0)
                            as f32,
                        content_height: ui_val
                            .get("content_height")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(360.0) as f32,
                        spacing: ui_val.get("spacing").and_then(|v| v.as_f64()).unwrap_or(8.0)
                            as f32,
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.65]),
                    },
                    "grid" | "grid_container" | "gridcontainer" => UiKind::GridContainer {
                        columns: ui_val
                            .get("columns")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(2) as u32,
                        spacing: parse_vec2_spacing(ui_val.get("spacing"))
                            .unwrap_or([8.0, 8.0]),
                        padding: parse_padding(ui_val.get("padding")).unwrap_or([8.0; 4]),
                        bg_color: ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                            .unwrap_or([0.08, 0.10, 0.16, 0.65]),
                    },
                    "slider" => UiKind::Slider {
                        value: ui_val.get("value").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
                        min: ui_val.get("min").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                        max: ui_val.get("max").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        track_color: ui_val
                            .get("track_color")
                            .and_then(parse_color)
                            .unwrap_or([0.22, 0.25, 0.30, 0.95]),
                        fill_color: ui_val
                            .get("fill_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.65, 0.95, 1.0]),
                        knob_color: ui_val
                            .get("knob_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("slider_changed")
                            .to_string(),
                    },
                    "toggle" => UiKind::Toggle {
                        checked: ui_val
                            .get("checked")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        label: ui_val
                            .get("label")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Option")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        box_color: ui_val
                            .get("box_color")
                            .and_then(parse_color)
                            .unwrap_or([0.22, 0.25, 0.30, 0.95]),
                        check_color: ui_val
                            .get("check_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.85, 0.45, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("toggle_changed")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                    },
                    "text_input" | "textinput" => UiKind::TextInput {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        placeholder: ui_val
                            .get("placeholder")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Type here...")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        bg_color: ui_val
                            .get("bg_color")
                            .and_then(parse_color)
                            .unwrap_or([0.14, 0.16, 0.20, 0.95]),
                        border_color: ui_val
                            .get("border_color")
                            .and_then(parse_color)
                            .unwrap_or([0.35, 0.65, 0.95, 1.0]),
                        text_color: ui_val
                            .get("text_color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        event: ui_val
                            .get("event")
                            .and_then(|v| v.as_str())
                            .unwrap_or("input_submit")
                            .to_string(),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        max_len: ui_val
                            .get("max_len")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(128) as u32,
                    },
                    _ => UiKind::Label {
                        text: ui_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Label")
                            .to_string(),
                        font_size: ui_val
                            .get("font_size")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(16.0) as f32,
                        color: ui_val
                            .get("color")
                            .and_then(parse_color)
                            .unwrap_or([1.0, 1.0, 1.0, 1.0]),
                        font: ui_val
                            .get("font")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string),
                        align: ui_val
                            .get("align")
                            .and_then(|v| v.as_str())
                            .map(parse_ui_text_align)
                            .unwrap_or(UiTextAlign::Left),
                        wrap: ui_val
                            .get("wrap")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        visible_chars: ui_val
                            .get("visible_chars")
                            .and_then(|v| v.as_u64())
                            .map(|n| n as u32),
                        shadow_color: ui_val.get("shadow_color").and_then(parse_color),
                        shadow_offset: ui_val
                            .get("shadow_offset")
                            .and_then(parse_vec2)
                            .unwrap_or([0.0, 0.0]),
                        outline_color: ui_val.get("outline_color").and_then(parse_color),
                        outline_width: ui_val
                            .get("outline_width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0) as f32,
                    },
                };
            } else {
                match &mut ui.kind {
                    UiKind::Label {
                        text,
                        font_size,
                        color,
                        font,
                        align,
                        wrap,
                        visible_chars,
                        shadow_color,
                        shadow_offset,
                        outline_color,
                        outline_width,
                    } => {
                        if let Some(t) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = t.to_string();
                        }
                        if let Some(fsz) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = fsz as f32;
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(fval) = ui_val.get("font") {
                            *font = fval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(a) = ui_val.get("align").and_then(|v| v.as_str()) {
                            *align = parse_ui_text_align(a);
                        }
                        if let Some(w) = ui_val.get("wrap").and_then(|v| v.as_bool()) {
                            *wrap = w;
                        }
                        if let Some(vc) = ui_val.get("visible_chars") {
                            *visible_chars = if vc.is_null() {
                                None
                            } else {
                                vc.as_u64().map(|n| n as u32)
                            };
                        }
                        if let Some(sc) = ui_val.get("shadow_color") {
                            *shadow_color = if sc.is_null() { None } else { parse_color(sc) };
                        }
                        if let Some(so) = ui_val.get("shadow_offset").and_then(parse_vec2) {
                            *shadow_offset = so;
                        }
                        if let Some(oc) = ui_val.get("outline_color") {
                            *outline_color = if oc.is_null() { None } else { parse_color(oc) };
                        }
                        if let Some(ow) = ui_val.get("outline_width").and_then(|v| v.as_f64()) {
                            *outline_width = (ow as f32).max(0.0);
                        }
                    }
                    UiKind::ProgressBar {
                        value,
                        max,
                        fill_color,
                        bg_color,
                        trail_value,
                        trail_color,
                        segments,
                        slant_deg,
                    } => {
                        if let Some(v) = ui_val.get("value").and_then(|v| v.as_f64()) {
                            *value = v as f32;
                        }
                        if let Some(m) = ui_val.get("max").and_then(|v| v.as_f64()) {
                            *max = m as f32;
                        }
                        if let Some(c) = ui_val.get("fill_color").and_then(parse_color) {
                            *fill_color = c;
                        }
                        if let Some(c) = ui_val.get("bg_color").and_then(parse_color) {
                            *bg_color = c;
                        }
                        if let Some(tv) = ui_val.get("trail_value") {
                            *trail_value = if tv.is_null() {
                                None
                            } else {
                                tv.as_f64().map(|f| (f as f32).clamp(0.0, 1.0))
                            };
                        }
                        if let Some(tc) = ui_val.get("trail_color").and_then(parse_color) {
                            *trail_color = tc;
                        }
                        if let Some(seg) = ui_val.get("segments").and_then(|v| v.as_u64()) {
                            *segments = seg.min(u16::MAX as u64) as u16;
                        }
                        if let Some(sl) = ui_val.get("slant_deg").and_then(|v| v.as_f64()) {
                            *slant_deg = (sl as f32).clamp(-35.0, 35.0);
                        }
                    }
                    UiKind::Keycap {
                        key,
                        label,
                        bg_color,
                        border_color,
                        text_color,
                        font_size,
                    } => {
                        if let Some(k) = ui_val.get("key").and_then(|v| v.as_str()) {
                            *key = k.to_string();
                        }
                        if let Some(lv) = ui_val.get("label") {
                            *label = lv
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(c) = ui_val.get("bg_color").and_then(parse_color) {
                            *bg_color = c;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(fs) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = fs as f32;
                        }
                    }
                    UiKind::Panel {
                        color,
                        border_color,
                        border_width,
                        corner_radius,
                        texture,
                        pixel_art,
                        nine_slice,
                        shadow_color,
                        shadow_offset,
                        gradient_bottom_color,
                        chamfer,
                    } => {
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(bw) = ui_val.get("border_width").and_then(|v| v.as_f64()) {
                            *border_width = bw as f32;
                        }
                        if let Some(cr) = ui_val.get("corner_radius").and_then(|v| v.as_f64()) {
                            *corner_radius = cr as f32;
                        }
                        if let Some(tval) = ui_val.get("texture") {
                            *texture = tval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                        if let Some(sc) = ui_val.get("shadow_color") {
                            *shadow_color = if sc.is_null() { None } else { parse_color(sc) };
                        }
                        if let Some(so) = ui_val.get("shadow_offset").and_then(parse_vec2) {
                            *shadow_offset = so;
                        }
                        if let Some(gc) = ui_val.get("gradient_bottom_color") {
                            *gradient_bottom_color =
                                if gc.is_null() { None } else { parse_color(gc) };
                        }
                        if let Some(ch) = ui_val.get("chamfer").and_then(|v| v.as_f64()) {
                            *chamfer = ch as f32;
                        }
                    }
                    UiKind::Button {
                        text,
                        font_size,
                        color,
                        hover_color,
                        text_color,
                        event,
                        font,
                        texture,
                        pixel_art,
                        nine_slice,
                        corner_radius,
                        border_color,
                        border_width,
                        pressed_color,
                    } => {
                        if let Some(t) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = t.to_string();
                        }
                        if let Some(fsz) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = fsz as f32;
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(c) = ui_val.get("hover_color").and_then(parse_color) {
                            *hover_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                        if let Some(fval) = ui_val.get("font") {
                            *font = fval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(tval) = ui_val.get("texture") {
                            *texture = tval
                                .as_str()
                                .filter(|s| !s.trim().is_empty())
                                .map(ToString::to_string);
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                        if let Some(cr) = ui_val.get("corner_radius").and_then(|v| v.as_f64()) {
                            *corner_radius = cr as f32;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(bw) = ui_val.get("border_width").and_then(|v| v.as_f64()) {
                            *border_width = bw as f32;
                        }
                        if let Some(pc) = ui_val.get("pressed_color") {
                            *pressed_color = if pc.is_null() { None } else { parse_color(pc) };
                        }
                    }
                    UiKind::Image {
                        texture,
                        color,
                        pixel_art,
                        sheet_grid,
                        frame,
                        nine_slice,
                    } => {
                        if let Some(t) = ui_val.get("texture").and_then(|v| v.as_str()) {
                            *texture = t.to_string();
                        }
                        if let Some(c) = ui_val.get("color").and_then(parse_color) {
                            *color = c;
                        }
                        if let Some(pa) = ui_val.get("pixel_art").and_then(|v| v.as_bool()) {
                            *pixel_art = pa;
                        }
                        if let Some(sg) = ui_val.get("sheet_grid").and_then(parse_u32_pair) {
                            *sheet_grid = sg;
                        }
                        if let Some(fr) = ui_val.get("frame").and_then(|v| v.as_u64()) {
                            *frame = fr as u32;
                        }
                        if let Some(ns_val) = ui_val.get("nine_slice") {
                            *nine_slice = if ns_val.is_null() {
                                None
                            } else {
                                parse_padding(Some(ns_val))
                            };
                        }
                    }
                    UiKind::HBox {
                        spacing,
                        padding,
                        bg_color,
                        align,
                        justify,
                    }
                    | UiKind::VBox {
                        spacing,
                        padding,
                        bg_color,
                        align,
                        justify,
                    } => {
                        if let Some(s) = ui_val.get("spacing").and_then(|v| v.as_f64()) {
                            *spacing = s as f32;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                        if let Some(a) = ui_val
                            .get("align")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                        {
                            *align = a;
                        }
                        if let Some(j) = ui_val
                            .get("justify")
                            .and_then(|v| v.as_str())
                            .and_then(flopr_core::UiAlign::from_str_loose)
                        {
                            *justify = j;
                        }
                    }
                    UiKind::Margin { padding, bg_color } => {
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::ScrollContainer {
                        scroll_y,
                        content_height,
                        spacing,
                        padding,
                        bg_color,
                    } => {
                        if let Some(v) = ui_val.get("scroll_y").and_then(|v| v.as_f64()) {
                            *scroll_y = v as f32;
                        }
                        if let Some(v) = ui_val.get("content_height").and_then(|v| v.as_f64()) {
                            *content_height = v as f32;
                        }
                        if let Some(s) = ui_val.get("spacing").and_then(|v| v.as_f64()) {
                            *spacing = s as f32;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::GridContainer {
                        columns,
                        spacing,
                        padding,
                        bg_color,
                    } => {
                        if let Some(col) = ui_val.get("columns").and_then(|v| v.as_u64()) {
                            *columns = col.max(1) as u32;
                        }
                        if let Some(sp) = parse_vec2_spacing(ui_val.get("spacing")) {
                            *spacing = sp;
                        }
                        if let Some(p) = parse_padding(ui_val.get("padding")) {
                            *padding = p;
                        }
                        if let Some(c) = ui_val
                            .get("bg_color")
                            .or_else(|| ui_val.get("color"))
                            .and_then(parse_color)
                        {
                            *bg_color = c;
                        }
                    }
                    UiKind::Slider {
                        value,
                        min,
                        max,
                        track_color,
                        fill_color,
                        knob_color,
                        event,
                    } => {
                        if let Some(v) = ui_val.get("value").and_then(|v| v.as_f64()) {
                            *value = v as f32;
                        }
                        if let Some(v) = ui_val.get("min").and_then(|v| v.as_f64()) {
                            *min = v as f32;
                        }
                        if let Some(v) = ui_val.get("max").and_then(|v| v.as_f64()) {
                            *max = v as f32;
                        }
                        if let Some(c) = ui_val.get("track_color").and_then(parse_color) {
                            *track_color = c;
                        }
                        if let Some(c) = ui_val.get("fill_color").and_then(parse_color) {
                            *fill_color = c;
                        }
                        if let Some(c) = ui_val.get("knob_color").and_then(parse_color) {
                            *knob_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                    }
                    UiKind::Toggle {
                        checked,
                        label,
                        font_size,
                        box_color,
                        check_color,
                        text_color,
                        event,
                        ..
                    } => {
                        if let Some(b) = ui_val.get("checked").and_then(|v| v.as_bool()) {
                            *checked = b;
                        }
                        if let Some(s) = ui_val.get("label").and_then(|v| v.as_str()) {
                            *label = s.to_string();
                        }
                        if let Some(v) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = v as f32;
                        }
                        if let Some(c) = ui_val.get("box_color").and_then(parse_color) {
                            *box_color = c;
                        }
                        if let Some(c) = ui_val.get("check_color").and_then(parse_color) {
                            *check_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                    }
                    UiKind::TextInput {
                        text,
                        placeholder,
                        font_size,
                        bg_color,
                        border_color,
                        text_color,
                        event,
                        max_len,
                        ..
                    } => {
                        if let Some(s) = ui_val.get("text").and_then(|v| v.as_str()) {
                            *text = s.to_string();
                        }
                        if let Some(s) = ui_val.get("placeholder").and_then(|v| v.as_str()) {
                            *placeholder = s.to_string();
                        }
                        if let Some(v) = ui_val.get("font_size").and_then(|v| v.as_f64()) {
                            *font_size = v as f32;
                        }
                        if let Some(c) = ui_val.get("bg_color").and_then(parse_color) {
                            *bg_color = c;
                        }
                        if let Some(c) = ui_val.get("border_color").and_then(parse_color) {
                            *border_color = c;
                        }
                        if let Some(c) = ui_val.get("text_color").and_then(parse_color) {
                            *text_color = c;
                        }
                        if let Some(e) = ui_val.get("event").and_then(|v| v.as_str()) {
                            *event = e.to_string();
                        }
                        if let Some(m) = ui_val.get("max_len").and_then(|v| v.as_u64()) {
                            *max_len = m.max(1) as u32;
                        }
                    }
                }
            }
            data.ui = Some(ui);
        }
    Ok(())
}
