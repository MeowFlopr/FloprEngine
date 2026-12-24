use crate::EngineRuntime;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn call(rt: &mut EngineRuntime, tool: &str, args: Value) -> Value {
    let response = rt.execute_tool(tool, &args, None);
    assert!(response.ok, "{tool}: {:?}", response.error);
    response.result
}

fn project() -> (Project, EngineRuntime) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "flopr_playtest_{}_{:?}_{nonce}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir(&path).unwrap();
    let project = Project(path);
    let mut rt = EngineRuntime::new_headless();
    call(&mut rt, "create_project", json!({"path": project.0}));
    call(&mut rt, "save_scene", json!({"path": "scenes/b.ron"}));
    (project, rt)
}

#[test]
fn playtest_restores_save_target_after_real_scene_change() {
    for next in [
        r#"load_scene("scenes/b.ron");"#,
        r#"if !is_transitioning() { transition_to_scene("scenes/b.ron", 0.3); }"#,
    ] {
        let (dir, mut rt) = project();
        let other = dir.0.join("scenes/b.ron");
        let original = fs::read(&other).unwrap();
        call(
            &mut rt,
            "write_script",
            json!({
                "path": "scripts/go.rhai", "source": format!("fn on_update(dt) {{ set_global(\"ticket\", 1); {next} }}")
            }),
        );
        call(
            &mut rt,
            "spawn_entity",
            json!({"name":"Driver", "script_path":"scripts/go.rhai"}),
        );
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({
                "phases":[
                    {"assertions":[{"type":"scene_is","path":"scenes/main.ron"}]},
                    {"frames":40, "assertions":[
                        {"type":"exists","entity":"Driver","expected":false},
                        {"type":"scene_is","path":"scenes/b.ron"},
                        {"type":"global_equals","key":"ticket","value":1}
                    ]}
                ]
            }),
        );
        assert_eq!(result["passed"], true, "{result}");
        assert!(rt.world.find_id_by_name("Driver").is_some());
        call(&mut rt, "save_scene", json!({}));
        assert!(
            fs::read(other).unwrap() == original,
            "overwrote destination scene"
        );
        assert_eq!(
            rt.world.active_scene_path,
            Some(dir.0.join("scenes/main.ron"))
        );
    }
}

#[test]
fn story_checks_actual_choices_and_rejects_fake_or_repeated_branches() {
    let (_dir, mut rt) = project();
    let mut story = json!({
        "title":"Поверх голоса","title_from_user":true,
        "premise":"На станции одна лента","central_conflict":"Дрезине нужен записанный приказ",
        "ending_hook":"Сохранить голос и уйти пешком или уехать, стерев запись",
        "grounded_details":["треснувшая пломба","катушка с лентой","лист отправлений"],
        "characters":[{"name":"Ира","role":"дежурная","subtext":"Боится потерять голос","voice_rules":"Короткие приказы"}],
        "acts":[{"name":"Архив","goal":"Добраться до станции","obstacle":"Нет приказа",
            "cost":"Запись или время","core_verb":"Записать","world_change":"Меняется маршрут",
            "outcomes":[
                {"id":"walk","checks":[{"type":"global_equals","key":"kept","value":true},{"type":"dialogue_active","source":"Desk","node_id":"walk"}]},
                {"id":"ride","checks":[{"type":"global_equals","key":"kept","value":false},{"type":"quest_status","quest_id":"rail","expected":"active"}]}
            ]}]
    });
    call(&mut rt, "set_story_bible", story.clone());
    call(
        &mut rt,
        "build_scene_blueprint",
        json!({"entities":[
            {"name":"Player","tag":"player"},
            {"name":"Desk","interactable":{"radius":80.0},"quest_tracker":{"quests":[{"id":"rail","title":"Дрезина"}]},
             "dialogue":{"start_node":"start","nodes":[
              {"id":"start","speaker":"Ира","text":"Стираем?","choices":[
                {"text":"Оставь","next":"walk","effects":[{"type":"set_global","key":"kept","value":true}]},
                {"text":"Пиши","effects":[{"type":"set_global","key":"kept","value":false},{"type":"start_quest","quest_id":"rail"}]}
              ]},{"id":"walk","speaker":"Ира","text":"Тогда пешком."}]}}
        ]}),
    );
    call(
        &mut rt,
        "build_ui_screen",
        json!({"preset":"dialogue_box","bind_dialogue":true,"choice_count":2}),
    );
    call(&mut rt, "save_scene", json!({}));
    let path = rt.world.project_root.clone().unwrap();
    rt = EngineRuntime::new_headless();
    rt.open_project(path).unwrap();
    assert_eq!(
        rt.world.interact_prompt_ui.as_deref(),
        Some("InteractPrompt")
    );
    assert_eq!(rt.world.dialogue.ui_binding.choice_uis.len(), 2);
    for (key, id, pass) in [
        ("1", "walk", true),
        ("2", "ride", true),
        ("1", "ride", false),
    ] {
        let res = call(
            &mut rt,
            "verify_playtest",
            json!({"phases":[
                {"steps":[{"keys_down":["e"],"frames":2},{"keys_up":["e"],"frames":10}],
                 "assertions":[{"type":"ui_text","entity":"DialogueSpeaker","equals":"Ира"},
                    {"type":"motion","property":"opacity","entity":"DialogueSpeaker","end":1}]},
                {"steps":[{"keys_down":[key],"frames":1},{"keys_up":[key],"frames":1}],"expect_outcome":id}
            ]}),
        );
        assert_eq!(res["passed"], pass, "{res}");
    }
    let fake = rt.execute_tool(
        "verify_playtest",
        &json!({"set_globals":{"kept":false},"expect_outcome":"ride"}),
        None,
    );
    assert!(!fake.ok);
    story["acts"][0]["outcomes"][1]["checks"] = story["acts"][0]["outcomes"][0]["checks"].clone();
    assert!(!rt.execute_tool("set_story_bible", &story, None).ok);
    call(
        &mut rt,
        "spawn_entity",
        json!({"name":"Broken","dialogue":{"nodes":[{"id":"start","speaker":"Visitor","text":"Hello","next":"missing"}]}}),
    );
    let audit = call(&mut rt, "audit_slop", json!({}));
    assert_eq!(audit["metrics"]["story_outcomes"], 2);
    assert!(audit["blockers"].to_string().contains("missing node"));
    assert!(audit["warnings"].to_string().contains("visitor"));

    story["acts"][0]["outcomes"][1]["checks"] =
        json!([{"type":"global_equals","key":"kept","value":true}]);
    call(&mut rt, "set_story_bible", story);
    let ambiguous = call(
        &mut rt,
        "verify_playtest",
        json!({"steps":[
            {"keys_down":["e"],"frames":2},{"keys_up":["e"],"frames":10},
            {"keys_down":["1"],"frames":1},{"keys_up":["1"],"frames":1}
        ],"expect_outcome":"walk"}),
    );
    assert_eq!(ambiguous["passed"], false);
    assert!(
        ambiguous["failures"]
            .to_string()
            .contains("also matches 'ride'")
    );
}

#[test]
fn menu_title_defaults_to_story_but_respects_explicit_text() {
    let (_dir, mut rt) = project();
    call(
        &mut rt,
        "set_story_bible",
        json!({
            "title":"Поверх голоса", "title_from_user":true, "sync_project_name":false,
            "ending_hook":"Стереть запись для вызова дрезины",
            "grounded_details":["треснувшая пломба","катушка с лентой","лист отправлений"]
        }),
    );
    for (title, expected) in [(None, "Поверх голоса"), (Some("Side B"), "Side B")] {
        call(
            &mut rt,
            "build_ui_screen",
            json!({"preset":"title_menu", "title":title}),
        );
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({
                "assertions":[{"type":"ui_text","entity":"TitleMenuTitle","equals":expected}]
            }),
        );
        assert_eq!(result["passed"], true, "{result}");
    }
}

#[test]
fn menu_bitmap_labels_fit_their_column_without_truncating_the_title() {
    let (_dir, mut rt) = project();
    for kind in [
        "comic_cutout",
        "retro_terminal",
        "editorial_poster",
        "minimal_edge_hud",
        "full_bleed_diegetic",
    ] {
        call(
            &mut rt,
            "build_ui_screen",
            json!({
                "preset":"title_menu","theme":{"ui_archetype":kind},
                "title":"Поверх голоса","subtitle":"Станция Коса    /    06:14"
            }),
        );
        let rects = rt.world.resolve_all_ui_rects(800.0, 450.0);
        let panel = rects[&rt.world.find_id_by_name("TitleMenu").unwrap()].0;
        for name in ["TitleMenuTitle", "TitleMenuSubtitle"] {
            let id = rt.world.find_id_by_name(name).unwrap();
            let rect = rects[&id].0;
            assert!(
                rect[0] >= panel[0] - 0.01 && rect[0] + rect[2] <= panel[0] + panel[2] + 0.01,
                "{kind} {name} {rect:?} outside {panel:?}"
            );
            let ui = rt.world.get_entity_data(id).unwrap().ui.unwrap();
            let flopr_core::UiKind::Label {
                text, font_size, ..
            } = ui.kind
            else {
                panic!("{name} must be a label");
            };
            if name == "TitleMenuTitle" {
                assert!(text.contains("Поверх голоса"));
            }
            assert!(
                font_size * text.chars().count() as f32 <= ui.size[0],
                "{kind} {name}"
            );
        }
    }
}

#[test]
fn menu_motion_is_measured_for_real_frames_and_can_be_disabled() {
    let (_dir, mut rt) = project();
    for fps in [30, 60] {
        call(
            &mut rt,
            "build_ui_screen",
            json!({"preset":"title_menu","title":"Ferry"}),
        );
        let args = json!({"dt":1.0/fps as f64,"phases":[
            {"steps":[{"mouse_pos":[0,0],"frames":fps/5}],"assertions":[{"type":"motion","entity":"TitleMenuTitle","property":"opacity","end":1,"max_step":0.26}]},
            {"click_ui":"PlayButton","frames":fps/5,"assertions":[
                {"type":"ui_clicked","entity":"PlayButton"},
                {"type":"motion","entity":"PlayButton","property":"press","end":0,"max_step":0.55},
                {"type":"motion","entity":"PlayButton","property":"highlight","end":1}
            ]}
        ]});
        let pass = call(&mut rt, "verify_playtest", args.clone());
        assert_eq!(pass["passed"], true, "{}", pass["failures"]);
        assert_eq!(pass["phase_results"][1]["motion"][0]["max"], 1.0);
        assert_eq!(
            pass["phase_results"][0]["motion"][0]["samples"],
            fps / 5 + 1
        );
        call(
            &mut rt,
            "build_ui_screen",
            json!({"preset":"title_menu","transition_ms":0}),
        );
        let instant = call(&mut rt, "verify_playtest", args);
        assert_eq!(instant["passed"], false);
    }
}

#[test]
fn paused_modal_fades_and_ignores_a_second_click_during_exit() {
    let (_dir, mut rt) = project();
    call(&mut rt, "build_ui_screen", json!({"preset":"pause_modal"}));
    let source = r#"
        fn on_start() {
            set_time_scale(0.0);
            set_global("count", 0);
            set_ui_visible("PauseModal", true);
        }
        fn on_event(name, data) {
            if name == "resume_game" {
                set_global("count", get_global("count") + 1);
                set_ui_visible("PauseModal", false);
            }
        }
    "#;
    call(
        &mut rt,
        "write_script",
        json!({"path":"scripts/paused.rhai","source":source}),
    );
    call(
        &mut rt,
        "spawn_entity",
        json!({"name":"PauseController","script_path":"scripts/paused.rhai"}),
    );
    for fps in [30, 60] {
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":1.0/fps as f64,"phases":[
                {"frames":fps/5+2,"assertions":[
                    {"type":"motion","entity":"PauseModalTitle","property":"opacity","end":1,"max_step":0.32}
                ]},
                {"click_ui":"ResumeButton","steps":[
                    {"mouse_down":["left"],"frames":1},{"mouse_up":["left"],"frames":fps/5}
                ],"assertions":[
                    {"type":"motion","entity":"PauseModalTitle","property":"opacity","end":0,"max_step":0.32},
                    {"type":"global_equals","key":"count","value":1},
                    {"type":"ui_visible","entity":"ResumeButton","expected":false}
                ]}
            ]}),
        );
        assert_eq!(result["passed"], true, "{}", result["failures"]);
    }
}

#[test]
fn detects_scene_fades_but_rejects_cuts() {
    let (_dir, mut rt) = project();
    for (source, expected) in [
        (
            r#"fn on_update(dt) { if !is_transitioning() { transition_to_scene("scenes/b.ron", 0.4); } }"#,
            true,
        ),
        (r#"fn on_update(dt) { load_scene("scenes/b.ron"); }"#, false),
    ] {
        call(
            &mut rt,
            "write_script",
            json!({"path":"scripts/go.rhai","source":source}),
        );
        if rt.world.find_id_by_name("Driver").is_none() {
            call(
                &mut rt,
                "spawn_entity",
                json!({"name":"Driver","script_path":"scripts/go.rhai"}),
            );
        }
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({"frames":40,"assertions":[
                {"type":"scene_is","path":"scenes/b.ron"},{"type":"motion","property":"scene_fade","end":0,"max_step":0.2}
            ]}),
        );
        assert_eq!(result["passed"], expected, "{result}");
    }
}

#[test]
fn failed_scene_load_restores_unsaved_work() {
    let (dir, mut rt) = project();
    call(&mut rt, "spawn_entity", json!({"name":"Unsaved"}));
    let res = rt.execute_tool(
        "simulate_pacing",
        &json!({
            "pacing_spec":{"target_playtime_minutes":2.0},
            "multi_scene_chain":[{"scene_path":"scenes/b.ron"},{"scene_path":"scenes/missing.ron"}]
        }),
        None,
    );
    assert!(!res.ok);
    assert!(!rt.world.playing);
    assert!(rt.world.find_id_by_name("Unsaved").is_some());
    assert_eq!(
        rt.world.active_scene_path,
        Some(dir.0.join("scenes/main.ron"))
    );
}

#[test]
fn playtest_cannot_claim_a_transition_by_waiting_in_an_empty_scene() {
    let (_dir, mut rt) = project();
    let result = call(
        &mut rt,
        "verify_playtest",
        json!({
            "frames":5, "assertions":[{"type":"scene_is","path":"scenes/b.ron"}]
        }),
    );
    assert_eq!(result["passed"], false);
    assert_eq!(result["failed_count"], 1);
}

#[test]
fn playtest_failed_click_fails_whole_run_once() {
    let mut rt = EngineRuntime::new_headless();
    let result = call(
        &mut rt,
        "verify_playtest",
        json!({
            "phases":[{"name":"menu","click_ui":"Missing","frames":2,
                       "assertions":[{"type":"no_error_logs"}]}]
        }),
    );
    assert_eq!(result["phase_results"][0]["passed"], false);
    assert_eq!(result["passed"], false, "{result}");
    assert_eq!(result["failed_count"], 1);
    assert_eq!(result["failures"][0]["phase"], "menu");
    assert_eq!(result["failures"][0]["target"], "Missing");
}

#[test]
fn playtest_sees_new_errors_when_log_buffer_is_full() {
    let (_dir, mut rt) = project();
    call(
        &mut rt,
        "write_script",
        json!({
            "path":"scripts/error.rhai", "source":"fn on_update(dt) { load_scene(\"scenes/missing.ron\"); }"
        }),
    );
    call(
        &mut rt,
        "spawn_entity",
        json!({"name":"Driver","script_path":"scripts/error.rhai"}),
    );
    for _ in 0..600 {
        rt.world.log(flopr_core::LogLevel::Error, "previous", "old");
    }
    let result = call(&mut rt, "verify_playtest", json!({"frames":1}));
    assert_eq!(result["passed"], false, "{result}");
    assert_eq!(result["new_errors"], 1);
    assert_eq!(result["error_logs"].as_array().unwrap().len(), 1);
    assert_ne!(result["error_logs"][0]["source"], "previous");
}

#[test]
fn playtest_empty_request_is_not_a_pass() {
    let mut rt = EngineRuntime::new_headless();
    for args in [json!({}), json!({"phases":[]}), json!({"frames":0})] {
        let result = call(&mut rt, "verify_playtest", args);
        assert_eq!(result["passed"], false);
        assert_eq!(result["status"], "not_run");
    }
}

#[test]
fn playtest_graph_cannot_combine_mutually_exclusive_branches() {
    let mut rt = EngineRuntime::new_headless();
    let mut args = json!({"pacing_spec":{
        "target_playtime_minutes":2.0,
        "progression_graph":{"start_scene":"start","victory_flags":["win"],"scenes":[
            {"path":"start","next_scenes":["left","right"]},
            {"path":"left","grants_flags":["L"],"next_scenes":["end"]},
            {"path":"right","grants_flags":["R"],"next_scenes":["end"]},
            {"path":"end","requires_flags":["L","R"],"grants_flags":["win"]}
        ]}
    }});
    let result = call(&mut rt, "simulate_pacing", args.clone());
    assert_eq!(result["passed"], false, "{result}");
    assert_eq!(result["analysis"]["unreachable_scenes"], json!(["end"]));
    let mut split = args.clone();
    split["pacing_spec"]["progression_graph"]["scenes"][3]["requires_flags"] = json!([]);
    split["pacing_spec"]["progression_graph"]["victory_flags"] = json!(["L", "R"]);
    assert_eq!(call(&mut rt, "simulate_pacing", split)["passed"], false);
    args["pacing_spec"]["progression_graph"]["scenes"][1]["next_scenes"] = json!(["start"]);
    let fixed = call(&mut rt, "simulate_pacing", args);
    assert_eq!(fixed["passed"], true, "{fixed}");
}

#[test]
fn camera_and_deployed_pose_are_sampled_at_both_frame_rates() {
    let (_dir, mut rt) = project();
    call(
        &mut rt,
        "set_art_direction",
        json!({"genre":"Exploration","visual_style":"Folded paper","ui_archetype":"minimal_edge_hud",
        "motion_budget":{"require_ui_transitions":false,"require_character_animations":true,"require_scene_transitions":false,"require_camera_motion":true}}),
    );
    let path = "assets/models/bird.glb";
    call(
        &mut rt,
        "generate_model3d",
        json!({"path":path,"anchor_to_ground":false,
            "parts":[{"name":"wing","geometry":{"SubdivBox":{"size":[1,1,1]}}}],
            "animations":{
                "rest":{"tracks":[{"part":"wing","path":"translation","keyframes":[[0,[0,0,0]],[1,[0,0,0]]]}]},
                "lift":{"tracks":[{"part":"wing","path":"translation","keyframes":[[0,[0,1,0]],[1,[0,1,0]]]}]}
            }
        }),
    );
    call(
        &mut rt,
        "write_script",
        json!({"path":"scripts/fly.rhai","source":r#"
        fn on_start() {
            cutscene_camera_3d(4.0,2.0,7.0,2.0,0.0,0.0,40.0,0.4);
            cutscene_play(true);
        }
        fn on_update(dt) { crossfade_anim_3d("lift",0.4); }
    "#}),
    );
    call(
        &mut rt,
        "build_scene_blueprint",
        json!({"clear_scene":true,"view_mode":"3d","entities":[
            {"name":"Lens","position":[0,2,7],"camera":{"mode":"perspective3d","active":true,"target":[0,0,0],"fov_deg":60}},
            {"name":"Bird","script_path":"scripts/fly.rhai","mesh":{"asset_path":path},"animator3d":{"current_clip":"rest"}}
        ]}),
    );
    for fps in [30, 60] {
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":1.0/fps as f64,"frames":fps*2/5,"enforce_motion_budget":true,
            "assertions":[
                {"type":"motion","property":"camera","start":0,"middle":2,"end":4,"max_step":0.51},
                {"type":"motion","property":"camera_target","middle":1,"end":2},
                {"type":"motion","property":"camera_lens","middle":50,"end":40},
                {"type":"motion","property":"pose","entity":"Bird","end_clip":"lift","middle":0.5,"end":1,"max_step":0.13}
            ]}),
        );
        assert_eq!(result["passed"], true, "{result}");
    }
}

#[test]
fn repeated_fade_skip_and_deliberate_cut_have_distinct_evidence() {
    let (_dir, mut rt) = project();
    call(
        &mut rt,
        "set_art_direction",
        json!({"genre":"Exploration","visual_style":"Folded paper","ui_archetype":"minimal_edge_hud",
        "motion_budget":{"require_ui_transitions":false,"require_character_animations":false,"require_scene_transitions":true}}),
    );
    call(
        &mut rt,
        "write_script",
        json!({"path":"scripts/gate.rhai","source":r#"
        fn on_update(dt) {
            if is_key_down("C") { load_scene("scenes/b.ron"); }
            else if is_key_down("S") { skip_scene_transition(); skip_scene_transition(); }
            else { transition_to_scene("scenes/b.ron"); }
        }
    "#}),
    );
    call(
        &mut rt,
        "spawn_entity",
        json!({"name":"Gate","script_path":"scripts/gate.rhai"}),
    );
    for fps in [30, 60] {
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":1.0/fps as f64,"frames":fps*2/5,"enforce_motion_budget":true,
            "assertions":[{"type":"scene_is","path":"scenes/b.ron"},{"type":"motion","property":"scene_fade","start":0,"middle":1,"end":0,"max_step":0.26}]}),
        );
        assert_eq!(result["passed"], true, "{result}");
        let skip = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":1.0/fps as f64,"steps":[{"frames":2},{"keys_down":["S"],"frames":fps}],
            "assertions":[{"type":"scene_is","path":"scenes/b.ron"}]}),
        );
        let events = &skip["phase_results"][0]["motion_events"];
        assert_eq!(events["player_skips"], 1, "{skip}");
        assert_eq!(events["scene_changes"], 1);
        assert_eq!(skip["motion_budget"]["status"], "unverified");
    }
    for (reason, status) in [("", "failed"), ("Match cut on door", "unverified")] {
        let cut = call(
            &mut rt,
            "verify_playtest",
            json!({"steps":[{"keys_down":["C"],"frames":5}],"intentional_cut":reason,"enforce_motion_budget":true}),
        );
        assert_eq!(cut["motion_budget"]["status"], status, "{cut}");
        assert_eq!(cut["passed"], false);
    }
}

#[test]
fn single_scene_restart_is_audited_even_with_scene_budget_off() {
    let (_dir, mut rt) = project();
    call(
        &mut rt,
        "set_art_direction",
        json!({
            "genre":"Arcade","visual_style":"Coloured chalk","ui_archetype":"minimal_edge_hud",
            "motion_budget":{"require_ui_transitions":false,"require_character_animations":false,"require_scene_transitions":false}
        }),
    );
    call(
        &mut rt,
        "write_script",
        json!({
            "path":"scripts/reset.rhai",
            "source":r#"fn on_update(dt) {
            if is_key_just_pressed("r") { transition_to_scene("scenes/main.ron"); }
            if is_key_just_pressed("c") { load_scene("scenes/main.ron"); }
            if is_key_just_pressed("s") { skip_scene_transition(); }
        }"#
        }),
    );
    call(
        &mut rt,
        "spawn_entity",
        json!({"name":"Gate","script_path":"scripts/reset.rhai"}),
    );
    call(&mut rt, "save_scene", json!({"path":"scenes/main.ron"}));
    let audit = call(&mut rt, "audit_slop", json!({}));
    assert!(
        audit["metrics"]["direct_scene_load_scripts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s.as_str().unwrap().contains("reset.rhai"))
    );
    for fps in [30, 60] {
        let dt = 1.0 / fps as f64;
        let result = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":dt,"phases":[
                {"steps":[{"keys_down":["r"],"frames":2},{"keys_up":["r"],"frames":fps/5}]},
                {"frames":fps/5}
            ]}),
        );
        assert_eq!(
            result["phase_results"][0]["motion_events"]["scene_changes"],
            1
        );
        assert_eq!(
            result["phase_results"][1]["motion_events"]["scene_changes"],
            0
        );
        assert_eq!(result["motion_budget"]["verified"], json!(["scene"]));
        let skip = call(
            &mut rt,
            "verify_playtest",
            json!({"dt":dt,"steps":[
                {"keys_down":["r"],"frames":2},{"keys_up":["r"],"frames":fps/5},
                {"keys_down":["s"],"frames":5}
            ]}),
        );
        let events = &skip["phase_results"][0]["motion_events"];
        assert_eq!(events["player_skips"], 1, "{skip}");
        assert_eq!(events["scene_changes"], 1);
    }
}
