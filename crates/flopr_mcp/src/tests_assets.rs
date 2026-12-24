use crate::*;
use flopr_core::{UiKind, UiTextAlign};
use serde_json::json;
use std::fs;

    #[test]
    fn batch_spawn_update_ui_ref_and_map_globals() {
        let dir = std::env::temp_dir().join("flopr_mcp_batch_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "BatchTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);
        assert_eq!(
            rt.world.project_config.as_ref().unwrap().ui_reference_size,
            [1280.0, 720.0]
        );

        let batch_spawn = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Hero",
                        "position": [0.0, 0.0, 0.0],
                        "sprite": { "size": [32.0, 32.0], "sheet_grid": [4, 1] },
                        "animation": {
                            "current_clip": "idle",
                            "clips": {
                                "idle": { "start_frame": 0, "end_frame": 1, "fps": 4.0, "looping": true },
                                "run": { "start_frame": 2, "end_frame": 3, "fps": 10.0, "looping": true }
                            }
                        }
                    },
                    {
                        "name": "Dialog",
                        "ui": {
                            "kind": "label",
                            "text": "Hello world",
                            "align": "center",
                            "wrap": true,
                            "visible_chars": 5
                        }
                    }
                ]
            }),
            None,
        );
        assert!(batch_spawn.ok);
        assert_eq!(batch_spawn.result["count"], 2);
        assert_eq!(batch_spawn.result["entities"][0]["name"], "Hero");
        assert_eq!(batch_spawn.result["entities"][1]["name"], "Dialog");

        let batch_update = rt.execute_tool(
            "update_entities",
            &json!({
                "updates": [
                    { "name": "Hero", "position": [40.0, 12.0, 0.0] },
                    { "name": "Dialog", "ui": { "align": "right", "visible_chars": null } }
                ]
            }),
            None,
        );
        assert!(batch_update.ok);
        assert_eq!(batch_update.result["count"], 2);

        let hid = rt.world.find_id_by_name("Hero").unwrap();
        let hdata = rt.world.get_entity_data(hid).unwrap();
        assert!((hdata.transform.position[0] - 40.0).abs() < 0.01);
        assert_eq!(hdata.animation.as_ref().unwrap().clips.len(), 2);

        let did = rt.world.find_id_by_name("Dialog").unwrap();
        let ddata = rt.world.get_entity_data(did).unwrap();
        assert!(matches!(
            ddata.ui.unwrap().kind,
            UiKind::Label {
                align: UiTextAlign::Right,
                wrap: true,
                visible_chars: None,
                ..
            }
        ));

        let g = rt.execute_tool(
            "set_global",
            &json!({ "key": "party", "value": { "gold": 50, "members": ["A", "B"] } }),
            None,
        );
        assert!(g.ok);
        let got = rt.execute_tool("get_globals", &json!({}), None);
        assert_eq!(got.result["globals"]["party"]["gold"], 50);
        assert_eq!(got.result["globals"]["party"]["members"][1], "B");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_game_wasm_target_generates_web_bundle() {
        let dir = std::env::temp_dir().join(format!("flopr_mcp_wasm_export_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "WebGame", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);
        let icon = image::RgbaImage::from_pixel(32, 32, image::Rgba([40, 180, 240, 255]));
        icon.save(dir.join("assets/textures/icon.png")).unwrap();
        let cfg_res = rt.execute_tool(
            "set_project_settings",
            &json!({ "icon_path": "assets/textures/icon.png" }),
            None,
        );
        assert!(cfg_res.ok);

        let wasm_dir = dir.join("web_out");
        let exported = rt.execute_tool(
            "export_game",
            &json!({ "output_dir": wasm_dir.display().to_string(), "target": "wasm" }),
            None,
        );
        assert!(exported.ok);
        assert_eq!(exported.result["target"], "wasm");
        assert_eq!(exported.result["favicon_applied"], true);
        assert!(wasm_dir.join("game.fpk").exists());
        assert!(wasm_dir.join("index.html").exists());
        assert!(wasm_dir.join("wasm_loader.js").exists());
        assert!(wasm_dir.join("favicon.png").exists());
        assert!(wasm_dir.join("README_WASM.txt").exists());
        if exported.result["player_bundled"] == true {
            assert!(wasm_dir.join("flopr_player.js").is_file());
            assert!(wasm_dir.join("flopr_player_bg.wasm").is_file());
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block3_mcp_scene_settings_and_extended_entity_patch() {
        let mut rt = EngineRuntime::new_headless();
        let sc_res = rt.execute_tool(
            "set_scene_settings",
            &json!({
                "light2d_ambient": [0.2, 0.25, 0.4, 1.0],
                "post_process": {
                    "bloom_intensity": 0.45,
                    "vignette": 0.3
                }
            }),
            None,
        );
        assert!(sc_res.ok);
        assert!((rt.world.light2d_ambient.unwrap()[2] - 0.4).abs() < 1e-5);
        assert!((rt.world.post_process.bloom_intensity - 0.45).abs() < 1e-5);
        assert!((rt.world.post_process.vignette - 0.3).abs() < 1e-5);

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "HeroFx",
                "persistent": true,
                "sprite": {
                    "size": [48.0, 48.0],
                    "y_sort": true,
                    "shader": "shaders/glow.wgsl",
                    "shader_params": [1.0, 0.5, 0.25, 1.0]
                },
                "camera": {
                    "mode": "ortho2d",
                    "active": true,
                    "zoom": 1.5,
                    "virtual_height": 360.0
                },
                "light2d": {
                    "color": [1.0, 0.9, 0.5],
                    "intensity": 1.8,
                    "radius": 220.0
                },
                "anim_player": {
                    "current_clip": "idle",
                    "playing": true,
                    "speed": 1.25
                }
            }),
            None,
        );
        assert!(sp.ok);
        let id = sp.result["id"].as_u64().unwrap();
        let ent = rt.world.get_entity_data(id).unwrap();
        assert!(ent.persistent);
        let sprite = ent.sprite.unwrap();
        assert!(sprite.y_sort);
        assert_eq!(sprite.shader.as_deref(), Some("shaders/glow.wgsl"));
        assert_eq!(sprite.shader_params, [1.0, 0.5, 0.25, 1.0]);
        let cam = ent.camera.unwrap();
        assert_eq!(cam.virtual_height, Some(360.0));
        let light = ent.light2d.unwrap();
        assert!((light.radius - 220.0).abs() < 1e-4);
        let ap = ent.anim_player.unwrap();
        assert_eq!(ap.current_clip, "idle");
        assert!(ap.playing);
    }

    #[test]
    fn block4_android_export_project_and_touch_simulation() {
        let dir = std::env::temp_dir().join("flopr_mcp_android_export_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "DroidDash", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);

        let touch_start = rt.execute_tool(
            "simulate_input",
            &json!({ "touch_id": 7, "touch_phase": "start", "touch_pos": [150.0, 220.0] }),
            None,
        );
        assert!(touch_start.ok);
        assert_eq!(touch_start.result["touch_count"], 1);
        assert!(rt.world.input.touch_by_id(7).is_some());

        let touch_end = rt.execute_tool(
            "simulate_input",
            &json!({ "touch_id": 7, "touch_phase": "end", "touch_pos": [160.0, 225.0] }),
            None,
        );
        assert!(touch_end.ok);
        assert_eq!(touch_end.result["touch_count"], 0);

        let android_dir = dir.join("android_out");
        let exported = rt.execute_tool(
            "export_game",
            &json!({
                "output_dir": android_dir.display().to_string(),
                "target": "android",
                "package_id": "com.example.droiddash",
                "orientation": "portrait",
                "build_apk": false
            }),
            None,
        );
        assert!(exported.ok);
        assert_eq!(exported.result["target"], "android");
        assert_eq!(exported.result["package_id"], "com.example.droiddash");
        assert_eq!(exported.result["orientation"], "sensorPortrait");
        assert!(android_dir.join("app/src/main/assets/game.fpk").is_file());
        assert!(android_dir.join("app/src/main/AndroidManifest.xml").is_file());
        assert!(android_dir.join("app/build.gradle").is_file());
        assert!(android_dir.join("settings.gradle").is_file());
        assert!(android_dir.join("app/src/main/res/values/strings.xml").is_file());
        assert!(android_dir.join("app/src/main/res/mipmap-xxxhdpi/ic_launcher.png").is_file());
        assert!(android_dir.join("build_android.ps1").is_file());
        assert!(android_dir.join("README_ANDROID.txt").is_file());

        let manifest = fs::read_to_string(android_dir.join("app/src/main/AndroidManifest.xml")).unwrap();
        assert!(manifest.contains("sensorPortrait"));
        assert!(manifest.contains("flopr_player"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parent_by_name_in_spawn_and_update() {
        let mut rt = EngineRuntime::new_headless();

        let batch = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    { "name": "Rooms", "tag": "group" },
                    { "name": "Room0", "parent": "Rooms", "sprite": { "size": [32.0, 32.0] } }
                ]
            }),
            None,
        );
        assert!(batch.ok, "batch failed: {:?}", batch.error);
        let rooms_id = batch.result["entities"][0]["id"].as_u64().unwrap();
        let room0_id = batch.result["entities"][1]["id"].as_u64().unwrap();
        let room0 = rt.world.get_entity_data(room0_id).unwrap();
        assert_eq!(room0.parent, Some(rooms_id));

        let extra_group = rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Characters", "tag": "group" }),
            None,
        );
        assert!(extra_group.ok);
        let chars_id = extra_group.result["id"].as_u64().unwrap();

        let reparent = rt.execute_tool(
            "update_entity",
            &json!({ "name": "Room0", "parent": "Characters" }),
            None,
        );
        assert!(reparent.ok, "reparent failed: {:?}", reparent.error);
        assert_eq!(
            rt.world.get_entity_data(room0_id).unwrap().parent,
            Some(chars_id)
        );

        let unparent = rt.execute_tool(
            "update_entity",
            &json!({ "name": "Room0", "parent": null }),
            None,
        );
        assert!(unparent.ok);
        assert_eq!(rt.world.get_entity_data(room0_id).unwrap().parent, None);

        let missing = rt.execute_tool(
            "spawn_entity",
            &json!({ "name": "Orphan", "parent": "DoesNotExist" }),
            None,
        );
        assert!(!missing.ok);
    }

    #[test]
    fn set_project_settings_and_new_fields_roundtrip() {
        let dir = std::env::temp_dir().join("flopr_mcp_project_settings_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "name": "SettingsTest", "path": dir.display().to_string() }),
            None,
        );
        assert!(created.ok);

        let updated = rt.execute_tool(
            "set_project_settings",
            &json!({
                "icon_path": "assets/textures/app_icon.png",
                "default_font": "assets/fonts/ui.ttf",
                "window_size": [1600, 900],
                "fullscreen": true,
                "vsync": false,
                "ui_reference_size": [1920.0, 1080.0],
                "gravity": [0.0, 0.0],
                "android": {
                    "package_id": "com.studio.settingstest",
                    "orientation": "portrait",
                    "icon_path": "assets/textures/android_icon.png"
                },
                "startup": {
                    "enabled": true,
                    "logo_mode": "custom_image",
                    "custom_logo_path": "assets/textures/splash.png",
                    "min_duration": 0.4,
                    "scene_transition_overlay": false
                }
            }),
            None,
        );
        assert!(updated.ok, "set_project_settings failed: {:?}", updated.error);

        let mut rt2 = EngineRuntime::new_headless();
        rt2.open_project(&dir).unwrap();
        let cfg = rt2.world.project_config.as_ref().unwrap();
        assert_eq!(cfg.icon_path.as_deref(), Some("assets/textures/app_icon.png"));
        assert_eq!(cfg.android.package_id, "com.studio.settingstest");
        assert_eq!(cfg.android.orientation, "portrait");
        assert_eq!(cfg.android.icon_path.as_deref(), Some("assets/textures/android_icon.png"));
        assert_eq!(cfg.default_font.as_deref(), Some("assets/fonts/ui.ttf"));
        assert_eq!(cfg.window_size, [1600, 900]);
        assert!(cfg.fullscreen);
        assert!(!cfg.vsync);
        assert_eq!(cfg.ui_reference_size, [1920.0, 1080.0]);
        assert_eq!(cfg.gravity, [0.0, 0.0]);
        assert_eq!(
            cfg.startup.logo_mode,
            flopr_core::StartupLogoMode::CustomImage
        );
        assert_eq!(
            cfg.startup.custom_logo_path.as_deref(),
            Some("assets/textures/splash.png")
        );
        assert_eq!(cfg.startup.min_duration, 0.4);
        assert!(!cfg.startup.scene_transition_overlay);

        let sp = rt2.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Prop",
                        "sprite": { "size": [32.0, 64.0], "pivot": [0.5, 0.0], "y_sort": true, "y_sort_offset": -4.0 }
                    },
                    {
                        "name": "Cam",
                        "camera": { "mode": "ortho2d", "virtual_width": 640.0, "virtual_height": 360.0, "aspect_mode": "fit" }
                    },
                    {
                        "name": "Card",
                        "ui": { "kind": "panel", "show_focus_ring": false, "focus_color": [1.0, 0.0, 0.0, 1.0], "corner_radius": 10.0, "shadow_color": [0.0, 0.0, 0.0, 0.5], "shadow_offset": [3.0, 4.0] }
                    },
                    {
                        "name": "Btn",
                        "ui": { "kind": "button", "pressed_color": [0.1, 0.2, 0.3, 1.0], "border_width": 2.0, "corner_radius": 6.0 }
                    },
                    {
                        "name": "Lbl",
                        "ui": { "kind": "label", "shadow_color": [0.0, 0.0, 0.0, 0.8], "shadow_offset": [1.0, 2.0] }
                    }
                ]
            }),
            None,
        );
        assert!(sp.ok, "spawn failed: {:?}", sp.error);

        let prop = rt2.world.get_entity_data(sp.result["entities"][0]["id"].as_u64().unwrap()).unwrap();
        let ps = prop.sprite.unwrap();
        assert_eq!(ps.pivot, [0.5, 0.0]);
        assert_eq!(ps.y_sort_offset, -4.0);

        let cam = rt2.world.get_entity_data(sp.result["entities"][1]["id"].as_u64().unwrap()).unwrap();
        let cc = cam.camera.unwrap();
        assert_eq!(cc.virtual_width, Some(640.0));
        assert_eq!(cc.aspect_mode, flopr_core::CameraAspectMode::Fit);

        let card = rt2.world.get_entity_data(sp.result["entities"][2]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(!card.show_focus_ring);
        assert_eq!(card.focus_color, Some([1.0, 0.0, 0.0, 1.0]));
        assert!(matches!(card.kind, UiKind::Panel { corner_radius, shadow_color, shadow_offset, .. } if (corner_radius - 10.0).abs() < 1e-4 && shadow_color.is_some() && shadow_offset == [3.0, 4.0]));

        let btn = rt2.world.get_entity_data(sp.result["entities"][3]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(matches!(btn.kind, UiKind::Button { corner_radius, border_width, pressed_color, .. } if (corner_radius - 6.0).abs() < 1e-4 && (border_width - 2.0).abs() < 1e-4 && pressed_color.is_some()));

        let lbl = rt2.world.get_entity_data(sp.result["entities"][4]["id"].as_u64().unwrap()).unwrap().ui.unwrap();
        assert!(matches!(lbl.kind, UiKind::Label { shadow_color, shadow_offset, .. } if shadow_color.is_some() && shadow_offset == [1.0, 2.0]));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_project_inspect_ui_and_art_variants() {
        let dir = std::env::temp_dir().join("flopr_mcp_validate_ui_art_test");
        let _ = fs::remove_dir_all(&dir);

        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "DiagTest", "view_mode": "2d" }),
            None,
        );
        assert!(created.ok);

        let clean = rt.execute_tool("validate_project", &json!({}), None);
        assert!(clean.ok);
        assert_eq!(clean.result["ok"], true);

        fs::write(dir.join("scripts/bad.rhai"), "fn on_start( {").unwrap();
        let sp_res = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Broken",
                        "sprite": { "texture": "assets/textures/nope.png", "size": [16.0, 16.0] },
                        "script_path": "scripts/missing.rhai"
                    },
                    {
                        "name": "UiRoot",
                        "ui": { "kind": "panel", "anchor": "top_left", "offset": [10.0, 10.0], "size": [200.0, 100.0] }
                    },
                    {
                        "name": "BtnA",
                        "ui": { "kind": "button", "anchor": "top_left", "offset": [20.0, 20.0], "size": [100.0, 40.0], "text": "A", "event": "a" }
                    },
                    {
                        "name": "BtnB",
                        "ui": { "kind": "button", "anchor": "top_left", "offset": [40.0, 30.0], "size": [100.0, 40.0], "text": "B", "event": "b" }
                    },
                    {
                        "name": "BtnOffscreen",
                        "ui": { "kind": "button", "anchor": "top_left", "offset": [2000.0, 1200.0], "size": [80.0, 30.0], "text": "C", "event": "c" }
                    }
                ]
            }),
            None,
        );
        assert!(sp_res.ok, "spawn_entities failed: {:?}", sp_res.error);

        let invalid = rt.execute_tool("validate_project", &json!({}), None);
        assert!(invalid.ok);
        assert_eq!(invalid.result["ok"], false);
        assert!(invalid.result["errors"].as_array().unwrap().len() >= 3);

        let ui_diag = rt.execute_tool(
            "inspect_ui_layout",
            &json!({ "width": 1280, "height": 720 }),
            None,
        );
        assert!(ui_diag.ok);
        assert!(!ui_diag.result["overlaps"].as_array().unwrap().is_empty());
        assert!(
            ui_diag.result["elements"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["out_of_bounds"] == true)
        );

        let art_res = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/gem.png",
                "width": 96,
                "height": 96,
                "ssaa": 1,
                "palette": "fantasy",
                "layers": [
                    {
                        "name": "core",
                        "shape": { "shape": "circle", "cx": 48.0, "cy": 48.0, "r": 24.0 },
                        "fill": { "type": "solid", "color": "cobalt" }
                    }
                ],
                "scatters": [
                    {
                        "seed": 7,
                        "count": 4,
                        "region": [12.0, 12.0, 72.0, 72.0],
                        "min_distance": 12.0,
                        "layers": [
                            {
                                "shape": { "shape": "circle", "cx": 0.0, "cy": 0.0, "r": 3.0 },
                                "fill": { "type": "solid", "color": "gold" }
                            }
                        ]
                    }
                ],
                "variants": [
                    {
                        "suffix": "_fire",
                        "color_overrides": { "core": "crimson" }
                    }
                ]
            }),
            None,
        );
        assert!(art_res.ok, "generate_art failed: {:?}", art_res.error);
        assert!(dir.join("assets/textures/gem.png").is_file());
        assert!(dir.join("assets/textures/gem_fire.png").is_file());
        assert_eq!(art_res.result["variants"].as_array().unwrap().len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_spawn_terrain3d_and_procedural_material_and_set_tiles_autotile() {
        let dir = std::env::temp_dir().join("flopr_mcp_phase2_terrain_ui_tiles_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "Phase2Test" }),
                None,
            )
            .ok
        );

        let sp = rt.execute_tool(
            "spawn_entities",
            &json!({
                "entities": [
                    {
                        "name": "Valley",
                        "terrain3d": {
                            "preset": "alpine_valley",
                            "width": 60.0,
                            "depth": 60.0,
                            "height_scale": 10.0,
                            "resolution_x": 16,
                            "resolution_z": 16,
                            "flatten_zones": [{ "center": [0.0, 0.0], "radius": 8.0, "height": 0.0, "blend": 4.0 }]
                        },
                        "material3d": {
                            "pattern": "grass",
                            "pattern_scale": 2.0,
                            "pattern_strength": 0.6
                        }
                    },
                    {
                        "name": "Tiles",
                        "tilemap": { "tile_size": [16.0, 16.0], "solid": true }
                    },
                    {
                        "name": "Toolbar",
                        "ui": {
                            "kind": "hbox",
                            "size": [300.0, 60.0],
                            "spacing": 6.0,
                            "padding": 4.0,
                            "align": "center",
                            "justify": "center"
                        }
                    },
                    {
                        "name": "InvGrid",
                        "ui": {
                            "kind": "grid_container",
                            "size": [200.0, 200.0],
                            "columns": 3,
                            "spacing": [12.0, 6.0]
                        }
                    }
                ]
            }),
            None,
        );
        assert!(sp.ok, "spawn_entities failed: {:?}", sp.error);

        let ter_id = rt.world.find_id_by_name("Valley").unwrap();
        let ter_data = rt.world.get_entity_data(ter_id).unwrap();
        assert_eq!(
            ter_data.terrain3d.as_ref().unwrap().preset,
            flopr_core::TerrainPreset3D::AlpineValley
        );
        assert_eq!(
            ter_data.material3d.as_ref().unwrap().pattern,
            flopr_core::MaterialPattern3D::Grass
        );

        let st = rt.execute_tool(
            "set_tiles",
            &json!({
                "name": "Tiles",
                "fill_rects": [{ "x0": 0, "y0": 0, "x1": 2, "y1": 2, "tile": 99 }],
                "autotile": {
                    "nine_slice": [1, 2, 3, 4, 5, 6, 7, 8, 9],
                    "match_tiles": [99]
                }
            }),
            None,
        );
        assert!(st.ok, "set_tiles failed: {:?}", st.error);
        assert_eq!(st.result["tile_count"], 9);
        assert_eq!(st.result["autotiled"], 9);

        let tiles_id = rt.world.find_id_by_name("Tiles").unwrap();
        let tm = rt.world.get_entity_data(tiles_id).unwrap().tilemap.unwrap();
        assert_eq!(tm.tiles[&(1, 1)], 5);
        assert_eq!(tm.tiles[&(0, 2)], 1);
        assert_eq!(tm.tiles[&(2, 0)], 9);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn standalone_generators_work_without_open_project() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_mcp_standalone_gen_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let out_str = dir.display().to_string();

        let mut rt = EngineRuntime::new_headless();
        assert!(rt.world.project_root.is_none());

        let px = rt.execute_tool(
            "generate_pixel_sprite",
            &json!({
                "path": "standalone_gem.png",
                "output_dir": out_str,
                "width": 8,
                "height": 8,
                "palette": "pico8",
                "ops": [{ "op": "circle", "cx": 4, "cy": 4, "radius": 3, "color": "blue" }],
                "preview_scale": 2
            }),
            None,
        );
        assert!(px.ok, "pixel failed: {:?}", px.error);
        assert_eq!(px.result["standalone"], true);
        assert!(dir.join("standalone_gem.png").is_file());

        let art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": dir.join("abs_orb.png").display().to_string(),
                "width": 64,
                "height": 64,
                "ssaa": 1,
                "layers": [{
                    "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 20.0 },
                    "fill": { "type": "solid", "color": "#4ecdc4" }
                }]
            }),
            None,
        );
        assert!(art.ok, "art failed: {:?}", art.error);
        assert_eq!(art.result["standalone"], true);
        assert!(dir.join("abs_orb.png").is_file());

        let sfx = rt.execute_tool(
            "generate_sfx",
            &json!({
                "path": "coin.wav",
                "output_dir": out_str,
                "preset": "coin",
                "save_spec": true
            }),
            None,
        );
        assert!(sfx.ok, "sfx failed: {:?}", sfx.error);
        assert_eq!(sfx.result["standalone"], true);
        assert!(dir.join("coin.wav").is_file());
        assert!(dir.join("coin.sfx.ron").is_file());

        let mus = rt.execute_tool(
            "generate_music",
            &json!({
                "path": "theme.wav",
                "output_dir": out_str,
                "preset": "cozy_town",
                "bars": 2
            }),
            None,
        );
        assert!(mus.ok, "music failed: {:?}", mus.error);
        assert_eq!(mus.result["standalone"], true);
        assert!(dir.join("theme.wav").is_file());

        let m3d = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "prop_crate.glb",
                "output_dir": out_str,
                "script": r##"
                    model_name("Crate");
                    mat("wood", #{ color: "#8b5a2b", metallic: 0.0, roughness: 0.7 });
                    add_part("box", bevel_box([0.6, 0.6, 0.6], 0.04, 1), "wood");
                "##,
                "preview": true,
                "preview_mode": "single",
                "preview_path": "prop_crate_preview.png"
            }),
            None,
        );
        assert!(m3d.ok, "model3d failed: {:?}", m3d.error);
        assert_eq!(m3d.result["standalone"], true);
        assert!(dir.join("prop_crate.glb").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
