use crate::{EngineWorld, EntityMeta, ScriptValue, UiElement};

#[derive(Clone, Copy, Default)]
pub struct UiMotion {
    progress: f32,
    highlight: f32,
    press: f32,
    pressing: bool,
    pub last_rect: Option<([f32; 4], f32)>,
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn advance(t: &mut f32, active: bool, delta: f32) {
    *t = (*t + if active { delta } else { -delta }).clamp(0.0, 1.0);
    if *t < 0.00001 {
        *t = 0.0
    }
    if *t > 0.99999 {
        *t = 1.0
    }
}

impl UiMotion {
    pub fn opacity(&self) -> f32 {
        ease(self.progress)
    }
    pub fn highlight(&self) -> f32 {
        ease(self.highlight)
    }
    pub fn press(&self) -> f32 {
        ease(self.press)
    }
}

impl EngineWorld {
    /// Hidden UI ancestors suppress layout and input immediately, even during exit animation.
    pub fn ui_is_visible(&self, id: u64) -> bool {
        let mut cursor = Some(id);
        for _ in 0..=self.id_to_entity.len() {
            let Some(current) = cursor else { return true };
            let Some(&ent) = self.id_to_entity.get(&current) else {
                return false;
            };
            let Ok(meta) = self.ecs.get::<&EntityMeta>(ent) else {
                return false;
            };
            if !meta.active || self.ecs.get::<&UiElement>(ent).is_ok_and(|ui| !ui.visible) {
                return false;
            }
            cursor = meta.parent;
        }
        false
    }

    pub fn ui_motion(&self, id: u64) -> Option<UiMotion> {
        if !self.playing || self.ui_motion_reduced() {
            return None;
        }
        if let Some(state) = self.ui_motion.get(&id) {
            return Some(*state);
        }
        let ent = *self.id_to_entity.get(&id)?;
        let ui = self.ecs.get::<&UiElement>(ent).ok()?;
        (ui.transition_ms > 0 && self.ui_is_visible(id)).then(UiMotion::default)
    }

    fn ui_motion_reduced(&self) -> bool {
        matches!(
            self.globals.get("ui_reduced_motion"),
            Some(ScriptValue::Bool(true))
        )
    }

    pub(crate) fn step_ui_motion(&mut self, dt: f32) {
        if !self.playing || self.ui_motion_reduced() {
            self.ui_motion.clear();
            return;
        }
        let dt = dt.max(0.0);
        self.ui_motion.retain(|id, _| {
            self.id_to_entity.get(id).is_some_and(|&e| {
                self.ecs
                    .get::<&UiElement>(e)
                    .is_ok_and(|u| u.transition_ms > 0)
            })
        });
        for (meta, ui) in self.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
            if ui.transition_ms == 0 {
                continue;
            }
            let id = meta.id;
            let visible = self.ui_is_visible(id);
            if !visible && !self.ui_motion.contains_key(&id) {
                continue;
            }
            let hovered = self.hovered_ui_ids.contains(&id);
            let focus = visible && (hovered || self.focused_ui_id == Some(id));
            let pressed = visible
                && (self.clicked_ui_buttons.contains(&meta.name)
                    || (hovered && self.input.is_mouse_down("left")));
            let seconds = f32::from(ui.transition_ms) * 0.001;
            let state = self.ui_motion.entry(id).or_default();
            advance(&mut state.progress, visible, dt / seconds);
            advance(&mut state.highlight, focus, dt / seconds.min(0.1));
            state.pressing = pressed || (visible && state.pressing && state.press < 1.0);
            advance(
                &mut state.press,
                state.pressing,
                dt / seconds.min(if state.pressing { 0.07 } else { 0.09 }),
            );
            if !visible && state.progress == 0.0 {
                self.ui_motion.remove(&id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityData, UiKind};

    fn panel() -> (EngineWorld, u64) {
        let mut w = EngineWorld::new();
        w.playing = true;
        let mut e = EntityData::new_empty(0, "Menu");
        e.ui = Some(UiElement {
            transition_ms: 200,
            ..Default::default()
        });
        let id = w.spawn_from_data(e);
        (w, id)
    }

    #[test]
    fn old_ui_has_no_implicit_motion() {
        let legacy: crate::SceneData = ron::from_str(
            r#"(name:"Old",view_mode:Mode2D,ambient_color:(0.0,0.0,0.0),light_dir:(0.0,1.0,0.0),entities:[])"#,
        )
        .unwrap();
        assert!(legacy.dialogue_ui.is_none() && legacy.interact_prompt_ui.is_none());
        let ui: UiElement =
            ron::from_str("(kind:Label(text:\"Hi\",font_size:18.0,color:(1.0,1.0,1.0,1.0)))")
                .unwrap();
        assert_eq!(ui.transition_ms, 0);
        assert!(!ron::to_string(&ui).unwrap().contains("transition_ms"));
    }

    #[test]
    fn fades_use_real_time_reverse_and_respect_reduced_motion() {
        for fps in [30, 60] {
            let (mut w, id) = panel();
            w.time_scale = 0.0;
            let dt = 1.0 / fps as f32;
            let frames = fps / 10;
            w.step_physics(0.0);
            assert_eq!(w.ui_motion(id).unwrap().opacity(), 0.0);
            for _ in 0..frames {
                w.step_physics(dt);
            }
            assert!((w.ui_motion(id).unwrap().opacity() - 0.5).abs() < 0.0001);
            for _ in 0..frames {
                w.step_physics(dt);
            }
            assert_eq!(w.ui_motion(id).unwrap().opacity(), 1.0);
            w.set_ui_visible_by_id(id, false);
            w.step_physics(dt);
            let partial = w.ui_motion(id).unwrap();
            assert!(partial.opacity() > 0.5 && partial.opacity() < 1.0);
            assert!(partial.last_rect.is_some());
            w.set_ui_visible_by_id(id, true);
            w.step_physics(dt);
            assert_eq!(w.ui_motion(id).unwrap().opacity(), 1.0);
            w.set_ui_visible_by_id(id, false);
            for _ in 0..2 * frames {
                w.step_physics(dt);
            }
            assert!(w.ui_motion(id).is_none());
            w.globals
                .insert("ui_reduced_motion".into(), ScriptValue::Bool(true));
            w.set_ui_visible_by_id(id, true);
            w.step_physics(dt);
            assert!(w.ui_motion(id).is_none());
            assert!(w.ui_is_visible(id));
        }
    }

    #[test]
    fn hidden_parent_blocks_child_focus_and_clicks() {
        let (mut w, id) = panel();
        let mut child = EntityData::new_empty(0, "Go");
        child.parent = Some(id);
        let mut ui = UiElement::default();
        ui.kind = UiKind::Button {
            text: "Go".into(),
            font_size: 16.0,
            color: [1.0; 4],
            hover_color: [1.0; 4],
            text_color: [1.0; 4],
            event: "go".into(),
            font: None,
            texture: None,
            pixel_art: true,
            nine_slice: None,
            corner_radius: 0.0,
            border_color: [0.0; 4],
            border_width: 0.0,
            pressed_color: None,
        };
        child.ui = Some(ui);
        let button = w.spawn_from_data(child);
        w.focused_ui_id = Some(button);
        w.set_ui_visible_by_id(id, false);
        w.input.inject_key("enter", true);
        w.step_physics(0.016);
        assert_eq!(w.focused_ui_id, None);
        assert!(!w.ui_is_visible(button));
        assert!(w.clicked_ui_buttons.is_empty());
    }
}
