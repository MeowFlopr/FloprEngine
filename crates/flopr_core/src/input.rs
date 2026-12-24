use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TouchPoint {
    pub id: u64,
    pub pos: [f32; 2],
    pub world: [f32; 2],
    pub start_pos: [f32; 2],
    pub delta: [f32; 2],
}

#[derive(Debug, Clone)]
pub struct InputState {
    pub pressed_keys: BTreeSet<String>,
    pub just_pressed_keys: BTreeSet<String>,
    pub just_released_keys: BTreeSet<String>,
    pub injected_keys: BTreeSet<String>,
    pub mouse_pos: [f32; 2],
    pub mouse_delta: [f32; 2],
    pub mouse_world: [f32; 2],
    pub mouse_wheel: f32,
    pub window_focused: bool,
    pub focus_just_lost: bool,
    pub focus_just_gained: bool,
    pub mouse_buttons: BTreeSet<String>,
    pub just_pressed_mouse: BTreeSet<String>,
    pub just_released_mouse: BTreeSet<String>,
    pub injected_mouse: BTreeSet<String>,
    pub typed_chars: Vec<char>,
    pub gamepad_axes: BTreeMap<String, f32>,
    pub gamepad_buttons: BTreeMap<usize, BTreeSet<String>>,
    pub gamepad_just_pressed: BTreeMap<usize, BTreeSet<String>>,
    pub gamepad_just_released: BTreeMap<usize, BTreeSet<String>>,
    pub gamepad_axes_by_id: BTreeMap<usize, BTreeMap<String, f32>>,
    pub touches: BTreeMap<u64, TouchPoint>,
    pub just_started_touches: Vec<TouchPoint>,
    pub just_ended_touches: Vec<TouchPoint>,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            pressed_keys: BTreeSet::new(),
            just_pressed_keys: BTreeSet::new(),
            just_released_keys: BTreeSet::new(),
            injected_keys: BTreeSet::new(),
            mouse_pos: [0.0, 0.0],
            mouse_delta: [0.0, 0.0],
            mouse_world: [0.0, 0.0],
            mouse_wheel: 0.0,
            window_focused: true,
            focus_just_lost: false,
            focus_just_gained: false,
            mouse_buttons: BTreeSet::new(),
            just_pressed_mouse: BTreeSet::new(),
            just_released_mouse: BTreeSet::new(),
            injected_mouse: BTreeSet::new(),
            typed_chars: Vec::new(),
            gamepad_axes: BTreeMap::new(),
            gamepad_buttons: BTreeMap::new(),
            gamepad_just_pressed: BTreeMap::new(),
            gamepad_just_released: BTreeMap::new(),
            gamepad_axes_by_id: BTreeMap::new(),
            touches: BTreeMap::new(),
            just_started_touches: Vec::new(),
            just_ended_touches: Vec::new(),
        }
    }
}

impl InputState {
    pub fn add_mouse_delta(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() {
            self.mouse_delta[0] += dx;
        }
        if dy.is_finite() {
            self.mouse_delta[1] += dy;
        }
    }

    pub fn set_window_focused(&mut self, focused: bool) {
        if focused == self.window_focused {
            return;
        }
        self.window_focused = focused;
        if focused {
            self.focus_just_gained = true;
        } else {
            self.focus_just_lost = true;
        }
    }

    pub fn push_typed_char(&mut self, ch: char) {
        if !ch.is_control() {
            self.typed_chars.push(ch);
        }
    }

    pub fn set_gamepad_axis(&mut self, axis: &str, value: f32) {
        let key = axis.trim().to_ascii_lowercase();
        let filtered = if value.abs() < 0.15 {
            0.0
        } else {
            value.clamp(-1.0, 1.0)
        };
        self.gamepad_axes.insert(key, filtered);
    }

    pub fn gamepad_axis(&self, axis: &str) -> f32 {
        let key = axis.trim().to_ascii_lowercase();
        self.gamepad_axes.get(&key).copied().unwrap_or(0.0)
    }

    pub fn set_gamepad_button_for(&mut self, pad_id: usize, button: &str, down: bool) {
        let key = button.trim().to_ascii_lowercase();
        if down {
            let entry = self.gamepad_buttons.entry(pad_id).or_default();
            if entry.insert(key.clone()) {
                self.gamepad_just_pressed
                    .entry(pad_id)
                    .or_default()
                    .insert(key.clone());
            }
            self.set_key_down(&key, true);
        } else {
            if let Some(entry) = self.gamepad_buttons.get_mut(&pad_id)
                && entry.remove(&key)
            {
                self.gamepad_just_released
                    .entry(pad_id)
                    .or_default()
                    .insert(key.clone());
            }
            let any_other_down = self.gamepad_buttons.values().any(|s| s.contains(&key));
            if !any_other_down {
                self.set_key_down(&key, false);
            }
        }
    }

    pub fn is_gamepad_button_down(&self, pad_id: usize, button: &str) -> bool {
        let key = button.trim().to_ascii_lowercase();
        self.gamepad_buttons
            .get(&pad_id)
            .is_some_and(|s| s.contains(&key))
    }

    pub fn is_gamepad_button_just_pressed(&self, pad_id: usize, button: &str) -> bool {
        let key = button.trim().to_ascii_lowercase();
        self.gamepad_just_pressed
            .get(&pad_id)
            .is_some_and(|s| s.contains(&key))
    }

    pub fn is_gamepad_button_just_released(&self, pad_id: usize, button: &str) -> bool {
        let key = button.trim().to_ascii_lowercase();
        self.gamepad_just_released
            .get(&pad_id)
            .is_some_and(|s| s.contains(&key))
    }

    pub fn set_gamepad_axis_for(&mut self, pad_id: usize, axis: &str, value: f32) {
        let key = axis.trim().to_ascii_lowercase();
        let filtered = if value.abs() < 0.15 {
            0.0
        } else {
            value.clamp(-1.0, 1.0)
        };
        self.gamepad_axes_by_id
            .entry(pad_id)
            .or_default()
            .insert(key.clone(), filtered);
        self.gamepad_axes.insert(key, filtered);
    }

    pub fn gamepad_axis_for(&self, pad_id: usize, axis: &str) -> f32 {
        let key = axis.trim().to_ascii_lowercase();
        self.gamepad_axes_by_id
            .get(&pad_id)
            .and_then(|m| m.get(&key).copied())
            .unwrap_or(0.0)
    }

    pub fn connected_gamepads(&self) -> Vec<usize> {
        let mut ids: BTreeSet<usize> = self.gamepad_buttons.keys().copied().collect();
        ids.extend(self.gamepad_axes_by_id.keys().copied());
        ids.into_iter().collect()
    }

    pub fn set_key_down(&mut self, key: &str, down: bool) {
        let normalized = normalize_key_name(key);
        if down {
            if !self.pressed_keys.contains(&normalized) {
                self.just_pressed_keys.insert(normalized.clone());
            }
            self.pressed_keys.insert(normalized);
        } else if self.pressed_keys.remove(&normalized) && !self.injected_keys.contains(&normalized)
        {
            self.just_released_keys.insert(normalized);
        }
    }

    pub fn inject_key(&mut self, key: &str, down: bool) {
        let normalized = normalize_key_name(key);
        if down {
            if !self.is_key_down(&normalized) {
                self.just_pressed_keys.insert(normalized.clone());
            }
            self.injected_keys.insert(normalized);
        } else if self.injected_keys.remove(&normalized) && !self.pressed_keys.contains(&normalized)
        {
            self.just_released_keys.insert(normalized);
        }
    }

    pub fn is_key_down(&self, key: &str) -> bool {
        let normalized = normalize_key_name(key);
        matches_key_set(&self.pressed_keys, &normalized)
            || matches_key_set(&self.injected_keys, &normalized)
    }

    pub fn is_key_just_pressed(&self, key: &str) -> bool {
        let normalized = normalize_key_name(key);
        matches_key_set(&self.just_pressed_keys, &normalized)
    }

    pub fn is_key_just_released(&self, key: &str) -> bool {
        let normalized = normalize_key_name(key);
        if matches!(normalized.as_str(), "shift" | "ctrl" | "alt")
            && self.is_key_down(&normalized)
        {
            return false;
        }
        matches_key_set(&self.just_released_keys, &normalized)
    }

    pub fn set_mouse_button(&mut self, button: &str, down: bool) {
        let normalized = normalize_mouse_button(button);
        if down {
            if !self.mouse_buttons.contains(&normalized) {
                self.just_pressed_mouse.insert(normalized.clone());
            }
            self.mouse_buttons.insert(normalized);
        } else if self.mouse_buttons.remove(&normalized)
            && !self.injected_mouse.contains(&normalized)
        {
            self.just_released_mouse.insert(normalized);
        }
    }

    pub fn inject_mouse_button(&mut self, button: &str, down: bool) {
        let normalized = normalize_mouse_button(button);
        if down {
            if !self.is_mouse_down(&normalized) {
                self.just_pressed_mouse.insert(normalized.clone());
            }
            self.injected_mouse.insert(normalized);
        } else if self.injected_mouse.remove(&normalized)
            && !self.mouse_buttons.contains(&normalized)
        {
            self.just_released_mouse.insert(normalized);
        }
    }

    pub fn is_mouse_down(&self, button: &str) -> bool {
        let normalized = normalize_mouse_button(button);
        self.mouse_buttons.contains(&normalized) || self.injected_mouse.contains(&normalized)
    }

    pub fn is_mouse_just_pressed(&self, button: &str) -> bool {
        let normalized = normalize_mouse_button(button);
        self.just_pressed_mouse.contains(&normalized)
    }

    pub fn is_mouse_just_released(&self, button: &str) -> bool {
        let normalized = normalize_mouse_button(button);
        self.just_released_mouse.contains(&normalized)
    }

    pub fn is_action_down(&self, action: &str, input_map: &BTreeMap<String, Vec<String>>) -> bool {
        let Some(bindings) = input_map.get(action) else {
            return false;
        };
        bindings.iter().any(|b| {
            if let Some(btn) = b.strip_prefix("mouse_") {
                self.is_mouse_down(btn)
            } else {
                self.is_key_down(b)
            }
        })
    }

    pub fn is_action_just_pressed(
        &self,
        action: &str,
        input_map: &BTreeMap<String, Vec<String>>,
    ) -> bool {
        let Some(bindings) = input_map.get(action) else {
            return false;
        };
        bindings.iter().any(|b| {
            if let Some(btn) = b.strip_prefix("mouse_") {
                self.is_mouse_just_pressed(btn)
            } else {
                self.is_key_just_pressed(b)
            }
        })
    }

    pub fn is_action_just_released(
        &self,
        action: &str,
        input_map: &BTreeMap<String, Vec<String>>,
    ) -> bool {
        let Some(bindings) = input_map.get(action) else {
            return false;
        };
        bindings.iter().any(|b| {
            if let Some(btn) = b.strip_prefix("mouse_") {
                self.is_mouse_just_released(btn)
            } else {
                self.is_key_just_released(b)
            }
        })
    }

    pub fn begin_frame(&mut self) {
        self.just_pressed_keys.clear();
        self.just_pressed_mouse.clear();
        self.just_released_keys.clear();
        self.just_released_mouse.clear();
        self.gamepad_just_pressed.clear();
        self.gamepad_just_released.clear();
        self.just_started_touches.clear();
        self.just_ended_touches.clear();
        for touch in self.touches.values_mut() {
            touch.delta = [0.0, 0.0];
        }
        self.mouse_delta = [0.0, 0.0];
        self.mouse_wheel = 0.0;
        self.focus_just_lost = false;
        self.focus_just_gained = false;
        self.typed_chars.clear();
    }

    pub fn on_touch_start(&mut self, id: u64, pos: [f32; 2], world: [f32; 2]) {
        let tp = TouchPoint {
            id,
            pos,
            world,
            start_pos: pos,
            delta: [0.0, 0.0],
        };
        self.touches.insert(id, tp);
        self.just_started_touches.push(tp);
    }

    pub fn on_touch_move(&mut self, id: u64, pos: [f32; 2], world: [f32; 2]) {
        if let Some(tp) = self.touches.get_mut(&id) {
            tp.delta[0] += pos[0] - tp.pos[0];
            tp.delta[1] += pos[1] - tp.pos[1];
            tp.pos = pos;
            tp.world = world;
        } else {
            let tp = TouchPoint {
                id,
                pos,
                world,
                start_pos: pos,
                delta: [0.0, 0.0],
            };
            self.touches.insert(id, tp);
        }
    }

    pub fn on_touch_end(&mut self, id: u64, pos: [f32; 2], world: [f32; 2]) {
        let tp = if let Some(mut existing) = self.touches.remove(&id) {
            existing.delta[0] += pos[0] - existing.pos[0];
            existing.delta[1] += pos[1] - existing.pos[1];
            existing.pos = pos;
            existing.world = world;
            existing
        } else {
            TouchPoint {
                id,
                pos,
                world,
                start_pos: pos,
                delta: [0.0, 0.0],
            }
        };
        self.just_ended_touches.push(tp);
    }

    pub fn clear_touches(&mut self) {
        self.touches.clear();
        self.just_started_touches.clear();
        self.just_ended_touches.clear();
    }

    pub fn touch_count(&self) -> usize {
        self.touches.len()
    }

    pub fn active_touches(&self) -> Vec<TouchPoint> {
        self.touches.values().copied().collect()
    }

    pub fn touch_by_id(&self, id: u64) -> Option<&TouchPoint> {
        self.touches.get(&id)
    }
}

fn matches_key_set(set: &BTreeSet<String>, normalized: &str) -> bool {
    match normalized {
        "shift" => set.contains("shift") || set.contains("lshift") || set.contains("rshift"),
        "ctrl" => set.contains("ctrl") || set.contains("lctrl") || set.contains("rctrl"),
        "alt" => set.contains("alt") || set.contains("lalt") || set.contains("ralt"),
        _ => set.contains(normalized),
    }
}

pub fn normalize_key_name(key: &str) -> String {
    let lower = key.trim().to_ascii_lowercase();
    match lower.as_str() {
        "left_shift" | "leftshift" | "shiftleft" => String::from("lshift"),
        "right_shift" | "rightshift" | "shiftright" => String::from("rshift"),
        "left_ctrl" | "leftctrl" | "lcontrol" | "left_control" | "controlleft" => {
            String::from("lctrl")
        }
        "right_ctrl" | "rightctrl" | "rcontrol" | "right_control" | "controlright" => {
            String::from("rctrl")
        }
        "left_alt" | "leftalt" | "altleft" => String::from("lalt"),
        "right_alt" | "rightalt" | "altright" => String::from("ralt"),
        _ => lower,
    }
}

pub fn normalize_mouse_button(button: &str) -> String {
    let lower = button.trim().to_ascii_lowercase();
    match lower.as_str() {
        "mouse_left" | "primary" | "lmb" | "0" => String::from("left"),
        "mouse_right" | "secondary" | "rmb" | "1" => String::from("right"),
        "mouse_middle" | "middle" | "mmb" | "2" => String::from("middle"),
        _ => lower,
    }
}
