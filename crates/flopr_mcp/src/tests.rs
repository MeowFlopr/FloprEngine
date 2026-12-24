use crate::*;
use flopr_core::UiKind;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn decode_base64_for_test(input: &str) -> Vec<u8> {
    fn val(b: u8) -> u8 {
        match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        let n = ((val(chunk[0]) as u32) << 18)
            | ((val(chunk[1]) as u32) << 12)
            | ((val(chunk[2]) as u32) << 6)
            | (val(chunk[3]) as u32);
        out.push((n >> 16) as u8);
        if chunk[2] != b'=' {
            out.push((n >> 8) as u8);
        }
        if chunk[3] != b'=' {
            out.push(n as u8);
        }
    }
    out
}

    #[test]
    fn runtime_spawns_steps_and_queries() {
        let mut rt = EngineRuntime::new_headless();
        let spawn = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Hero",
                "position": [10.0, 20.0, 0.0],
                "velocity": { "linear": [60.0, 0.0, 0.0] },
                "sprite": { "size": [32.0, 32.0], "pixel_art": true, "sheet_grid": [2, 1] }
            }),
            None,
        );
        assert!(spawn.ok);

        let step = rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 60, "dt": 1.0 / 60.0 }),
            None,
        );
        assert!(step.ok);

        let query = rt.execute_tool("query_entities", &json!({ "name_contains": "Hero" }), None);
        assert!(query.ok);
        assert_eq!(query.result["count"], 1);
        assert_eq!(query.result["total_count"], 1);
        let obj = query.result["entities"][0].as_object().unwrap();
        assert!(!obj.contains_key("tilemap"));
        let x = query.result["entities"][0]["transform"]["position"][0]
            .as_f64()
            .unwrap();
        assert!((x - 70.0).abs() < 0.01);

        let summary = rt.execute_tool("query_entities", &json!({ "summary": true, "limit": 1 }), None);
        assert!(summary.ok);
        assert_eq!(summary.result["entities"][0]["name"], "Hero");
        assert!(summary.result["entities"][0]["components"].is_array());

        let seq = rt.execute_tool(
            "run_input_sequence",
            &json!({
                "steps": [
                    { "keys_down": ["d"], "frames": 10 },
                    { "keys_up": ["d"], "frames": 5 }
                ]
            }),
            None,
        );
        assert!(seq.ok, "run_input_sequence failed: {:?}", seq.error);
        assert_eq!(seq.result["steps_executed"], 2);
        assert_eq!(seq.result["total_frames"], 15);
    }

    #[test]
    fn inspect_ui_layout_reports_cross_hierarchy_panel_overlaps() {
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        {
                            "name": "HudPanel",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [20.0, 20.0],
                                "size": [260.0, 120.0],
                                "kind": "panel",
                                "color": [0.9, 0.9, 0.9, 1.0]
                            }
                        },
                        {
                            "name": "HudTitle",
                            "parent": "HudPanel",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [10.0, 10.0],
                                "size": [180.0, 32.0],
                                "kind": "label",
                                "text": "Quest"
                            }
                        },
                        {
                            "name": "ModalPanel",
                            "ui": {
                                "anchor": "top_left",
                                "offset": [100.0, 40.0],
                                "size": [400.0, 300.0],
                                "kind": "panel",
                                "color": [0.2, 0.2, 0.2, 0.9]
                            }
                        }
                    ]
                }),
                None,
            )
            .ok
        );
        let res = rt.execute_tool("inspect_ui_layout", &json!({ "width": 1280, "height": 720 }), None);
        assert!(res.ok);
        let po = res.result["panel_overlaps"].as_array().unwrap();
        assert_eq!(po.len(), 2);
    }

    #[test]
    fn mcp_api_prefabs_globals_tiles_ui_and_export() {
        let dir = std::env::temp_dir().join("flopr_mcp_test");
        let export_dir = std::env::temp_dir().join("flopr_mcp_export_test");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "TestProj", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let overview = rt.execute_tool("get_engine_api", &json!({}), None);
        assert!(overview.ok);
        assert_eq!(overview.result["section"], "overview");
        assert!(overview.result["sections"]["materials"].is_string());
        assert!(overview.result.to_string().len() <= 3500);

        let mats = rt.execute_tool("get_engine_api", &json!({ "section": "materials" }), None);
        assert!(mats.ok);
        assert!(mats.result["surface_presets"].is_array());

        let fp = rt.execute_tool("get_engine_api", &json!({ "section": "floorplan" }), None);
        assert!(fp.ok);
        assert!(fp.result["tools"]["plan_floorplan_3d"].is_string());
        assert!(fp.result["tools"]["build_floorplan_3d"].is_string());
        assert!(fp.result["schema"]["Floorplan3D"].is_object());

        let api = rt.execute_tool("get_engine_api", &json!({ "section": "all" }), None);
        assert!(api.ok);
        assert!(api.result["rhai"]["ui_functions"].is_array());
        assert!(api.result["rhai"]["audio_functions"].is_array());

        let tm = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Tiles",
                "tilemap": { "tile_size": [32.0, 32.0], "solid": true }
            }),
            None,
        );
        assert!(tm.ok);
        let painted = rt.execute_tool(
            "set_tiles",
            &json!({
                "name": "Tiles",
                "fill_rect": { "x0": 0, "y0": 0, "x1": 2, "y1": 0, "tile": 1 }
            }),
            None,
        );
        assert_eq!(painted.result["tile_count"], 3);

        let hud = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Score",
                "ui": { "anchor": "top_left", "offset": [12.0, 12.0], "kind": "label", "text": "HP: 100" }
            }),
            None,
        );
        assert!(hud.ok);

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Gem",
                "tag": "pickup",
                "position": [12.0, 24.0, 0.0],
                "sprite": { "size": [24.0, 24.0] },
                "collider2d": { "half_extents": [12.0, 12.0], "is_static": true, "is_trigger": true }
            }),
            None,
        );
        assert!(sp.ok);

        let saved = rt.execute_tool(
            "save_prefab",
            &json!({ "name": "Gem", "path": "prefabs/gem.ron" }),
            None,
        );
        assert!(saved.ok);

        let spawned_pf = rt.execute_tool(
            "spawn_prefab",
            &json!({ "path": "prefabs/gem.ron", "position": [100.0, 50.0, 0.0], "name": "Gem2" }),
            None,
        );
        assert!(spawned_pf.ok);

        let assets = rt.execute_tool("list_assets", &json!({}), None);
        assert!(assets.ok);
        assert_eq!(assets.result["prefabs"][0], "prefabs/gem.ron");

        let g_set = rt.execute_tool("set_global", &json!({ "key": "score", "value": 5 }), None);
        assert!(g_set.ok);
        let g_get = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(g_get.result["globals"]["score"], 5);

        let sim = rt.execute_tool(
            "simulate_input",
            &json!({ "mouse_button": "left", "down": true, "mouse_world": [42.0, 84.0] }),
            None,
        );
        assert!(sim.ok);
        assert_eq!(sim.result["injected_mouse"][0], "left");

        let exported = rt.execute_tool(
            "export_game",
            &json!({ "output_dir": export_dir.display().to_string() }),
            None,
        );
        assert!(exported.ok);
        assert!(export_dir.join("project.ron").exists());
        assert!(export_dir.join("scenes/main.ron").exists());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn demo_2d_lantern_playtest_grounded_jump_and_cell_pickup() {
        let project_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../projects/demo_2d_lantern");
        if !project_dir.is_dir() {
            return;
        }
        let mut rt = EngineRuntime::new_headless();
        rt.open_project(&project_dir).unwrap();
        let loaded = rt.execute_tool("load_scene", &json!({ "path": "scenes/main.ron" }), None);
        assert!(loaded.ok);
        rt.start_play();

        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 30, "dt": 1.0 / 60.0 }),
            None,
        );
        let pid = rt.world.find_id_by_name("Player").unwrap();
        assert!(rt.world.is_entity_grounded(pid));

        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 80, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool(
            "simulate_input",
            &json!({ "key": "space", "down": true }),
            None,
        );
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 15, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool(
            "simulate_input",
            &json!({ "key": "space", "down": false }),
            None,
        );
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 25, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": false }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 10, "dt": 1.0 / 60.0 }),
            None,
        );

        let globals = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(globals.result["globals"]["cells_collected"], 1);
        assert!(rt.world.find_id_by_name("PowerCell1").is_none());

        let lbl_id = rt.world.find_id_by_name("CellsLabel").unwrap();
        let lbl = rt.world.get_entity_data(lbl_id).unwrap();
        assert!(matches!(
            lbl.ui.unwrap().kind,
            UiKind::Label { text, .. } if text == "CELLS  1 / 5"
        ));

        rt.stop_play();
        assert!(rt.world.find_id_by_name("PowerCell1").is_some());
        let lbl_restored = rt.world.get_entity_data(lbl_id).unwrap();
        assert!(matches!(
            lbl_restored.ui.unwrap().kind,
            UiKind::Label { text, .. } if text == "CELLS  0 / 5"
        ));
    }

    #[test]
    fn demo_2d_lantern_moving_lift_and_reset_work() {
        let project_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../projects/demo_2d_lantern");
        if !project_dir.is_dir() {
            return;
        }
        let mut rt = EngineRuntime::new_headless();
        rt.open_project(&project_dir).unwrap();
        assert!(rt.execute_tool("validate_project", &json!({}), None).ok);
        assert!(
            rt.execute_tool("load_scene", &json!({ "path": "scenes/main.ron" }), None)
                .ok
        );
        rt.start_play();

        let lift_id = rt.world.find_id_by_name("MovingLift").unwrap();
        let mut prev_x = rt.world.get_entity_data(lift_id).unwrap().transform.position[0];
        let mut sign_flips = 0;
        let mut prev_dir = 0i32;
        for _ in 0..40 {
            rt.execute_tool(
                "step_simulation",
                &json!({ "frames": 1, "dt": 1.0 / 60.0 }),
                None,
            );
            let cur_x = rt.world.get_entity_data(lift_id).unwrap().transform.position[0];
            let dx = cur_x - prev_x;
            let dir = if dx > 1e-4 {
                1
            } else if dx < -1e-4 {
                -1
            } else {
                0
            };
            if prev_dir != 0 && dir != 0 && dir != prev_dir {
                sign_flips += 1;
            }
            if dir != 0 {
                prev_dir = dir;
            }
            prev_x = cur_x;
        }
        assert_eq!(sign_flips, 0, "MovingLift oscillated back and forth every frame");

        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 25, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": false }), None);
        let pid = rt.world.find_id_by_name("Player").unwrap();
        let moved_x = rt.world.get_entity_data(pid).unwrap().transform.position[0];
        assert!(moved_x > -200.0);

        rt.execute_tool("simulate_input", &json!({ "key": "r", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 2, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "r", "down": false }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 30, "dt": 1.0 / 60.0 }),
            None,
        );
        let pid_after = rt.world.find_id_by_name("Player").unwrap();
        let reset_x = rt.world.get_entity_data(pid_after).unwrap().transform.position[0];
        assert!(reset_x < -210.0, "expected Player reset, got x={reset_x}");

        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 20, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": false }), None);
        let after_move_x = rt.world.get_entity_data(pid_after).unwrap().transform.position[0];
        assert!(after_move_x > reset_x + 20.0, "controls stopped working after reset");
        rt.stop_play();
    }

    #[test]
    fn demo_3d_outpost_playtest_grounded_jump_hud_and_reset() {
        let project_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../projects/demo_3d_outpost");
        if !project_dir.is_dir() {
            return;
        }
        let mut rt = EngineRuntime::new_headless();
        rt.open_project(&project_dir).unwrap();
        assert!(rt.execute_tool("validate_project", &json!({}), None).ok);
        assert!(
            rt.execute_tool("load_scene", &json!({ "path": "scenes/main.ron" }), None)
                .ok
        );
        rt.start_play();

        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 5, "dt": 1.0 / 60.0 }),
            None,
        );
        let hud_id = rt.world.find_id_by_name("RelayHudPanel").unwrap();
        assert!(!rt.world.get_entity_data(hud_id).unwrap().ui.unwrap().visible);

        rt.execute_tool("simulate_input", &json!({ "key": "w", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 4, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "w", "down": false }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 15, "dt": 1.0 / 60.0 }),
            None,
        );
        assert!(rt.world.get_entity_data(hud_id).unwrap().ui.unwrap().visible);

        let scout_id = rt.world.find_id_by_name("Scout").unwrap();
        assert!(rt.world.is_entity_grounded_3d(scout_id));

        rt.execute_tool("simulate_input", &json!({ "key": "space", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 2, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "space", "down": false }), None);
        for _ in 0..80 {
            rt.execute_tool(
                "step_simulation",
                &json!({ "frames": 1, "dt": 1.0 / 60.0 }),
                None,
            );
            let y = rt.world.get_entity_data(scout_id).unwrap().transform.position[1];
            assert!(y >= 0.5, "Scout fell through floor: y={y}");
        }
        assert!(rt.world.is_entity_grounded_3d(scout_id));

        rt.execute_tool("simulate_input", &json!({ "key": "w", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 25, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "w", "down": false }), None);
        let z_moved = rt.world.get_entity_data(scout_id).unwrap().transform.position[2];
        assert!(z_moved < 5.0, "Scout did not move forward: z={z_moved}");

        rt.execute_tool("simulate_input", &json!({ "key": "r", "down": true }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 2, "dt": 1.0 / 60.0 }),
            None,
        );
        rt.execute_tool("simulate_input", &json!({ "key": "r", "down": false }), None);
        rt.execute_tool(
            "step_simulation",
            &json!({ "frames": 35, "dt": 1.0 / 60.0 }),
            None,
        );
        let scout_after = rt.world.find_id_by_name("Scout").unwrap();
        let z_reset = rt.world.get_entity_data(scout_after).unwrap().transform.position[2];
        assert!(z_reset > 5.3, "expected Scout reset to z~5.5, got {z_reset}");
        rt.stop_play();
    }

    #[test]
    fn export_game_packs_fpk_bundle() {
        let project_dir = std::env::temp_dir().join("flopr_mcp_fpk_src");
        let export_dir = std::env::temp_dir().join("flopr_mcp_fpk_export");
        let _ = fs::remove_dir_all(&project_dir);
        let _ = fs::remove_dir_all(&export_dir);

        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({
                    "name": "FpkPackTest",
                    "path": project_dir.display().to_string(),
                    "view_mode": "2d"
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "spawn_entity",
                &json!({ "name": "PackedHero", "position": [12.0, 24.0, 0.0] }),
                None,
            )
            .ok
        );
        assert!(rt.execute_tool("save_scene", &json!({}), None).ok);
        let res = rt.execute_tool(
            "export_game",
            &json!({
                "output_dir": export_dir.display().to_string(),
                "bundle_player": false,
                "pack_assets": true
            }),
            None,
        );
        assert!(res.ok);
        assert_eq!(res.result["packed"], true);
        assert_eq!(res.result["status"], "data_only");
        assert_eq!(res.result["player_bundled"], false);
        assert!(res.result["player_message"].as_str().unwrap().contains("disabled"));
        assert!(!export_dir.join("flopr_player.exe").exists());
        assert!(!export_dir.join("flopr_player").exists());
        let fpk_path = export_dir.join("game.fpk");
        assert!(fpk_path.is_file());

        let mut packed_world = EngineWorld::new();
        packed_world.open_pack(&fpk_path).unwrap();
        assert!(packed_world.find_id_by_name("PackedHero").is_some());

        let packed = fs::read(&fpk_path).unwrap();
        let conflict = rt.execute_tool(
            "export_game", &json!({"output_dir": export_dir, "pack_assets": false}), None,
        );
        assert!(!conflict.ok);
        assert!(conflict.error.unwrap().contains("game.fpk"));
        assert!(!export_dir.join("project.ron").exists());
        assert_eq!(fs::read(&fpk_path).unwrap(), packed);

        let loose = export_dir.join("loose");
        let res = rt.execute_tool(
            "export_game",
            &json!({"output_dir": loose, "pack_assets": false, "bundle_player": false}),
            None,
        );
        assert!(res.ok);
        let project = fs::read(loose.join("project.ron")).unwrap();
        let conflict = rt.execute_tool(
            "export_game", &json!({"output_dir": loose, "pack_assets": true}), None,
        );
        assert!(!conflict.ok);
        assert!(conflict.error.unwrap().contains("project.ron"));
        assert!(!loose.join("game.fpk").exists());
        assert_eq!(fs::read(loose.join("project.ron")).unwrap(), project);

        let player = export_dir.join(if cfg!(windows) { "flopr_player.exe" } else { "flopr_player" });
        fs::write(&player, b"stale").unwrap();
        fs::write(&fpk_path, b"previous pack").unwrap();
        let stale = rt.execute_tool(
            "export_game", &json!({"output_dir": export_dir, "pack_assets": true}), None,
        );
        assert!(!stale.ok);
        assert!(stale.error.unwrap().contains("already exists"));
        assert_eq!(fs::read(&player).unwrap(), b"stale");
        assert_eq!(fs::read(&fpk_path).unwrap(), b"previous pack");

        let _ = fs::remove_dir_all(&project_dir);
        let _ = fs::remove_dir_all(&export_dir);
    }

    #[test]
    fn generate_pixel_sprite_creates_png_and_spritesheet() {
        let dir = std::env::temp_dir().join("flopr_mcp_pixel_sprite_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "PixelTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let res = rt.execute_tool(
            "generate_pixel_sprite",
            &json!({
                "path": "assets/textures/hero.png",
                "width": 16,
                "height": 16,
                "palette": "edg32",
                "ramps": {
                    "skin": { "base": "#38b764", "steps": 4, "hue_shift_deg": 12.0 }
                },
                "ops": [
                    { "op": "shaded_sphere", "cx": 8, "cy": 8, "radius": 5, "ramp": "skin" }
                ],
                "frames": [
                    { "ops": [{ "op": "pixel", "x": 6, "y": 7, "color": "cloud" }] },
                    { "ops": [{ "op": "pixel", "x": 6, "y": 8, "color": "cloud" }] }
                ],
                "auto_outline": "obsidian"
            }),
            None,
        );
        assert!(res.ok);
        assert_eq!(res.result["path"], "assets/textures/hero.png");
        assert_eq!(res.result["sheet_grid"], json!([2, 1]));
        assert_eq!(res.result["width"], 32);
        assert_eq!(res.result["height"], 16);
        assert!(dir.join("assets/textures/hero.png").is_file());

        let scaled = rt.execute_tool(
            "generate_pixel_sprite",
            &json!({
                "path": "assets/textures/gem.png",
                "width": 8,
                "height": 8,
                "palette": "pico8",
                "ops": [{ "op": "circle", "cx": 4, "cy": 4, "radius": 3, "color": "blue" }],
                "preview_scale": 4
            }),
            None,
        );
        assert!(scaled.ok);
        assert!(scaled.result["preview_path"].is_null());
        assert!(!dir.join(".flopr_tmp").exists());
        let b64 = scaled.screenshot_png_base64.as_deref().unwrap();
        let bytes = decode_base64_for_test(b64);
        let pimg = image::load_from_memory(&bytes).unwrap();
        assert_eq!(pimg.width(), 32);
        assert_eq!(pimg.height(), 32);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generate_sfx_creates_wav_ron_and_variations() {
        let dir = std::env::temp_dir().join("flopr_mcp_sfx_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "SfxTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let laser = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/laser.wav",
                "preset": "laser",
                "style": "modern",
                "save_spec": true
            }),
            None,
        );
        assert!(laser.ok, "{:?}", laser.error);
        assert!(dir.join("assets/audio/laser.wav").is_file());
        assert!(dir.join("assets/audio/laser.sfx.ron").is_file());
        assert!(laser.result["duration"].as_f64().unwrap() > 0.05);

        let ron_res = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/step.sfx.ron",
                "preset": "footstep",
                "surface": "metal",
                "variation": 0.25
            }),
            None,
        );
        assert!(ron_res.ok, "{:?}", ron_res.error);
        assert!(dir.join("assets/audio/step.sfx.ron").is_file());

        let errs = rt.audio.process_commands(
            rt.world.project_root.as_deref(),
            vec![flopr_core::AudioCommand::PlaySfx {
                path: String::from("assets/audio/step.sfx.ron"),
                volume: 0.8,
                pitch: 1.0,
            }],
        );
        assert!(errs.is_empty(), "{errs:?}");

        let vars = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "assets/audio/hit.wav",
                "preset": "hit",
                "variations": 3,
                "variation": 0.25
            }),
            None,
        );
        assert!(vars.ok, "{:?}", vars.error);
        assert_eq!(vars.result["saved_paths"].as_array().unwrap().len(), 3);
        assert!(dir.join("assets/audio/hit_1.wav").is_file());
        assert!(dir.join("assets/audio/hit_2.wav").is_file());
        assert!(dir.join("assets/audio/hit_3.wav").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generate_music_and_generate_art_create_assets() {
        let dir = std::env::temp_dir().join("flopr_mcp_music_art_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "AssetTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let wav_music = rt.execute_tool(
            "generate_music",
            &json!({
                "path": "assets/audio/town.wav",
                "preset": "cozy_town",
                "bars": 1,
                "sample_rate": 22050,
                "save_spec": true
            }),
            None,
        );
        assert!(wav_music.ok, "{:?}", wav_music.error);
        assert!(dir.join("assets/audio/town.wav").is_file());
        assert!(dir.join("assets/audio/town.music.ron").is_file());
        assert!(wav_music.result["duration"].as_f64().unwrap() > 1.0);

        let ron_music = rt.execute_tool(
            "generate_music",
            &json!({
                "path": "assets/audio/boss.music.ron",
                "preset": "boss_synth",
                "bars": 1,
                "sample_rate": 22050
            }),
            None,
        );
        assert!(ron_music.ok, "{:?}", ron_music.error);
        assert!(dir.join("assets/audio/boss.music.ron").is_file());
        let music_errs = rt.audio.process_commands(
            rt.world.project_root.as_deref(),
            vec![flopr_core::AudioCommand::PlayMusic {
                path: String::from("assets/audio/boss.music.ron"),
                volume: 0.7,
                looping: true,
            }],
        );
        assert!(music_errs.is_empty(), "{music_errs:?}");

        let art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/orb.png",
                "width": 128,
                "height": 128,
                "ssaa": 2,
                "palette": "fantasy",
                "layers": [
                    {
                        "name": "orb",
                        "shape": { "shape": "circle", "cx": 64.0, "cy": 64.0, "r": 40.0 },
                        "fill": { "type": "solid", "color": "emerald" },
                        "shading": { "mode": "cel", "steps": 3, "bevel_px": 40.0 },
                        "outline": { "width": 3.0 }
                    }
                ],
                "frames": [
                    {},
                    { "layer_transforms": { "orb": { "translate": [0.0, -4.0] } } }
                ],
                "save_spec": true
            }),
            None,
        );
        assert!(art.ok, "{:?}", art.error);
        assert!(dir.join("assets/textures/orb.png").is_file());
        assert!(dir.join("assets/textures/orb.art.ron").is_file());
        assert_eq!(art.result["sheet_grid"], json!([2, 1]));
        assert_eq!(art.result["pixel_art"], json!(false));
        assert_eq!(art.result["art_quality"]["flat_single_primitive"], json!(false));
        assert_eq!(art.result["art_quality"]["warnings"], json!([]));

        let bad_art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/flat_mask.png",
                "width": 64,
                "height": 64,
                "layers": [
                    {
                        "name": "mask",
                        "color": "#ff0000",
                        "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 24.0 }
                    }
                ]
            }),
            None,
        );
        assert!(bad_art.ok, "{:?}", bad_art.error);
        assert_eq!(bad_art.result["art_quality"]["flat_single_primitive"], json!(true));
        let bad_warns = bad_art.result["art_quality"]["warnings"].as_array().unwrap();
        assert!(bad_warns.len() >= 2);

        let anim_art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/arm_anim.png",
                "width": 128,
                "height": 128,
                "ssaa": 1,
                "palette": "fantasy",
                "layers": [
                    {
                        "name": "arm",
                        "pivot": [64.0, 64.0],
                        "shape": { "shape": "capsule", "ax": 64.0, "ay": 64.0, "bx": 92.0, "by": 64.0, "ra": 8.0 },
                        "fill": { "type": "solid", "color": "cobalt" }
                    },
                    {
                        "name": "sword",
                        "parent": "arm",
                        "shape": { "shape": "circle", "cx": 96.0, "cy": 64.0, "r": 10.0 },
                        "fill": { "type": "solid", "color": "gold" }
                    }
                ],
                "animation": {
                    "frame_count": 4,
                    "loop_cycle": true,
                    "keyframes": [
                        { "t": 0.0, "easing": "ease_in_out", "layer_transforms": { "arm": { "rotate_deg": 0.0 } } },
                        { "t": 0.5, "easing": "ease_in_out", "layer_transforms": { "arm": { "rotate_deg": -60.0 } } }
                    ]
                }
            }),
            None,
        );
        assert!(anim_art.ok, "{:?}", anim_art.error);
        assert_eq!(anim_art.result["sheet_grid"], json!([4, 1]));
        assert_eq!(anim_art.result["frame_count"], json!(4));
        assert!(dir.join("assets/textures/arm_anim.png").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

