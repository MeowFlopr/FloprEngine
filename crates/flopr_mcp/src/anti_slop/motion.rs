use std::collections::BTreeSet;

// Script calls are hints. Only verify_playtest can establish motion during a route.
#[derive(Default)]
pub(super) struct MotionHints {
    pub hits: usize,
    pub ui: bool,
    pub fade: bool,
    pub cut: bool,
    pub gameplay_feedback: bool,
    pub scene_loads_any: bool,
}

impl MotionHints {
    pub fn scan(&mut self, src: &str) {
        let code = code_only(src);
        let mut names = BTreeSet::new();
        for prefix in code.split('(').take(code.matches('(').count()) {
            let prefix = prefix.trim_end();
            let id = prefix
                .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("");
            if prefix
                .strip_suffix(id)
                .is_some_and(|p| p.split_whitespace().next_back() == Some("fn"))
            {
                continue;
            }
            match id {
                "load_scene" => {
                    self.cut = true;
                    self.scene_loads_any = true;
                    continue;
                }
                "transition_to_scene" => {
                    self.fade = true;
                    self.scene_loads_any = true;
                }
                "fade_in"
                | "fade_out"
                | "fade_screen"
                | "wipe_screen"
                | "cutscene_fade" => self.fade = true,
                "tween_ui" | "tween_ui_by_id" => self.ui = true,
                "tween"
                | "tween_entity"
                | "camera_shake"
                | "spawn_particle_burst"
                | "emit_particles"
                | "emit_particles_on"
                | "set_entity_scale"
                | "set_entity_rot_z"
                | "set_entity_rotation_3d" => self.gameplay_feedback = true,
                "set_letterbox" | "cutscene_play" => {}
                s if s.starts_with("play_anim")
                    || s.starts_with("crossfade_anim")
                    || s.starts_with("set_bone_rotation_3d")
                    || s.starts_with("set_node_rotation_3d") =>
                {
                    self.gameplay_feedback = true;
                }
                _ => continue,
            }
            names.insert(id);
        }
        self.hits += names.len();
    }
}

fn code_only(src: &str) -> String {
    let mut chars = src.chars().peekable();
    let mut code = String::new();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                chars.by_ref().take_while(|c| *c != '\n').for_each(drop);
                code.push(' ');
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut depth = 1;
                while let Some(ch) = chars.next() {
                    if ch == '/' && chars.peek() == Some(&'*') {
                        chars.next();
                        depth += 1;
                    } else if ch == '*' && chars.peek() == Some(&'/') {
                        chars.next();
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                code.push(' ');
            }
            '"' | '\'' | '`' => {
                while let Some(ch) = chars.next() {
                    if ch == '\\' {
                        chars.next();
                    } else if ch == c {
                        break;
                    }
                }
                code.push(' ');
            }
            _ => code.push(c),
        }
    }
    code
}

#[test]
fn ignores_comments_quoted_examples_and_declarations() {
    let mut hints = MotionHints::default();
    hints.scan(
        r#"// tween_ui("X")
       /* nested /* camera_shake() */ fade_in() */
       let a = "transition_to_scene(\"main\")"; fn tween_ui() {}"#,
    );
    assert_eq!(hints.hits, 0);
    hints.scan("tween_ui (42); transition_to_scene(); load_scene();");
    assert_eq!(hints.hits, 2);
    assert!(hints.ui && hints.fade && hints.cut);
}

#[test]
fn tracks_gameplay_feedback_and_scene_loads() {
    let mut ui_only = MotionHints::default();
    ui_only.scan(r#"tween_ui("Line", "alpha", 1.0, 0.25, "smooth_step");"#);
    assert!(ui_only.ui);
    assert!(!ui_only.gameplay_feedback);
    assert!(!ui_only.scene_loads_any);

    let mut gameplay = MotionHints::default();
    gameplay.scan(r#"spawn_particle_burst(0.0, 0.0, 12); tween_entity(id, "pos_x", 50.0, 0.5, "out_quad"); set_entity_scale(id, 1.1, 1.1);"#);
    assert!(gameplay.gameplay_feedback);

    let mut reload_cut = MotionHints::default();
    reload_cut.scan(r#"load_scene("scenes/main.ron");"#);
    assert!(reload_cut.cut && reload_cut.scene_loads_any);

    let mut reload_fade = MotionHints::default();
    reload_fade.scan(r#"transition_to_scene("scenes/main.ron", 0.4);"#);
    assert!(reload_fade.fade && reload_fade.scene_loads_any);
}
