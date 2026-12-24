use crate::validate3d;
use flopr_core::{
    Collider2D, ColliderShape2D, EngineWorld, EntityData, EntityMeta, ScriptValue, UiAnchor,
    UiKind, UiTextAlign, ViewMode, collide_aabb_aabb_2d, collide_circle_aabb_2d,
    collide_circle_circle_2d, collide_circle_obb_2d, collide_obb_obb_2d, normalize_rel_path,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) fn json_to_script_value(v: &Value) -> ScriptValue {
    if let Some(b) = v.as_bool() {
        ScriptValue::Bool(b)
    } else if let Some(i) = v.as_i64() {
        ScriptValue::Int(i)
    } else if let Some(f) = v.as_f64() {
        ScriptValue::Float(f)
    } else if let Some(s) = v.as_str() {
        ScriptValue::String(s.to_string())
    } else if let Some(arr) = v.as_array() {
        ScriptValue::Array(arr.iter().map(json_to_script_value).collect())
    } else if let Some(obj) = v.as_object() {
        let mut map = BTreeMap::new();
        for (k, val) in obj {
            map.insert(k.clone(), json_to_script_value(val));
        }
        ScriptValue::Map(map)
    } else {
        ScriptValue::String(v.to_string())
    }
}

pub(crate) fn script_value_to_json(v: &ScriptValue) -> Value {
    match v {
        ScriptValue::Float(x) => json!(x),
        ScriptValue::Int(x) => json!(x),
        ScriptValue::Bool(x) => json!(x),
        ScriptValue::String(s) => json!(s),
        ScriptValue::Array(items) => Value::Array(items.iter().map(script_value_to_json).collect()),
        ScriptValue::Map(entries) => {
            let mut obj = serde_json::Map::new();
            for (k, val) in entries {
                obj.insert(k.clone(), script_value_to_json(val));
            }
            Value::Object(obj)
        }
    }
}

pub(crate) fn script_map_to_json(map: &BTreeMap<String, ScriptValue>) -> Value {
    let mut obj = serde_json::Map::new();
    for (k, v) in map {
        obj.insert(k.clone(), script_value_to_json(v));
    }
    Value::Object(obj)
}

pub(crate) fn parse_sfx_spec_from_args(args: &Value) -> Result<flopr_sfx::SfxSpec, String> {
    let mut obj = args
        .as_object()
        .cloned()
        .ok_or_else(|| String::from("Arguments must be a JSON object"))?;
    if let Some(preset_str) = obj.get("preset").and_then(|v| v.as_str()).map(str::to_string) {
        let mut preset_obj = serde_json::Map::new();
        preset_obj.insert(String::from("kind"), Value::String(preset_str));
        for key in [
            "style",
            "duration",
            "pitch_hz",
            "intensity",
            "metallic",
            "surface",
        ] {
            if let Some(val) = obj.get(key)
                && !val.is_null()
            {
                preset_obj.insert(String::from(key), val.clone());
            }
        }
        obj.insert(String::from("preset"), Value::Object(preset_obj));
    }
    serde_json::from_value(Value::Object(obj)).map_err(|e| format!("Invalid sfx spec: {e}"))
}

pub(crate) fn parse_music_spec_from_args(args: &Value) -> Result<flopr_music::MusicSpec, String> {
    let mut obj = args
        .as_object()
        .cloned()
        .ok_or_else(|| String::from("Arguments must be a JSON object"))?;
    if let Some(preset_str) = obj
        .get("preset")
        .and_then(|v| v.as_str())
        .map(str::to_string)
    {
        let mut preset_obj = serde_json::Map::new();
        preset_obj.insert(String::from("kind"), Value::String(preset_str));
        for key in ["bpm", "root", "scale", "bars", "energy"] {
            if let Some(val) = obj.get(key)
                && !val.is_null()
            {
                preset_obj.insert(String::from(key), val.clone());
            }
        }
        obj.insert(String::from("preset"), Value::Object(preset_obj));
    }
    serde_json::from_value(Value::Object(obj)).map_err(|e| format!("Invalid music spec: {e}"))
}

pub(crate) fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing string argument '{key}'"))
}


pub(crate) fn resolve_target_id(world: &EngineWorld, args: &Value) -> Result<u64, String> {
    if let Some(id) = args.get("id").and_then(|v| v.as_u64()) {
        return Ok(id);
    }
    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
        return world
            .find_id_by_name(name)
            .ok_or_else(|| format!("Entity named '{name}' not found"));
    }
    Err(String::from("Provide either 'id' or 'name'"))
}

pub(crate) fn parse_view_mode(raw: Option<&str>) -> ViewMode {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("3d") | Some("mode3d") => ViewMode::Mode3D,
        _ => ViewMode::Mode2D,
    }
}

pub(crate) fn parse_vec3(v: &Value) -> Option<[f32; 3]> {
    let arr = v.as_array()?;
    if arr.len() >= 3 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
        ])
    } else if arr.len() == 2 {
        Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32, 0.0])
    } else {
        None
    }
}

pub(crate) fn parse_vec2(v: &Value) -> Option<[f32; 2]> {
    let arr = v.as_array()?;
    if arr.len() >= 2 {
        Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
    } else {
        None
    }
}

pub(crate) fn parse_u32_pair(v: &Value) -> Option<[u32; 2]> {
    let arr = v.as_array()?;
    if arr.len() >= 2 {
        Some([
            arr[0].as_u64()?.max(1) as u32,
            arr[1].as_u64()?.max(1) as u32,
        ])
    } else {
        None
    }
}

pub(crate) fn parse_color(v: &Value) -> Option<[f32; 4]> {
    let arr = v.as_array()?;
    if arr.len() >= 4 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            arr[3].as_f64()? as f32,
        ])
    } else if arr.len() == 3 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            1.0,
        ])
    } else {
        None
    }
}

pub(crate) fn parse_vec2_spacing(v: Option<&Value>) -> Option<[f32; 2]> {
    let val = v?;
    if let Some(n) = val.as_f64() {
        return Some([n as f32, n as f32]);
    }
    let arr = val.as_array()?;
    if arr.len() >= 2 {
        Some([arr[0].as_f64()? as f32, arr[1].as_f64()? as f32])
    } else {
        None
    }
}

pub(crate) fn parse_padding(v: Option<&Value>) -> Option<[f32; 4]> {
    let val = v?;
    if let Some(n) = val.as_f64() {
        return Some([n as f32; 4]);
    }
    let arr = val.as_array()?;
    if arr.len() >= 4 {
        Some([
            arr[0].as_f64()? as f32,
            arr[1].as_f64()? as f32,
            arr[2].as_f64()? as f32,
            arr[3].as_f64()? as f32,
        ])
    } else if arr.len() >= 2 {
        let h = arr[0].as_f64()? as f32;
        let vt = arr[1].as_f64()? as f32;
        Some([h, vt, h, vt])
    } else {
        None
    }
}

pub(crate) fn parse_ui_text_align(s: &str) -> UiTextAlign {
    match s.trim().to_ascii_lowercase().as_str() {
        "center" | "middle" => UiTextAlign::Center,
        "right" | "end" => UiTextAlign::Right,
        _ => UiTextAlign::Left,
    }
}

pub(crate) fn parse_ui_anchor(s: &str) -> UiAnchor {
    match s.to_ascii_lowercase().as_str() {
        "top_center" | "topcenter" => UiAnchor::TopCenter,
        "top_right" | "topright" => UiAnchor::TopRight,
        "center_left" | "centerleft" => UiAnchor::CenterLeft,
        "center" => UiAnchor::Center,
        "center_right" | "centerright" => UiAnchor::CenterRight,
        "bottom_left" | "bottomleft" => UiAnchor::BottomLeft,
        "bottom_center" | "bottomcenter" => UiAnchor::BottomCenter,
        "bottom_right" | "bottomright" => UiAnchor::BottomRight,
        _ => UiAnchor::TopLeft,
    }
}


pub(crate) fn suffixed_asset_rel(rel: &str, suffix: &str) -> String {
    let p = Path::new(rel);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("art");
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let file = format!("{stem}{suffix}.{ext}");
    match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            format!("{}/{file}", parent.to_string_lossy().replace('\\', "/"))
        }
        _ => file,
    }
}

pub(crate) fn asset_exists_in_world(world: &EngineWorld, rel: &str) -> bool {
    let norm = normalize_rel_path(rel);
    if norm.is_empty() {
        return true;
    }
    if let Some(pack) = &world.asset_pack
        && pack.read_bytes(&norm).is_some()
    {
        return true;
    }
    if let Some(root) = &world.project_root {
        return root.join(&norm).is_file();
    }
    false
}

pub(crate) fn validate_entity_assets(
    assets_3d: &mut validate3d::Audit3D,
    ent: &EntityData,
    owner: &str,
    world: &EngineWorld,
    errors: &mut Vec<String>,
) {
    assets_3d.entity(world, ent, owner, errors);
    if let Some(sp) = &ent.sprite {
        if let Some(tex) = &sp.texture {
            let t = tex.trim();
            if !t.is_empty() && !validate3d::texture_exists(world, t) {
                errors.push(format!("{owner}: missing sprite texture '{t}'"));
            }
        }
        if let Some(sh) = &sp.shader {
            let s = sh.trim();
            if !s.is_empty() && !s.starts_with("builtin:") && !asset_exists_in_world(world, s) {
                errors.push(format!("{owner}: missing sprite shader '{s}'"));
            }
        }
    }
    if let Some(tm) = &ent.tilemap
        && let Some(ts) = &tm.tileset
    {
        let t = ts.trim();
        if !t.is_empty() && !validate3d::texture_exists(world, t) {
            errors.push(format!("{owner}: missing tilemap tileset '{t}'"));
        }
    }
    if let Some(em) = &ent.particles
        && let Some(tex) = &em.texture
    {
        let t = tex.trim();
        if !t.is_empty() && !validate3d::texture_exists(world, t) {
            errors.push(format!("{owner}: missing particle texture '{t}'"));
        }
    }
    if let Some(ui) = &ent.ui {
        match &ui.kind {
            UiKind::Panel { texture, .. } | UiKind::Button { texture, .. } => {
                if let Some(tex) = texture {
                    let t = tex.trim();
                    if !t.is_empty() && !validate3d::texture_exists(world, t) {
                        errors.push(format!("{owner}: missing UI texture '{t}'"));
                    }
                }
            }
            UiKind::Image { texture, .. } => {
                let t = texture.trim();
                if !t.is_empty() && !validate3d::texture_exists(world, t) {
                    errors.push(format!("{owner}: missing UI image texture '{t}'"));
                }
            }
            _ => {}
        }
        match &ui.kind {
            UiKind::Label { font, .. }
            | UiKind::Button { font, .. }
            | UiKind::Toggle { font, .. }
            | UiKind::TextInput { font, .. } => {
                if let Some(f) = font {
                    let t = f.trim();
                    if !t.is_empty() && t != "system" && !asset_exists_in_world(world, t) {
                        errors.push(format!("{owner}: missing UI font '{t}'"));
                    }
                }
            }
            _ => {}
        }
    }
    for sc in ent.all_scripts() {
        let p = sc.path.trim();
        if !p.is_empty() && !asset_exists_in_world(world, p) {
            errors.push(format!("{owner}: missing script '{p}'"));
        }
    }
}

pub(crate) fn collect_initial_collider_overlaps(world: &EngineWorld) -> Vec<(String, String)> {
    struct BodyInfo {
        id: u64,
        name: String,
        center: [f32; 2],
        he: [f32; 2],
        circle_r: Option<f32>,
        cos: f32,
        sin: f32,
        is_rot: bool,
        is_static: bool,
        layer: u32,
        mask: u32,
    }
    let mut bodies = Vec::new();
    for (meta, col) in world.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
        if col.is_trigger || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let wt = world.world_transform(meta.id);
        let rot_rad = wt.rotation_deg[2].to_radians();
        let (sin, cos) = rot_rad.sin_cos();
        let is_rot = matches!(col.shape, ColliderShape2D::Box) && rot_rad.abs() > 1e-4;
        let ox = col.offset[0] * wt.scale[0];
        let oy = col.offset[1] * wt.scale[1];
        let world_off = if rot_rad.abs() > 1e-4 {
            [ox * cos - oy * sin, ox * sin + oy * cos]
        } else {
            [ox, oy]
        };
        let circle_r = match col.shape {
            ColliderShape2D::Box => None,
            ColliderShape2D::Circle { radius } => {
                Some((radius * wt.scale[0].abs().max(wt.scale[1].abs())).max(0.5))
            }
        };
        bodies.push(BodyInfo {
            id: meta.id,
            name: meta.name.clone(),
            center: [wt.position[0] + world_off[0], wt.position[1] + world_off[1]],
            he: [
                col.half_extents[0] * wt.scale[0].abs(),
                col.half_extents[1] * wt.scale[1].abs(),
            ],
            circle_r,
            cos,
            sin,
            is_rot,
            is_static: col.is_static,
            layer: col.layer,
            mask: col.mask,
        });
    }
    bodies.sort_by_key(|b| b.id);
    let mut overlaps = Vec::new();
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let a = &bodies[i];
            let b = &bodies[j];
            if a.is_static && b.is_static {
                continue;
            }
            if (a.layer & b.mask) == 0 || (b.layer & a.mask) == 0 {
                continue;
            }
            let hit = match (a.circle_r, b.circle_r) {
                (Some(ra), Some(rb)) => collide_circle_circle_2d(a.center, ra, b.center, rb),
                (Some(ra), None) => {
                    if b.is_rot {
                        collide_circle_obb_2d(a.center, ra, b.center, b.he, b.cos, b.sin)
                    } else {
                        collide_circle_aabb_2d(a.center, ra, b.center, b.he)
                    }
                }
                (None, Some(rb)) => {
                    let h = if a.is_rot {
                        collide_circle_obb_2d(b.center, rb, a.center, a.he, a.cos, a.sin)
                    } else {
                        collide_circle_aabb_2d(b.center, rb, a.center, a.he)
                    };
                    h.map(|(n, d)| ([-n[0], -n[1]], d))
                }
                (None, None) => {
                    if !a.is_rot && !b.is_rot {
                        collide_aabb_aabb_2d(a.center, a.he, b.center, b.he)
                    } else {
                        collide_obb_obb_2d(
                            a.center, a.he, a.cos, a.sin, b.center, b.he, b.cos, b.sin,
                        )
                    }
                }
            };
            if let Some((_, depth)) = hit
                && depth > 0.5
            {
                overlaps.push((a.name.clone(), b.name.clone()));
            }
        }
    }
    overlaps
}

pub(crate) fn entity_summary_json(e: &EntityData) -> Value {
    let mut components: Vec<&'static str> = Vec::new();
    if e.sprite.is_some() { components.push("sprite"); }
    if e.animation.is_some() { components.push("animation"); }
    if e.tilemap.is_some() { components.push("tilemap"); }
    if e.particles.is_some() { components.push("particles"); }
    if e.ui.is_some() { components.push("ui"); }
    if e.mesh.is_some() { components.push("mesh"); }
    if e.terrain3d.is_some() { components.push("terrain3d"); }
    if e.material3d.is_some() { components.push("material3d"); }
    if e.light3d.is_some() { components.push("light3d"); }
    if e.billboard3d.is_some() { components.push("billboard3d"); }
    if e.particles3d.is_some() { components.push("particles3d"); }
    if e.animator3d.is_some() { components.push("animator3d"); }
    if e.collider3d.is_some() { components.push("collider3d"); }
    if e.rigidbody3d.is_some() { components.push("rigidbody3d"); }
    if e.character3d.is_some() { components.push("character3d"); }
    if e.platformer2d.is_some() { components.push("platformer2d"); }
    if e.topdown2d.is_some() { components.push("topdown2d"); }
    if e.third_person3d.is_some() { components.push("third_person3d"); }
    if e.interactable.is_some() { components.push("interactable"); }
    if e.dialogue.is_some() { components.push("dialogue"); }
    if e.quest_tracker.is_some() { components.push("quest_tracker"); }
    if e.velocity.is_some() { components.push("velocity"); }
    if e.collider2d.is_some() { components.push("collider2d"); }
    if e.rigidbody2d.is_some() { components.push("rigidbody2d"); }
    if e.camera.is_some() { components.push("camera"); }
    if e.light2d.is_some() { components.push("light2d"); }
    if e.anim_player.is_some() { components.push("anim_player"); }
    if e.script.is_some() { components.push("script"); }
    json!({
        "id": e.id,
        "name": e.name,
        "tag": e.tag,
        "active": e.active,
        "parent": e.parent,
        "position": e.transform.position,
        "rotation_deg": e.transform.rotation_deg,
        "scale": e.transform.scale,
        "components": components,
    })
}

