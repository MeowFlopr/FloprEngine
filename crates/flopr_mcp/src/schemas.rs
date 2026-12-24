use crate::{
    anti_slop, batch, composite, design_pipeline, model_review, playtest, plugin_tools, sim_seq,
    spatial, tools3d, tools_video,
};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum McpToolset {
    #[default]
    Core,
    Full,
}

impl McpToolset {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "full" => Self::Full,
            _ => Self::Core,
        }
    }
}

pub fn mcp_tool_definitions() -> Vec<Value> {
    mcp_tool_definitions_for(McpToolset::Core)
}

pub fn mcp_tool_definitions_for(toolset: McpToolset) -> Vec<Value> {
    let mut tools = core_tools();
    if toolset == McpToolset::Full {
        tools.extend(full_only_tools());
    }
    tools
}

fn entity_props(nullable: bool, include_target: bool) -> Value {
    let mut map = serde_json::Map::new();
    if include_target {
        map.insert("id".into(), json!({ "type": "integer" }));
        map.insert("name".into(), json!({ "type": "string" }));
        map.insert("new_name".into(), json!({ "type": "string" }));
        map.insert("active".into(), json!({ "type": "boolean" }));
    } else {
        map.insert("name".into(), json!({ "type": "string" }));
    }
    map.insert("tag".into(), json!({ "type": "string" }));
    map.insert("parent".into(), json!({}));
    map.insert("position".into(), json!({ "type": "array" }));
    map.insert("rotation_deg".into(), json!({ "type": "array" }));
    map.insert("scale".into(), json!({ "type": "array" }));
    for key in [
        "sprite",
        "shape2d",
        "animation",
        "anim_player",
        "tilemap",
        "particles",
        "light2d",
        "ui",
        "terrain3d",
        "material3d",
        "light3d",
        "billboard3d",
        "particles3d",
        "animator3d",
        "collider3d",
        "rigidbody3d",
        "character3d",
        "velocity",
        "collider2d",
        "rigidbody2d",
        "platformer2d",
        "topdown2d",
        "third_person3d",
        "interactable",
        "dialogue",
        "quest_tracker",
        "camera",
    ] {
        map.insert(key.into(), json!({}));
    }
    map.insert("mesh".into(), if nullable { json!({}) } else { tools3d::mesh_schema(false) });
    map.insert("snap_to_surface".into(), json!({ "type": "boolean" }));
    map.insert("auto_collider3d".into(), json!({}));
    map.insert("script_path".into(), json!({}));
    map.insert("script_params".into(), json!({}));
    Value::Object(map)
}

fn core_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "get_project_info",
            "description": "Active project and scene metadata.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "get_engine_api",
            "description": "Sectioned engine API reference. Call with no section for compact overview.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "section": {
                        "type": "string",
                        "enum": ["overview", "2d", "3d", "rhai", "model3d", "ui", "materials", "floorplan", "video", "all"]
                    }
                }
            }
        }),
        json!({
            "name": "open_project",
            "description": "Open a Flopr project directory containing project.ron.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "create_project",
            "description": "Create and open a new Flopr project.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "name": { "type": "string" },
                    "view_mode": { "type": "string", "enum": ["2d", "3d"] }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "list_files",
            "description": "List project or pack files grouped by type.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "load_scene",
            "description": "Load a .ron scene file.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "save_scene",
            "description": "Save world entities to active or specified .ron scene.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } }
            }
        }),
        json!({
            "name": "save_prefab",
            "description": "Save an entity as a .ron prefab.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "spawn_prefab",
            "description": "Spawn an entity from a .ron prefab.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "position": { "type": "array", "items": { "type": "number" } },
                    "name": { "type": "string" }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "set_view_mode",
            "description": "Set scene view mode (2d/3d).",
            "inputSchema": {
                "type": "object",
                "properties": { "mode": { "type": "string", "enum": ["2d", "3d"] } },
                "required": ["mode"]
            }
        }),
        json!({
            "name": "query_entities",
            "description": "Query ECS entities (use summary:true for compact list).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name_contains": { "type": "string" },
                    "tag": { "type": "string" },
                    "summary": { "type": "boolean" },
                    "include_nulls": { "type": "boolean" },
                    "offset": { "type": "integer" },
                    "limit": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "spawn_entity",
            "description": "Spawn entity. See get_engine_api('2d'|'3d'|'ui').",
            "inputSchema": {
                "type": "object",
                "properties": entity_props(false, false)
            }
        }),
        json!({
            "name": "spawn_entities",
            "description": "Batch spawn entities.",
            "inputSchema": {
                "type": "object",
                "properties": { "entities": { "type": "array" } },
                "required": ["entities"]
            }
        }),
        json!({
            "name": "update_entity",
            "description": "Update entity by id/name; null clears component.",
            "inputSchema": {
                "type": "object",
                "properties": entity_props(true, true)
            }
        }),
        json!({
            "name": "update_entities",
            "description": "Batch update entities.",
            "inputSchema": {
                "type": "object",
                "properties": { "updates": { "type": "array" } },
                "required": ["updates"]
            }
        }),
        batch::tool_definition_run_batch(),
        json!({
            "name": "set_tiles",
            "description": "Paint, clear, fill_rect(s), or autotile a TileMap2D.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer" },
                    "name": { "type": "string" },
                    "tiles": { "type": "array" },
                    "clear": { "type": "array" },
                    "fill_rect": { "type": "object" },
                    "fill_rects": { "type": "array", "items": { "type": "object" } },
                    "autotile": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "despawn_entity",
            "description": "Remove an entity and its children.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": { "type": "integer" }, "name": { "type": "string" } }
            }
        }),
        json!({
            "name": "read_script",
            "description": "Read a project Rhai script.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "write_script",
            "description": "Validate, write, and hot-reload a Rhai script.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" }, "source": { "type": "string" } },
                "required": ["path", "source"]
            }
        }),
        json!({
            "name": "step_simulation",
            "description": "Step simulation deterministically for N frames.",
            "inputSchema": {
                "type": "object",
                "properties": { "frames": { "type": "integer" }, "dt": { "type": "number" } }
            }
        }),
        json!({
            "name": "simulate_input",
            "description": "Inject/release keyboard, mouse, or touch input.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "mouse_button": { "type": "string" },
                    "down": { "type": "boolean" },
                    "mouse_pos": { "type": "array" },
                    "mouse_delta": { "type": "array" },
                    "mouse_world": { "type": "array" },
                    "window_focused": { "type": "boolean" },
                    "touch_id": { "type": "integer" },
                    "touch_phase": { "type": "string" },
                    "touch_pos": { "type": "array" },
                    "clear_all": { "type": "boolean" }
                }
            }
        }),
        sim_seq::tool_definition_run_input_sequence(),
        json!({
            "name": "set_play_state",
            "description": "Start/stop Play mode (stop restores scene).",
            "inputSchema": {
                "type": "object",
                "properties": { "playing": { "type": "boolean" } },
                "required": ["playing"]
            }
        }),
        json!({
            "name": "get_globals",
            "description": "Read runtime globals.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "set_global",
            "description": "Set a runtime global.",
            "inputSchema": {
                "type": "object",
                "properties": { "key": { "type": "string" }, "value": {} },
                "required": ["key", "value"]
            }
        }),
        json!({
            "name": "export_game",
            "description": "Export game for native, wasm, or android.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "output_dir": { "type": "string" },
                    "pack_assets": { "type": "boolean" },
                    "bundle_player": { "type": "boolean" },
                    "target": { "type": "string", "enum": ["native", "wasm", "android"] },
                    "package_id": { "type": "string" },
                    "orientation": { "type": "string", "enum": ["landscape", "portrait", "sensor"] },
                    "build_apk": { "type": "boolean" },
                    "rebuild_native": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "screenshot",
            "description": "Render current scene + HUD to PNG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "show_grid": { "type": "boolean" },
                    "show_colliders": { "type": "boolean" },
                    "show_ui": { "type": "boolean" },
                    "output_path": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "get_logs",
            "description": "Fetch engine and script logs.",
            "inputSchema": {
                "type": "object",
                "properties": { "clear": { "type": "boolean" } }
            }
        }),
        json!({
            "name": "generate_pixel_sprite",
            "description": "Generate pixel-art PNG/sheet (standalone OK).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "width": {},
                    "height": {},
                    "palette": {},
                    "ramps": {},
                    "ops": {},
                    "frames": {},
                    "columns": {},
                    "mirror_horizontal": {},
                    "mirror_vertical": {},
                    "auto_outline": {},
                    "selective_outline": {},
                    "auto_shadow": {},
                    "shift": {},
                    "preview_scale": {}
                },
                "required": ["path"]
            }
        }),
        tools3d::tool_definition_generate_model3d(),
        json!({
            "name": "generate_art",
            "description": "Generate HD 2D SDF PNG (set layer 'fill').",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "width": {},
                    "height": {},
                    "ssaa": {},
                    "background": {},
                    "light_dir": {},
                    "palette": {},
                    "layers": {},
                    "scatters": {},
                    "variants": {},
                    "frames": {},
                    "animation": {},
                    "columns": {},
                    "post_grain": {},
                    "save_spec": {}
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "generate_sfx",
            "description": "Synthesize stereo SFX .wav/.sfx.ron.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "preset": {},
                    "style": {},
                    "surface": {},
                    "duration": {},
                    "pitch_hz": {},
                    "intensity": {},
                    "metallic": {},
                    "sample_rate": {},
                    "seed": {},
                    "variation": {},
                    "variations": {},
                    "layers": {},
                    "master_fx": {},
                    "normalize_target": {},
                    "soft_limit": {},
                    "save_spec": {},
                    "play_preview": {}
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "generate_music",
            "description": "Compose looping stereo music .wav/.music.ron.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "preset": {},
                    "bpm": {},
                    "root": {},
                    "scale": {},
                    "bars": {},
                    "energy": {},
                    "steps_per_beat": {},
                    "beats_per_bar": {},
                    "swing": {},
                    "sample_rate": {},
                    "seed": {},
                    "seamless_loop": {},
                    "tracks": {},
                    "sections": {},
                    "arrangement": {},
                    "reverb": {},
                    "delay": {},
                    "master_fx": {},
                    "normalize_target": {},
                    "save_spec": {},
                    "play_preview": {}
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "set_scene_settings",
            "description": "Set scene light2d_ambient, post_process, ambient_color, light_dir, env3d.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "light2d_ambient": {},
                    "post_process": {},
                    "ambient_color": { "type": "array" },
                    "light_dir": { "type": "array" },
                    "env3d": {}
                }
            }
        }),
        json!({
            "name": "set_project_settings",
            "description": "Update project.ron settings.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "icon_path": {},
                    "start_scene": { "type": "string" },
                    "default_font": {},
                    "window_size": { "type": "array" },
                    "fullscreen": { "type": "boolean" },
                    "vsync": { "type": "boolean" },
                    "ui_reference_size": { "type": "array" },
                    "gravity": { "type": "array" },
                    "input_map": {},
                    "android": {},
                    "startup": {}
                }
            }
        }),
        json!({
            "name": "validate_project",
            "description": "Validate scripts, plugins, asset refs, and collider sanity.",
            "inputSchema": {
                "type": "object",
                "properties": { "scene_path": { "type": "string" } }
            }
        }),
        json!({
            "name": "inspect_ui_layout",
            "description": "Check resolved UI rects for bounds, text overflow, and overlaps.",
            "inputSchema": {
                "type": "object",
                "properties": { "width": { "type": "integer" }, "height": { "type": "integer" } }
            }
        }),
        plugin_tools::list_tool(),
        plugin_tools::spawn_tool(),
        spatial::tool_definition_scatter_entities(),
        model_review::tool(),
        tools3d::tool_definition_inspect_materials(),
        tools3d::lighting_compare::tool_definition_compare_lighting(),
        spatial::tool_definition_inspect_scene_layout(),
        anti_slop::tool_definition_set_art_direction(),
        anti_slop::tool_definition_audit_slop(),
        composite::tool_definition_build_ui_screen(),
        composite::tool_definition_build_scene_blueprint(),
        json!({
            "name": "plan_floorplan_3d",
            "description": "Solve 3D floorplan + blueprint PNG (no GPU/project).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": { "type": "object" },
                    "width": { "type": "integer" },
                    "height": { "type": "integer" },
                    "output_path": { "type": "string" }
                },
                "required": ["plan"]
            }
        }),
        json!({
            "name": "build_floorplan_3d",
            "description": "Build solved 3D floorplan entities + bake NavGrid3D.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": { "type": "object" },
                    "clear_prefix": { "type": "string" },
                    "save_scene": { "type": "boolean" },
                    "capture_overview": { "type": "boolean" },
                    "spawn_probes": { "type": "boolean" }
                },
                "required": ["plan"]
            }
        }),
        playtest::tool_definition_verify_playtest(),
        tools_video::video_tool_definitions()[0].clone(),
        tools_video::video_tool_definitions()[1].clone(),
        tools_video::video_tool_definitions()[2].clone(),
    ]
}

fn full_only_tools() -> Vec<Value> {
    vec![
        tools3d::stage3_catalog::tool_definition_list_surface_presets(),
        tools3d::stage3_catalog::tool_definition_list_env_kit(),
        tools3d::stage3_catalog::tool_definition_spawn_env_kit_piece(),
        design_pipeline::tool_definition_set_story_bible(),
        design_pipeline::tool_definition_set_pacing_spec(),
        design_pipeline::tool_definition_simulate_pacing(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_and_full_toolsets_partition_cleanly_and_drop_duplicate() {
        let core = mcp_tool_definitions_for(McpToolset::Core);
        let full = mcp_tool_definitions_for(McpToolset::Full);
        assert_eq!(core, mcp_tool_definitions());
        assert_eq!(full.len(), core.len() + 6);

        let core_names: Vec<&str> = core.iter().filter_map(|t| t["name"].as_str()).collect();
        let full_names: Vec<&str> = full.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(!full_names.contains(&"list_assets"));
        assert!(core_names.contains(&"list_files"));
        assert!(core_names.contains(&"run_batch"));

        for full_only in [
            "set_story_bible",
            "set_pacing_spec",
            "simulate_pacing",
            "list_env_kit",
            "spawn_env_kit_piece",
            "list_surface_presets",
        ] {
            assert!(!core_names.contains(&full_only), "{full_only} should not be in Core");
            assert!(full_names.contains(&full_only), "{full_only} should be in Full");
        }

        let core_json = serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "tools": core }
        }))
        .unwrap();
        let full_json = serde_json::to_string(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "tools": full }
        }))
        .unwrap();
        assert!(
            core_json.len() < full_json.len(),
            "core {} should be smaller than full {}",
            core_json.len(),
            full_json.len()
        );
        // Baseline full 59-tool response was 48,739 bytes; Core must be >= 60% smaller (<= 19,495 bytes).
        assert!(
            core_json.len() <= 19_495,
            "core tools/list {} bytes exceeds 40% of 48,739 baseline",
            core_json.len()
        );
    }
}
