//! Authentic genre-specific `build_ui_screen` presets grounded in FloprEngine's game UI atlas.

use serde_json::{Value, json};

pub(crate) fn build_genre_preset_roots(preset: &str, args: &Value) -> Option<Vec<Value>> {
    let roots = match preset.to_ascii_lowercase().as_str() {
        "diegetic_prompt" => build_diegetic_prompt(args),
        "tactical_visor" => build_tactical_visor(args),
        "analog_terminal" => build_analog_terminal(args),
        "editorial_dialogue" => build_editorial_dialogue(args),
        "minimal_action_hud" => build_minimal_action_hud(args),
        "cozy_parchment_menu" => build_cozy_parchment_menu(args),
        "roguelike_card_bar" => build_roguelike_card_bar(args),
        _ => return None,
    };
    Some(roots)
}

fn build_diegetic_prompt(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("DiegeticPrompt");
    let key = args.get("key").and_then(Value::as_str).unwrap_or("E");
    let label = args
        .get("label")
        .or_else(|| args.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("Interact");
    let has_world_anchor = args.get("world_anchor_3d").is_some()
        || args.get("world_anchor_entity").is_some();
    let default_offset = if has_world_anchor {
        json!([0, 0])
    } else {
        json!([0, -72])
    };
    let mut node = json!({
        "name": root_name,
        "kind": "keycap",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("bottom_center"),
        "offset": args.get("offset").cloned().unwrap_or(default_offset),
        "size": [164, 34],
        "layer": 12,
        "key": key,
        "label": label,
        "bg_color": [0.11, 0.12, 0.14, 0.94],
        "border_color": [0.80, 0.74, 0.60, 0.96],
        "text_color": [0.95, 0.93, 0.88, 1.0],
        "font_size": 14,
        "text_shadow": { "offset": [0.0, 1.5], "color": [0.0, 0.0, 0.0, 0.78] },
        "letter_spacing": 0.6,
    });
    if let Some(pos) = args.get("world_anchor_3d") {
        node["world_anchor_3d"] = pos.clone();
    }
    if let Some(ent) = args.get("world_anchor_entity") {
        node["world_anchor_entity"] = ent.clone();
    }
    if let Some(off) = args.get("world_anchor_offset") {
        node["world_anchor_offset"] = off.clone();
    }
    vec![node]
}

fn build_tactical_visor(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("VisorTelemetry");
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("RIG // TELEMETRY");
    let val = args
        .get("health_bar")
        .and_then(|b| b.get("value"))
        .and_then(Value::as_f64)
        .unwrap_or(78.0);
    let max = args
        .get("health_bar")
        .and_then(|b| b.get("max"))
        .and_then(Value::as_f64)
        .unwrap_or(100.0);
    let shield_val = args.get("shield_value").and_then(Value::as_f64).unwrap_or(60.0);
    let ammo_text = args
        .get("status_text")
        .and_then(Value::as_str)
        .unwrap_or("24 / 96");

    let panel = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("bottom_left"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([22, -22])),
        "size": [276, 114],
        "layer": 6,
        "color": [0.07, 0.10, 0.12, 0.80],
        "border_color": [0.38, 0.49, 0.54, 0.92],
        "border_width": 1.5,
        "corner_radius": 0.0,
        "chamfer": 10.0,
        "children": [
            {
                "name": format!("{root_name}Header"),
                "kind": "label",
                "anchor": "top_left",
                "offset": [16, 10],
                "size": [160, 18],
                "text": title,
                "font_size": 11,
                "color": [0.95, 0.63, 0.16, 1.0],
                "letter_spacing": 1.8,
            },
            {
                "name": format!("{root_name}Ammo"),
                "kind": "label",
                "anchor": "top_right",
                "offset": [-16, 8],
                "size": [90, 22],
                "text": ammo_text,
                "font_size": 16,
                "align": "right",
                "color": [0.88, 0.94, 0.92, 1.0],
                "tabular_nums": true,
                "letter_spacing": 0.8,
            },
            {
                "name": format!("{root_name}HullBar"),
                "kind": "progress_bar",
                "anchor": "top_left",
                "offset": [16, 40],
                "size": [244, 16],
                "value": val,
                "max": max,
                "trail_value": (val / max.max(1.0) + 0.14).min(1.0),
                "trail_color": [0.95, 0.90, 0.78, 0.86],
                "fill_color": [0.28, 0.76, 0.74, 1.0],
                "bg_color": [0.04, 0.06, 0.08, 0.90],
                "segments": 8,
                "slant_deg": 12.0,
            },
            {
                "name": format!("{root_name}ShieldBar"),
                "kind": "progress_bar",
                "anchor": "top_left",
                "offset": [16, 66],
                "size": [200, 10],
                "value": shield_val,
                "max": 100.0,
                "fill_color": [0.95, 0.63, 0.16, 1.0],
                "bg_color": [0.04, 0.06, 0.08, 0.90],
                "segments": 5,
                "slant_deg": 12.0,
            },
            {
                "name": format!("{root_name}Hint"),
                "kind": "keycap",
                "anchor": "bottom_left",
                "offset": [16, -10],
                "size": [140, 22],
                "key": "R",
                "label": "RELOAD",
                "bg_color": [0.11, 0.15, 0.18, 0.94],
                "border_color": [0.46, 0.58, 0.63, 0.95],
                "text_color": [0.84, 0.92, 0.90, 1.0],
                "font_size": 11,
                "letter_spacing": 0.8,
            },
        ]
    });
    vec![panel]
}

fn build_analog_terminal(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("AnalogTerminal");
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("[ SYS // SECTOR 04 ]");
    let status = args
        .get("status_text")
        .and_then(Value::as_str)
        .unwrap_or("SIGNAL LOCKED  04:19:08");
    let signal = args.get("signal_value").and_then(Value::as_f64).unwrap_or(68.0);
    let phosphor = [0.94, 0.64, 0.18, 1.0];
    let dim = [0.46, 0.31, 0.09, 0.95];

    let panel = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("top_left"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([20, 20])),
        "size": [324, 132],
        "layer": 8,
        "color": [0.04, 0.035, 0.025, 0.95],
        "border_color": dim,
        "border_width": 1.5,
        "corner_radius": 0.0,
        "chamfer": 0.0,
        "children": [
            {
                "name": format!("{root_name}Title"),
                "kind": "label",
                "anchor": "top_left",
                "offset": [14, 12],
                "size": [296, 20],
                "text": title,
                "font_size": 14,
                "color": phosphor,
                "letter_spacing": 2.0,
                "text_shadow": { "offset": [0.0, 0.0], "color": [0.94, 0.64, 0.18, 0.35] },
            },
            {
                "name": format!("{root_name}Rule"),
                "kind": "panel",
                "anchor": "top_left",
                "offset": [14, 38],
                "size": [296, 2],
                "color": dim,
                "border_width": 0.0,
                "corner_radius": 0.0,
                "chamfer": 0.0,
            },
            {
                "name": format!("{root_name}Status"),
                "kind": "label",
                "anchor": "top_left",
                "offset": [14, 50],
                "size": [296, 22],
                "text": status,
                "font_size": 13,
                "color": phosphor,
                "tabular_nums": true,
                "letter_spacing": 1.0,
            },
            {
                "name": format!("{root_name}SignalBar"),
                "kind": "progress_bar",
                "anchor": "bottom_left",
                "offset": [14, -18],
                "size": [296, 16],
                "value": signal,
                "max": 100.0,
                "fill_color": phosphor,
                "bg_color": [0.10, 0.075, 0.03, 0.96],
                "segments": 12,
                "slant_deg": 0.0,
            },
        ]
    });
    vec![panel]
}

fn build_editorial_dialogue(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("EditorialDialogue");
    let speaker = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("ARCHIVIST");
    let body = args
        .get("subtitle")
        .and_then(Value::as_str)
        .unwrap_or("The corridor lights stopped humming three minutes ago. Check the breaker log.");
    let choice_count = args
        .get("choice_count")
        .and_then(Value::as_u64)
        .unwrap_or(2)
        .clamp(1, 4) as usize;

    let paper = [0.93, 0.90, 0.83, 1.0];
    let crimson = [0.84, 0.19, 0.16, 1.0];
    let ink = [0.06, 0.055, 0.065, 0.95];
    let brass = [0.76, 0.62, 0.34, 0.9];

    let panel_h = 166.0 + choice_count as f32 * 38.0;
    let mut children = vec![
        json!({
            "name": format!("{root_name}Speaker"),
            "kind": "label",
            "anchor": "top_left",
            "offset": [24, 18],
            "size": [340, 22],
            "text": speaker,
            "font_size": 14,
            "color": crimson,
            "letter_spacing": 2.6,
        }),
        json!({
            "name": format!("{root_name}Rule"),
            "kind": "panel",
            "anchor": "top_left",
            "offset": [24, 44],
            "size": [340, 2],
            "color": brass,
            "border_width": 0.0,
            "corner_radius": 0.0,
            "chamfer": 0.0,
        }),
        json!({
            "name": format!("{root_name}Body"),
            "kind": "label",
            "anchor": "top_left",
            "offset": [24, 58],
            "size": [340, 82],
            "text": body,
            "font_size": 15,
            "wrap": true,
            "color": paper,
            "text_shadow": { "offset": [0.0, 1.0], "color": [0.0, 0.0, 0.0, 0.7] },
        }),
    ];
    for idx in 0..choice_count {
        let y = 150.0 + idx as f32 * 38.0;
        children.push(json!({
            "name": format!("{root_name}Choice{idx}"),
            "kind": "button",
            "anchor": "top_left",
            "offset": [24, y],
            "size": [340, 30],
            "text": format!("{}.  Inspect response", idx + 1),
            "event": format!("dialogue_choice_{idx}"),
            "font_size": 13,
            "color": [0.11, 0.10, 0.12, 0.96],
            "hover_color": [0.22, 0.14, 0.14, 1.0],
            "border_color": [0.34, 0.29, 0.24, 0.9],
            "border_width": 1.0,
            "corner_radius": 0.0,
            "text_color": paper,
        }));
    }

    vec![json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("center_right"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([-28, 0])),
        "size": [388, panel_h],
        "layer": 14,
        "color": ink,
        "border_color": [0.28, 0.24, 0.22, 0.92],
        "border_width": 1.0,
        "corner_radius": 0.0,
        "chamfer": 0.0,
        "children": children,
    })]
}

fn build_minimal_action_hud(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("ActionHud");
    let hp = args
        .get("health_bar")
        .and_then(|b| b.get("value"))
        .and_then(Value::as_f64)
        .unwrap_or(72.0);
    let max_hp = args
        .get("health_bar")
        .and_then(|b| b.get("max"))
        .and_then(Value::as_f64)
        .unwrap_or(100.0);
    let score_text = args
        .get("status_text")
        .and_then(Value::as_str)
        .unwrap_or("00420");

    let top_left = json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("top_left"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([24, 22])),
        "size": [272, 64],
        "layer": 6,
        "color": [0.0, 0.0, 0.0, 0.0],
        "border_width": 0.0,
        "corner_radius": 0.0,
        "chamfer": 0.0,
        "children": [
            {
                "name": format!("{root_name}Hp"),
                "kind": "progress_bar",
                "anchor": "top_left",
                "offset": [6, 4],
                "size": [240, 16],
                "value": hp,
                "max": max_hp,
                "trail_value": (hp / max_hp.max(1.0) + 0.16).min(1.0),
                "trail_color": [0.96, 0.91, 0.78, 0.92],
                "fill_color": [0.86, 0.22, 0.20, 1.0],
                "bg_color": [0.07, 0.07, 0.09, 0.84],
                "segments": 5,
                "slant_deg": 18.0,
            },
            {
                "name": format!("{root_name}Stamina"),
                "kind": "progress_bar",
                "anchor": "top_left",
                "offset": [2, 26],
                "size": [196, 8],
                "value": 84.0,
                "max": 100.0,
                "fill_color": [0.34, 0.82, 0.56, 1.0],
                "bg_color": [0.07, 0.07, 0.09, 0.80],
                "segments": 0,
                "slant_deg": 18.0,
            },
            {
                "name": format!("{root_name}Counter"),
                "kind": "label",
                "anchor": "top_left",
                "offset": [4, 40],
                "size": [120, 22],
                "text": score_text,
                "font_size": 16,
                "color": [0.97, 0.96, 0.93, 1.0],
                "tabular_nums": true,
                "letter_spacing": 1.2,
                "text_outline": { "width": 1.5, "color": [0.04, 0.04, 0.06, 0.92] },
            },
        ]
    });

    let hint = json!({
        "name": format!("{root_name}DodgeHint"),
        "kind": "keycap",
        "anchor": "bottom_right",
        "offset": [-24, -22],
        "size": [132, 30],
        "layer": 6,
        "key": "Shift",
        "label": "DASH",
        "bg_color": [0.10, 0.11, 0.13, 0.90],
        "border_color": [0.76, 0.74, 0.68, 0.95],
        "text_color": [0.96, 0.95, 0.92, 1.0],
        "font_size": 12,
        "text_outline": { "width": 1.0, "color": [0.04, 0.04, 0.06, 0.85] },
    });

    vec![top_left, hint]
}

fn build_cozy_parchment_menu(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("ParchmentMenu");
    let title = args
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("HARBOR GARDEN");
    let labels: Vec<String> = args
        .get("buttons")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    v.as_str()
                        .map(ToString::to_string)
                        .or_else(|| v.get("text").and_then(Value::as_str).map(ToString::to_string))
                })
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["Play".into(), "Settings".into(), "Quit".into()]);

    let parchment = [0.94, 0.88, 0.76, 0.98];
    let umber = [0.38, 0.25, 0.15, 1.0];
    let ink = [0.20, 0.13, 0.08, 1.0];
    let ochre = [0.84, 0.69, 0.44, 1.0];
    let panel_h = 104.0 + labels.len() as f32 * 48.0;

    let mut children = vec![
        json!({
            "name": format!("{root_name}Title"),
            "kind": "label",
            "anchor": "top_center",
            "offset": [0, 22],
            "size": [276, 30],
            "text": title,
            "font_size": 22,
            "align": "center",
            "color": ink,
            "letter_spacing": 1.6,
        }),
        json!({
            "name": format!("{root_name}Rule"),
            "kind": "panel",
            "anchor": "top_center",
            "offset": [0, 58],
            "size": [232, 2],
            "color": umber,
            "border_width": 0.0,
            "corner_radius": 0.0,
            "chamfer": 0.0,
        }),
    ];
    for (idx, lbl) in labels.iter().enumerate() {
        let ev = lbl.to_ascii_lowercase().replace(' ', "_");
        children.push(json!({
            "name": format!("{root_name}Btn{idx}"),
            "kind": "button",
            "anchor": "top_center",
            "offset": [0, 76.0 + idx as f32 * 48.0],
            "size": [232, 38],
            "text": lbl,
            "event": format!("menu_{ev}"),
            "font_size": 15,
            "color": ochre,
            "hover_color": [0.76, 0.59, 0.34, 1.0],
            "border_color": umber,
            "border_width": 2.0,
            "corner_radius": 4.0,
            "text_color": ink,
        }));
    }

    vec![json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("center"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([0, 0])),
        "size": [324, panel_h],
        "layer": 16,
        "color": parchment,
        "border_color": umber,
        "border_width": 2.0,
        "corner_radius": 4.0,
        "chamfer": 0.0,
        "shadow_color": [0.12, 0.08, 0.04, 0.42],
        "shadow_offset": [0.0, 5.0],
        "children": children,
    })]
}

fn build_roguelike_card_bar(args: &Value) -> Vec<Value> {
    let root_name = args
        .get("root_name")
        .and_then(Value::as_str)
        .unwrap_or("CardBar");
    let slots = [
        ("1", "STRIKE", "12", [0.84, 0.27, 0.22, 1.0]),
        ("2", "PARRY", "08", [0.36, 0.56, 0.72, 1.0]),
        ("3", "SPARK", "04", [0.86, 0.67, 0.26, 1.0]),
        ("4", "RELIC", "01", [0.44, 0.74, 0.48, 1.0]),
    ];
    let slot_w = 112.0;
    let gap = 10.0;
    let pad = 12.0;
    let total_w = pad * 2.0 + slot_w * slots.len() as f32 + gap * (slots.len() - 1) as f32;

    let mut children = Vec::new();
    for (idx, (key, name, cost, accent)) in slots.iter().enumerate() {
        let sx = pad + idx as f32 * (slot_w + gap);
        children.push(json!({
            "name": format!("{root_name}Slot{idx}"),
            "kind": "panel",
            "anchor": "top_left",
            "offset": [sx, 10],
            "size": [slot_w, 72],
            "color": [0.11, 0.11, 0.14, 0.94],
            "border_color": accent,
            "border_width": 1.5,
            "corner_radius": 0.0,
            "chamfer": 6.0,
            "children": [
                {
                    "name": format!("{root_name}Key{idx}"),
                    "kind": "keycap",
                    "anchor": "top_left",
                    "offset": [8, 8],
                    "size": [26, 22],
                    "key": key,
                    "bg_color": [0.16, 0.16, 0.20, 0.98],
                    "border_color": accent,
                    "text_color": [0.95, 0.92, 0.85, 1.0],
                    "font_size": 11,
                },
                {
                    "name": format!("{root_name}Cost{idx}"),
                    "kind": "label",
                    "anchor": "top_right",
                    "offset": [-8, 9],
                    "size": [36, 18],
                    "text": cost,
                    "font_size": 12,
                    "align": "right",
                    "color": accent,
                    "tabular_nums": true,
                },
                {
                    "name": format!("{root_name}Verb{idx}"),
                    "kind": "label",
                    "anchor": "bottom_left",
                    "offset": [8, -10],
                    "size": [96, 18],
                    "text": name,
                    "font_size": 12,
                    "color": [0.95, 0.92, 0.85, 1.0],
                    "letter_spacing": 1.4,
                },
            ]
        }));
    }

    vec![json!({
        "name": root_name,
        "kind": "panel",
        "anchor": args.get("anchor").and_then(Value::as_str).unwrap_or("bottom_center"),
        "offset": args.get("offset").cloned().unwrap_or_else(|| json!([0, -18])),
        "size": [total_w, 92],
        "layer": 9,
        "color": [0.06, 0.06, 0.08, 0.86],
        "border_color": [0.32, 0.29, 0.24, 0.9],
        "border_width": 1.0,
        "corner_radius": 0.0,
        "chamfer": 8.0,
        "children": children,
    })]
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn all_seven_genre_presets_compile_and_pass_ui_layout_without_overlaps() {
        let presets = [
            "diegetic_prompt",
            "tactical_visor",
            "analog_terminal",
            "editorial_dialogue",
            "minimal_action_hud",
            "cozy_parchment_menu",
            "roguelike_card_bar",
        ];
        for preset in presets {
            let mut rt = EngineRuntime::new_headless();
            let build = rt.execute_tool(
                "build_ui_screen",
                &json!({
                    "preset": preset,
                    "clear_existing_ui": true,
                    "run_layout_check": true,
                }),
                None,
            );
            assert!(build.ok, "preset '{preset}' failed: {:?}", build.error);
            let layout = rt.execute_tool(
                "inspect_ui_layout",
                &json!({ "width": 1280, "height": 720 }),
                None,
            );
            assert!(
                layout.ok,
                "inspect_ui_layout failed for '{preset}': {:?}",
                layout.error
            );
            let parsed = layout.result;
            let overlaps = parsed
                .get("overlaps")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            assert_eq!(overlaps, 0, "preset '{preset}' has overlaps: {parsed}");
            let warnings = parsed
                .get("warnings")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            assert!(
                warnings.is_empty(),
                "preset '{preset}' produced layout warnings: {warnings:?}"
            );
        }
    }
}
