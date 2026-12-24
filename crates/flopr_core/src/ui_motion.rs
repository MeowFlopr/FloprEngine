use crate::{EngineWorld, EntityMeta, ScriptValue, UiElement};

#[derive(Clone, Copy, Default)]
pub struct UiMotion {
    progress: f32,
    highlight: f32,
    press: f32,
    pressing: bool,
    punch_boost: f32,
    punch_timer: f32,
    punch_duration: f32,
    shake_amp: f32,
    shake_timer: f32,
    shake_duration: f32,
    flash_color: Option<[f32; 4]>,
    flash_timer: f32,
    flash_duration: f32,
    clock: f32,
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
    pub fn scale_multiplier(&self) -> f32 {
        if self.punch_timer > 0.0 && self.punch_duration > 1e-5 {
            let ratio = (self.punch_timer / self.punch_duration).clamp(0.0, 1.0);
            (1.0 + self.punch_boost * ease(ratio)).max(0.1)
        } else {
            1.0
        }
    }
    pub fn shake_offset(&self) -> [f32; 2] {
        if self.shake_timer > 0.0 && self.shake_duration > 1e-5 {
            let ratio = (self.shake_timer / self.shake_duration).clamp(0.0, 1.0);
            let mag = self.shake_amp * ratio;
            [
                (self.clock * 67.0).sin() * mag,
                (self.clock * 83.0).cos() * mag,
            ]
        } else {
            [0.0, 0.0]
        }
    }
    pub fn flash_tint(&self) -> Option<([f32; 4], f32)> {
        if self.flash_timer > 0.0 && self.flash_duration > 1e-5 {
            let ratio = (self.flash_timer / self.flash_duration).clamp(0.0, 1.0);
            self.flash_color.map(|c| (c, ratio))
        } else {
            None
        }
    }
    pub fn has_fx(&self) -> bool {
        self.punch_timer > 0.0 || self.shake_timer > 0.0 || self.flash_timer > 0.0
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

    fn entry_for_fx(&mut self, id: u64) -> Option<&mut UiMotion> {
        let &ent = self.id_to_entity.get(&id)?;
        let transition_ms = self.ecs.get::<&UiElement>(ent).ok()?.transition_ms;
        let state = self.ui_motion.entry(id).or_insert_with(|| UiMotion {
            progress: if transition_ms == 0 { 1.0 } else { 0.0 },
            ..Default::default()
        });
        if transition_ms == 0 {
            state.progress = 1.0;
        }
        Some(state)
    }

    /// Peak scale multiplier (e.g. `1.25` for +25%, `0.9` for squash), decaying smoothly back to `1.0`.
    pub fn ui_punch_scale_by_id(&mut self, id: u64, scale: f32, duration: f32) -> bool {
        if self.ui_motion_reduced() || !duration.is_finite() || duration <= 0.0 {
            return false;
        }
        let Some(state) = self.entry_for_fx(id) else {
            return false;
        };
        let dur = duration.clamp(0.01, 10.0);
        state.punch_boost = scale.clamp(0.2, 4.0) - 1.0;
        state.punch_duration = dur;
        state.punch_timer = dur;
        true
    }

    pub fn ui_punch_scale_by_name(&mut self, name: &str, scale: f32, duration: f32) -> bool {
        let Some(id) = self.find_id_by_name(name) else {
            return false;
        };
        self.ui_punch_scale_by_id(id, scale, duration)
    }

    pub fn ui_shake_by_id(&mut self, id: u64, amp_px: f32, duration: f32) -> bool {
        if self.ui_motion_reduced() || !duration.is_finite() || duration <= 0.0 {
            return false;
        }
        let Some(state) = self.entry_for_fx(id) else {
            return false;
        };
        let dur = duration.clamp(0.01, 10.0);
        state.shake_amp = amp_px.clamp(0.0, 200.0);
        state.shake_duration = dur;
        state.shake_timer = dur;
        true
    }

    pub fn ui_shake_by_name(&mut self, name: &str, amp_px: f32, duration: f32) -> bool {
        let Some(id) = self.find_id_by_name(name) else {
            return false;
        };
        self.ui_shake_by_id(id, amp_px, duration)
    }

    pub fn ui_flash_by_id(&mut self, id: u64, color: [f32; 4], duration: f32) -> bool {
        if self.ui_motion_reduced() || !duration.is_finite() || duration <= 0.0 {
            return false;
        }
        let Some(state) = self.entry_for_fx(id) else {
            return false;
        };
        let dur = duration.clamp(0.01, 10.0);
        state.flash_color = Some([
            color[0].clamp(0.0, 1.0),
            color[1].clamp(0.0, 1.0),
            color[2].clamp(0.0, 1.0),
            color[3].clamp(0.0, 1.0),
        ]);
        state.flash_duration = dur;
        state.flash_timer = dur;
        true
    }

    pub fn ui_flash_by_name(&mut self, name: &str, color: [f32; 4], duration: f32) -> bool {
        let Some(id) = self.find_id_by_name(name) else {
            return false;
        };
        self.ui_flash_by_id(id, color, duration)
    }

    pub(crate) fn step_ui_motion(&mut self, dt: f32) {
        if !self.playing || self.ui_motion_reduced() {
            self.ui_motion.clear();
            return;
        }
        let dt = dt.max(0.0);
        self.ui_motion.retain(|id, state| {
            self.id_to_entity.get(id).is_some_and(|&e| {
                self.ecs
                    .get::<&UiElement>(e)
                    .is_ok_and(|u| u.transition_ms > 0 || state.has_fx())
            })
        });
        for state in self.ui_motion.values_mut() {
            state.clock += dt;
            if state.punch_timer > 0.0 {
                state.punch_timer = (state.punch_timer - dt).max(0.0);
                if state.punch_timer <= 0.0 {
                    state.punch_boost = 0.0;
                }
            }
            if state.shake_timer > 0.0 {
                state.shake_timer = (state.shake_timer - dt).max(0.0);
                if state.shake_timer <= 0.0 {
                    state.shake_amp = 0.0;
                }
            }
            if state.flash_timer > 0.0 {
                state.flash_timer = (state.flash_timer - dt).max(0.0);
                if state.flash_timer <= 0.0 {
                    state.flash_color = None;
                }
            }
        }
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
            if !visible && state.progress == 0.0 && !state.has_fx() {
                self.ui_motion.remove(&id);
            }
        }
        self.ui_motion.retain(|id, state| {
            let has_transition = self.id_to_entity.get(id).is_some_and(|&e| {
                self.ecs
                    .get::<&UiElement>(e)
                    .is_ok_and(|u| u.transition_ms > 0)
            });
            has_transition || state.has_fx()
        });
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

    #[test]
    fn legacy_ui_element_and_progress_bar_ron_deserialize_with_defaults() {
        let legacy_label = r#"(
            anchor: TopLeft,
            offset: (10.0, 12.0),
            size: (200.0, 32.0),
            kind: Label(text: "HP", font_size: 16.0, color: (1.0, 1.0, 1.0, 1.0)),
        )"#;
        let lbl: UiElement = ron::from_str(legacy_label).unwrap();
        assert_eq!(lbl.letter_spacing, 0.0);
        assert!(lbl.text_shadow.is_none());
        assert!(lbl.text_outline.is_none());
        assert!(!lbl.tabular_nums);
        assert!(lbl.world_anchor_3d.is_none());
        assert!(lbl.world_anchor_entity.is_none());
        assert_eq!(lbl.world_anchor_offset, [0.0, 0.0, 0.0]);

        let legacy_bar = r#"(
            kind: ProgressBar(
                value: 60.0,
                max: 100.0,
                fill_color: (0.2, 0.8, 0.3, 1.0),
                bg_color: (0.1, 0.1, 0.1, 0.9),
            ),
        )"#;
        let bar: UiElement = ron::from_str(legacy_bar).unwrap();
        match bar.kind {
            UiKind::ProgressBar {
                value,
                max,
                trail_value,
                trail_color,
                segments,
                slant_deg,
                ..
            } => {
                assert_eq!(value, 60.0);
                assert_eq!(max, 100.0);
                assert!(trail_value.is_none());
                assert!(trail_color[3] > 0.5);
                assert_eq!(segments, 0);
                assert_eq!(slant_deg, 0.0);
            }
            _ => panic!("expected ProgressBar"),
        }
    }

    #[test]
    fn micro_interaction_punch_shake_flash_decay_and_cleanup() {
        let mut w = EngineWorld::new();
        w.playing = true;
        let mut e = EntityData::new_empty(0, "Badge");
        e.ui = Some(UiElement::default());
        let id = w.spawn_from_data(e);

        assert!(w.ui_punch_scale_by_name("Badge", 1.3, 0.2));
        assert!(w.ui_shake_by_name("Badge", 6.0, 0.2));
        assert!(w.ui_flash_by_name("Badge", [1.0, 0.2, 0.2, 0.9], 0.2));

        let start = w.ui_motion(id).unwrap();
        assert_eq!(start.opacity(), 1.0);
        assert!((start.scale_multiplier() - 1.3).abs() < 1e-4);
        assert!(start.flash_tint().is_some());

        w.step_physics(0.1);
        let mid = w.ui_motion(id).unwrap();
        assert!(mid.scale_multiplier() > 1.0 && mid.scale_multiplier() < 1.3);
        let off = mid.shake_offset();
        assert!(off[0].abs() > 0.0 || off[1].abs() > 0.0);
        let (_, strength) = mid.flash_tint().unwrap();
        assert!(strength > 0.0 && strength < 1.0);

        w.step_physics(0.15);
        assert!(w.ui_motion(id).is_none());
    }
}
