//! Sectioned reference docs for the `get_engine_api` MCP tool.

use crate::{composite, gameplay, playtest, plugin_tools, tools3d, tools_video};
use flopr_core::{default_input_map, search_surface_presets};
use flopr_script::rhai_api_reference;
use serde_json::{Value, json};

pub(crate) fn build_engine_api(section: Option<&str>) -> Value {
    let key = section
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| String::from("overview"));

    match key.as_str() {
        "overview" => overview_section(),
        "2d" => section_2d(),
        "3d" => section_3d(),
        "rhai" => section_rhai(),
        "model3d" => section_model3d(),
        "ui" => section_ui(),
        "materials" => section_materials(),
        "floorplan" => section_floorplan(),
        "video" => section_video(),
        "all" => section_all(),
        other => json!({
            "error": format!("Unknown get_engine_api section '{other}'"),
            "available_sections": available_sections(),
        }),
    }
}

fn available_sections() -> Value {
    json!([
        "overview",
        "2d",
        "3d",
        "rhai",
        "model3d",
        "ui",
        "materials",
        "floorplan",
        "video",
        "all"
    ])
}

fn overview_section() -> Value {
    json!({
        "section": "overview",
        "sections": {
            "2d": "Sprite, animation, tilemap, particles, collider2d, rigidbody2d, light2d, anim_player, pixel/art generators",
            "3d": "Mesh, terrain3d, light3d, billboard3d, particles3d, animator3d, reflection_probe3d, decal3d, collider3d, rigidbody3d, character3d, joint3d, env3d",
            "rhai": "Rhai callbacks, entity/input/physics/UI/audio APIs, default_input_map, example script",
            "model3d": "generate_model3d Rhai .model3d.rhai DSL, declarative parts/SDF nodes, skeleton/animations, previews",
            "ui": "UI anchors, widget kinds/fields, build_ui_screen, inspect_ui_layout",
            "materials": "Material3D PBR fields, merge modes, UV metric tiling, calibrated surface presets",
            "floorplan": "plan_floorplan_3d / build_floorplan_3d schema, shared walls, doors, prop anchors, NavGrid3D",
            "video": "create_sequence, evaluate_sequence, export_video timeline DSL",
            "all": "Legacy full reference dump"
        },
        "conventions": {
            "color_space": "Stored component/UI/light colors are sRGB [0..1]; converted to linear once on GPU upload.",
            "coordinates": "3D is right-handed Y-up meters (+Y up, +Z front). 2D is pixels (+Y up).",
            "auto_collider3d": "Defaults to is_static: true unless a dynamic/kinematic rigidbody3d is present.",
            "moving_platform_2d": "Use set_position_2d with velocity: null and is_static/is_kinematic collider, OR Velocity without set_position_2d.",
            "batching": "Use run_batch for multi-op round-trips, spawn_entities/update_entities for bulk entity edits.",
            "write_script": "Requires { path, source }."
        },
        "tool_groups": {
            "project": ["open_project", "create_project", "get_project_info", "list_files", "set_project_settings", "validate_project", "export_game"],
            "scene": ["load_scene", "save_scene", "save_prefab", "spawn_prefab", "set_view_mode", "set_scene_settings", "build_scene_blueprint"],
            "entities": ["query_entities", "spawn_entity", "spawn_entities", "update_entity", "update_entities", "despawn_entity", "set_tiles", "scatter_entities", "run_batch"],
            "assets": ["generate_pixel_sprite", "generate_art", "generate_model3d", "generate_sfx", "generate_music", "list_plugins", "spawn_plugin_prefab"],
            "verify": ["read_script", "write_script", "step_simulation", "simulate_input", "run_input_sequence", "set_play_state", "screenshot", "inspect_ui_layout", "inspect_scene_layout", "inspect_models", "inspect_materials", "compare_lighting", "audit_slop", "verify_playtest", "get_logs"],
            "video": ["create_sequence", "evaluate_sequence", "export_video"],
            "full_toolset_only": ["set_story_bible", "set_pacing_spec", "simulate_pacing", "list_env_kit", "spawn_env_kit_piece", "list_surface_presets"]
        }
    })
}

fn ui_schema_json() -> Value {
    json!({
        "anchor": "top_left|top_center|top_right|center_left|center|center_right|bottom_left|bottom_center|bottom_right",
        "offset": "[x, y]",
        "size": "[w, h]",
        "layer": "i32",
        "visible": "bool",
        "show_focus_ring": "bool",
        "focus_color": "[r, g, b, a]",
        "ui_scale": "f32 (default 1.0)",
        "transition_ms": "u16 (0 instant; ui_reduced_motion global skips built-in motion)",
        "letter_spacing": "f32 (logical px tracking, default 0.0)",
        "text_shadow": "{ offset: [x,y], color: [r,g,b,a] } | null",
        "text_outline": "{ width: f32, color: [r,g,b,a] } | null",
        "tabular_nums": "bool (fixed digit advance for jitter-free counters)",
        "world_anchor_3d": "[x, y, z] | null (projected to screen in Mode3D)",
        "world_anchor_entity": "string | null (entity ID or name tracked in Mode3D)",
        "world_anchor_offset": "[x, y, z] (default [0, 0, 0])",
        "kind": "panel|label|progress_bar|keycap|button|image|hbox|vbox|margin|scroll_container|grid_container|slider|toggle|text_input",
        "label_fields": { "text": "string", "font_size": "f32", "color": "[r,g,b,a]", "font": "string|null", "align": "left|center|right", "wrap": "bool", "visible_chars": "u32|null", "shadow_color": "[r,g,b,a]|null", "shadow_offset": "[x,y]", "outline_color": "[r,g,b,a]|null", "outline_width": "f32" },
        "panel_fields": { "color": "[r,g,b,a]", "gradient_bottom_color": "[r,g,b,a]|null", "border_color": "[r,g,b,a]", "border_width": "f32", "corner_radius": "f32", "chamfer": "f32", "texture": "string|null", "pixel_art": "bool", "nine_slice": "[l,t,r,b]|null", "shadow_color": "[r,g,b,a]|null", "shadow_offset": "[x,y]" },
        "progress_bar_fields": { "value": "f32", "max": "f32", "fill_color": "[r,g,b,a]", "bg_color": "[r,g,b,a]", "trail_value": "f32|null (0..1)", "trail_color": "[r,g,b,a]", "segments": "u16 (0 smooth, >1 notched)", "slant_deg": "f32 (-35..35)" },
        "keycap_fields": { "key": "string", "label": "string|null", "bg_color": "[r,g,b,a]", "border_color": "[r,g,b,a]", "text_color": "[r,g,b,a]", "font_size": "f32" },
        "button_fields": { "text": "string", "font_size": "f32", "color": "[r,g,b,a]", "hover_color": "[r,g,b,a]", "pressed_color": "[r,g,b,a]|null", "border_color": "[r,g,b,a]", "border_width": "f32", "corner_radius": "f32", "text_color": "[r,g,b,a]", "event": "string", "font": "string|null", "texture": "string|null", "pixel_art": "bool", "nine_slice": "[l,t,r,b]|null" },
        "image_fields": { "texture": "string", "color": "[r,g,b,a]", "pixel_art": "bool", "sheet_grid": "[cols, rows]", "frame": "u32", "nine_slice": "[l,t,r,b]|null" },
        "container_fields": { "spacing": "f32|[sx,sy]", "padding": "f32|[h,v]|[l,t,r,b]", "bg_color": "[r,g,b,a]", "align": "start|center|end|stretch", "justify": "start|center|end|stretch", "columns": "u32" },
        "slider_fields": { "value": "f32", "min": "f32", "max": "f32", "step": "f32", "track_color": "[r,g,b,a]", "fill_color": "[r,g,b,a]", "knob_color": "[r,g,b,a]", "event": "string" },
        "toggle_fields": { "checked": "bool", "label": "string", "font_size": "f32", "box_color": "[r,g,b,a]", "check_color": "[r,g,b,a]", "text_color": "[r,g,b,a]", "event": "string", "font": "string|null" },
        "text_input_fields": { "text": "string", "placeholder": "string", "font_size": "f32", "bg_color": "[r,g,b,a]", "border_color": "[r,g,b,a]", "text_color": "[r,g,b,a]", "event": "string", "font": "string|null", "max_len": "u32" }
    })
}

fn spawn_entity_fields_json() -> Value {
    json!({
        "name": "string",
        "tag": "string",
        "active": "bool",
        "persistent": "bool",
        "parent": "u64|string|null",
        "position": "[x, y, z]",
        "rotation_deg": "[rx, ry, rz]",
        "scale": "[sx, sy, sz]",
        "sprite": { "size": "[w, h]", "pivot": "[px, py] ([0.5,0.5]=center, [0.5,0]=bottom-center)", "color": "[r, g, b, a] (sRGB 0..1)", "layer": "i32", "texture": "string|null", "flip_x": "bool", "flip_y": "bool", "pixel_art": "bool", "sheet_grid": "[cols, rows]", "frame": "u32", "blend_mode": "alpha|additive", "parallax_factor": "[px, py]", "uv_scale": "[su, sv]", "uv_offset": "[ou, ov]", "y_sort": "bool", "y_sort_offset": "f32", "nine_slice": "[l, t, r, b]|null", "clip_rect": "[x, y, w, h]|null", "shader": "string|null (builtin:flash|outline|palette_swap or .wgsl)", "shader_params": "[x, y, z, w]" },
        "shape2d": { "kind": "rect|rounded_rect|circle|ring|polygon|capsule|line", "size": "[w, h]", "color": "[r, g, b, a]", "layer": "i32" },
        "animation": { "fps": "f32", "start_frame": "u32", "end_frame": "u32", "looping": "bool", "playing": "bool", "current_clip": "string|null", "clips": "{ name: { start_frame, end_frame, fps, looping } }" },
        "tilemap": { "tile_size": "[w, h]", "tileset": "string|null", "sheet_grid": "[cols, rows]", "pixel_art": "bool", "layer": "i32", "solid": "bool", "solid_tiles": "[u32]", "tiles": "[[col, row, id]]", "set_tiles_extras": "fill_rects, autotile: { nine_slice?, mapping?, match_tiles? }" },
        "particles": { "emitting": "bool", "one_shot": "bool", "auto_despawn": "bool", "rate": "f32", "max_particles": "u32", "lifetime": "[min, max]", "speed": "[min, max]", "direction_deg": "f32", "spread_deg": "f32", "gravity": "[gx, gy]", "size_start": "f32", "size_end": "f32", "color_start": "[r,g,b,a]", "color_end": "[r,g,b,a]", "layer": "i32", "blend_mode": "alpha|additive", "texture": "string|null", "pixel_art": "bool", "local_space": "bool" },
        "ui": ui_schema_json(),
        "mesh": tools3d::engine_api_3d_section()["spawn_entity_3d_fields"]["mesh"].clone(),
        "velocity": { "linear": "[vx, vy, vz]", "angular_deg": "[ax, ay, az]" },
        "collider2d": { "shape": "box|circle", "radius": "f32", "half_extents": "[hw, hh]", "offset": "[ox, oy]", "is_static": "bool", "is_kinematic": "bool", "is_trigger": "bool", "is_one_way": "bool", "ccd": "bool", "restitution": "f32", "layer": "u32", "mask": "u32" },
        "rigidbody2d": { "gravity_scale": "f32", "drag": "f32", "max_speed": "f32", "mass": "f32", "friction": "f32" },
        "camera": { "mode": "ortho2d|perspective3d|ortho3d", "zoom": "f32", "ortho_height": "f32", "virtual_width": "f32|null", "virtual_height": "f32|null", "aspect_mode": "expand|fit|cover", "fov_deg": "f32", "target": "[x, y, z]", "active": "bool", "clear_color": "[r, g, b, a]", "follow_target": "string|null", "follow_smooth": "f32", "bounds_min": "[x, y]|null", "bounds_max": "[x, y]|null" },
        "light2d": { "color": "[r, g, b]", "intensity": "f32", "radius": "f32", "enabled": "bool", "cone_angle_deg": "f32", "direction_deg": "f32", "cone_softness": "f32" },
        "anim_player": { "current_clip": "string", "playing": "bool", "speed": "f32", "clips": "{ clip: { duration, looping, tracks, events } }" },
        "script_path": "string|null",
        "script_params": "{ key: number|bool|string|array|map }"
    })
}

fn section_2d() -> Value {
    json!({
        "section": "2d",
        "spawn_entity_fields": spawn_entity_fields_json(),
        "pixel_sprite": {
            "tool": "generate_pixel_sprite",
            "palettes": flopr_pixel::Palette::builtin_names(),
            "ops": ["pixel", "rect", "rounded_rect", "circle", "ellipse", "line", "thick_line", "capsule", "bezier", "polygon", "shaded_sphere", "shaded_ellipse", "shaded_cylinder", "shaded_polygon", "dither_gradient", "noise_texture", "flood_fill", "mirror_horizontal", "mirror_vertical", "auto_outline", "selective_outline", "auto_shadow", "palette_swap", "shift", "layer"]
        },
        "art": {
            "tool": "generate_art",
            "palettes": flopr_art::ArtPalette::builtin_names(),
            "shapes": ["circle", "ellipse", "rounded_box", "capsule", "polygon", "bezier", "star", "ring", "arc", "union", "smooth_union", "subtract", "smooth_subtract", "intersect", "smooth_intersect"],
            "shading_modes": ["flat", "soft_bevel", "cel", "metallic"],
            "textures": ["none", "grain", "paper", "stone", "wood", "brushed_metal", "halftone"],
            "note": "Always set 'fill' on ArtLayer (top-level 'color' is ignored)."
        },
        "gameplay": gameplay::engine_api_gameplay_section(),
        "conventions": {
            "moving_platform_2d": "Drive either via set_position_2d(...) with velocity: null and is_static/is_kinematic collider, OR via Velocity without set_position_2d."
        }
    })
}

fn section_3d() -> Value {
    let mut full = tools3d::engine_api_3d_section();
    if let Some(obj) = full.as_object_mut() {
        obj.remove("model3d");
    }
    json!({
        "section": "3d",
        "spawn_entity_3d_fields": full["spawn_entity_3d_fields"],
        "env3d_fields": full["env3d_fields"],
        "gameplay": gameplay::engine_api_gameplay_section(),
        "spatial_options": {
            "snap_to_surface": "Snap world bottom onto static surface below or y=0",
            "surface_offset": "f32",
            "auto_collider3d": "bool | 'box'|'sphere'|'cylinder'|'capsule'|'trimesh'"
        }
    })
}

fn section_rhai() -> Value {
    json!({
        "section": "rhai",
        "default_input_map": default_input_map(),
        "rhai": rhai_api_reference(),
        "plugins": plugin_tools::api()["plugins"],
        "example_script": "fn on_update(dt) {\n  let spd = get_param_or(\"speed\", 220.0);\n  let vx = 0.0;\n  if is_action_down(\"move_right\") { vx += spd; set_flip_x(false); }\n  if is_action_down(\"move_left\") { vx -= spd; set_flip_x(true); }\n  set_vx(vx);\n  if is_action_just_pressed(\"jump\") && is_grounded() { set_vy(460.0); play_sfx(\"assets/audio/jump.wav\", 0.6); }\n}"
    })
}

fn section_model3d() -> Value {
    let full = tools3d::engine_api_3d_section();
    json!({
        "section": "model3d",
        "model3d": full["model3d"]
    })
}

fn section_ui() -> Value {
    json!({
        "section": "ui",
        "ui": ui_schema_json(),
        "composite_builders": composite::engine_api_composite_section()["composite_builders"],
        "tools": ["build_ui_screen", "inspect_ui_layout"],
        "conventions": {
            "color_space": "sRGB [0..1]",
            "reduced_motion": "Set global ui_reduced_motion=true to skip built-in UI motion."
        }
    })
}

fn section_materials() -> Value {
    let full = tools3d::engine_api_3d_section();
    let presets: Vec<Value> = search_surface_presets(None, None)
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "category": p.category,
                "tile_size_m": p.default_tile_size_m,
                "tags": p.tags
            })
        })
        .collect();
    json!({
        "section": "materials",
        "material3d": full["spawn_entity_3d_fields"]["material3d"],
        "surface_presets": presets,
        "tools": {
            "inspect_materials": "Inspect resolved PBR materials, merge modes, UV repeats, and missing files.",
            "list_surface_presets": "Available in --toolset full or direct call; bakes _albedo/_normal/_mr/_ao PNGs."
        }
    })
}

fn section_floorplan() -> Value {
    json!({
        "section": "floorplan",
        "tools": {
            "plan_floorplan_3d": "{ plan, width?, height?, output_path? } -> diagnostics + blueprint PNG base64 (standalone, no GPU).",
            "build_floorplan_3d": "{ plan, clear_prefix?, save_scene?, capture_overview?, spawn_probes? } -> spawns floors, ceilings, deduplicated walls/lintels, doors, props, lights, anchors, and bakes NavGrid3D."
        },
        "schema": {
            "Floorplan3D": { "name": "string", "cell_size_m": "f32 (0.35)", "capsule_radius_m": "f32 (0.35)", "auto_resolve": "bool (true)", "rooms": "[RoomSpec]", "doors": "[DoorOpening]", "props": "[PropSlot]", "anchors": "[FloorplanAnchor]" },
            "RoomSpec": { "id": "string", "rect": "[x0, z0, x1, z1]", "floor_y": "f32 (0.0)", "height": "f32 (3.2)", "wall_thickness": "f32 (0.24)", "floor_material": "preset|#hex|null", "wall_material": "preset|#hex|null", "ceiling_material": "preset|#hex|null", "open_ceiling": "bool", "label": "string|null" },
            "DoorOpening": { "id": "string", "room_a": "string", "room_b": "string|null", "wall": "north|south|east|west", "offset_m": "f32 (from wall center)", "width_m": "f32 (1.1)", "height_m": "f32 (2.2)", "has_frame": "bool (true)", "door_hinge": "bool (false)" },
            "PropSlot": { "id": "string", "room": "string", "anchor": "{ kind: 'center'|'wall'|'local'|'world', wall?, along_m?, gap_m?, x?, z? }", "facing_deg": "f32", "size": "[w, h, d]", "model": "string|null", "primitive": "cube|sphere|cylinder|capsule|cone|pyramid|torus", "material": "preset|#hex|null", "clearance_m": "f32 (0.15)", "collidable": "bool (true)" },
            "FloorplanAnchor": { "id": "string", "kind": "spawn|poi|light", "room": "string", "pos": "[x, z]", "y": "f32|null", "color": "[r,g,b]|null", "intensity": "f32|null", "range": "f32|null" }
        },
        "example": {
            "name": "Duplex",
            "rooms": [
                { "id": "hall", "rect": [0, 0, 5, 4], "wall_material": "plaster", "floor_material": "wood_oak" },
                { "id": "study", "rect": [5, 0, 10, 4], "wall_material": "plaster", "floor_material": "wood_oak" }
            ],
            "doors": [{ "id": "d1", "room_a": "hall", "room_b": "study", "wall": "east", "width_m": 1.2, "door_hinge": true }],
            "props": [{ "id": "desk", "room": "study", "anchor": { "kind": "wall", "wall": "north", "along_m": 0.0, "gap_m": 0.05 }, "size": [1.6, 0.75, 0.8] }],
            "anchors": [
                { "id": "spawn", "kind": "spawn", "room": "hall", "pos": [2.0, 2.0] },
                { "id": "lamp", "kind": "light", "room": "study", "pos": [7.5, 2.0], "range": 7.0 }
            ]
        },
        "rhai_navgrid": ["nav_find_path_3d(from, to) -> [[x,y,z]]", "nav_is_walkable_3d(pos) -> bool", "nav_nearest_point_3d(pos) -> [x,y,z] | []"]
    })
}

fn section_video() -> Value {
    let mut v = tools_video::engine_api_video_section();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("section".to_string(), json!("video"));
    }
    v
}

fn section_all() -> Value {
    let mut api = json!({
        "spawn_entity_fields": spawn_entity_fields_json(),
        "batch_tools": ["run_batch", "spawn_entities", "update_entities"],
        "default_input_map": default_input_map(),
        "rhai": rhai_api_reference(),
        "pixel_sprite": section_2d()["pixel_sprite"],
        "art": section_2d()["art"],
        "sfx": {
            "tool": "generate_sfx",
            "presets": flopr_sfx::builtin_presets(),
            "styles": ["modern", "retro"],
            "surfaces": ["grass", "stone", "metal", "wood", "dirt", "snow"],
            "sources": ["osc", "noise", "fm", "modal", "pluck", "arpeggio"],
            "effects": ["filter", "distortion", "bitcrush", "delay", "reverb", "chorus", "compressor"],
            "formats": [".wav", ".sfx.ron"]
        },
        "music": {
            "tool": "generate_music",
            "presets": flopr_music::builtin_presets(),
            "instruments": flopr_music::builtin_instruments(),
            "scales": ["natural_minor", "major", "harmonic_minor", "dorian", "phrygian", "mixolydian", "pentatonic_major", "pentatonic_minor", "blues"],
            "formats": [".wav", ".music.ron"]
        },
        "conventions": overview_section()["conventions"],
        "recommended_workflow": [
            "1. Call open_project/create_project and get_engine_api (section='overview', then targeted sections).",
            "2. Generate or import assets and assemble scenes (use run_batch for multi-op round-trips).",
            "3. Verify with screenshot, validate_project, inspect_ui_layout, and verify_playtest before export_game."
        ],
        "example_script": section_rhai()["example_script"],
        "materials_surface_presets": section_materials()["surface_presets"],
        "floorplan": section_floorplan(),
    });
    for extra in [
        tools3d::engine_api_3d_section(),
        tools_video::engine_api_video_section(),
        gameplay::engine_api_gameplay_section(),
        composite::engine_api_composite_section(),
        playtest::engine_api_playtest_section(),
        plugin_tools::api(),
    ] {
        if let (Some(base_obj), Value::Object(ext_obj)) = (api.as_object_mut(), extra) {
            for (k, v) in ext_obj {
                base_obj.insert(k, v);
            }
        }
    }
    api
}
