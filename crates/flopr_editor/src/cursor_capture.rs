//! Editor play-mode cursor grab, visibility, raw mouse motion, and focus handling.

use flopr_core::{InputState, WindowCommand};
use winit::window::{CursorGrabMode, Window};

#[derive(Debug, Clone)]
pub(crate) struct EditorCursorCapture {
    pub desired_locked: bool,
    pub desired_visible: bool,
    pub active_grab: bool,
    pub active_visible: bool,
    pub user_released: bool,
    pub window_focused: bool,
    pub device_motion: bool,
    pub absolute_raw: Option<(f64, f64)>,
    pub saved_viewport_pos: [f32; 2],
    pub has_viewport_pos: bool,
}

impl Default for EditorCursorCapture {
    fn default() -> Self {
        Self {
            desired_locked: false,
            desired_visible: true,
            active_grab: false,
            active_visible: true,
            user_released: false,
            window_focused: true,
            device_motion: false,
            absolute_raw: None,
            saved_viewport_pos: [0.0, 0.0],
            has_viewport_pos: false,
        }
    }
}

impl EditorCursorCapture {
    pub fn apply_window_commands(&mut self, cmds: Vec<WindowCommand>) {
        for cmd in cmds {
            match cmd {
                WindowCommand::SetCursorLocked(locked) => {
                    if locked && !self.desired_locked {
                        self.user_released = false;
                    } else if !locked {
                        self.user_released = false;
                    }
                    self.desired_locked = locked;
                }
                WindowCommand::SetCursorVisible(vis) => {
                    self.desired_visible = vis;
                }
                WindowCommand::SetFullscreen(_)
                | WindowCommand::SetWindowSize(_, _)
                | WindowCommand::SetVsync(_) => {}
            }
        }
    }

    pub fn can_engage(&self, can_capture_context: bool) -> bool {
        can_capture_context && self.window_focused && !self.user_released
    }

    pub fn is_locked_active(&self) -> bool {
        self.active_grab
    }

    pub fn is_cursor_hidden(&self) -> bool {
        !self.active_visible
    }

    fn set_grab_state(&mut self, input: &mut InputState, grab: bool) -> bool {
        if grab == self.active_grab {
            return false;
        }
        self.active_grab = grab;
        self.device_motion = false;
        self.absolute_raw = None;
        if grab {
            self.saved_viewport_pos = input.mouse_pos;
        } else {
            input.mouse_pos = self.saved_viewport_pos;
        }
        true
    }

    pub fn sync_window(
        &mut self,
        window: &Window,
        input: &mut InputState,
        can_capture_context: bool,
    ) {
        let engage = self.can_engage(can_capture_context);
        let should_grab = self.desired_locked && engage;
        let should_hide = !self.desired_visible && engage;

        if self.set_grab_state(input, should_grab) {
            apply_os_grab(window, should_grab);
        }

        let target_visible = !should_hide;
        if target_visible != self.active_visible || should_hide {
            window.set_cursor_visible(target_visible);
            self.active_visible = target_visible;
        }
    }

    pub fn on_device_motion(&mut self, input: &mut InputState, (dx, dy): (f64, f64)) {
        if !self.window_focused {
            return;
        }
        let (x, y) = if dx >= 0.0 && dy >= 0.0 && dx.max(dy) >= 4096.0 {
            let Some((px, py)) = self.absolute_raw.replace((dx, dy)) else {
                return;
            };
            ((dx - px) / 32.0, (dy - py) / 32.0)
        } else {
            self.absolute_raw = None;
            (dx, dy)
        };
        if self.active_grab && (x != 0.0 || y != 0.0) {
            self.device_motion = true;
            input.add_mouse_delta(x as f32, y as f32);
            input.mouse_pos[0] += x as f32;
            input.mouse_pos[1] += y as f32;
        }
    }

    pub fn on_game_viewport_pointer(&mut self, input: &mut InputState, vp_pos: [f32; 2]) -> bool {
        self.saved_viewport_pos = vp_pos;
        if self.active_grab && self.device_motion {
            return false;
        }
        if self.has_viewport_pos {
            input.add_mouse_delta(vp_pos[0] - input.mouse_pos[0], vp_pos[1] - input.mouse_pos[1]);
        }
        self.has_viewport_pos = true;
        input.mouse_pos = vp_pos;
        true
    }

    pub fn on_game_viewport_clicked(&mut self) {
        self.user_released = false;
    }

    pub fn set_window_focused(
        &mut self,
        window: Option<&Window>,
        input: &mut InputState,
        focused: bool,
    ) {
        self.window_focused = focused;
        self.absolute_raw = None;
        if !focused {
            self.set_grab_state(input, false);
            self.active_visible = true;
            if let Some(w) = window {
                apply_os_grab(w, false);
                w.set_cursor_visible(true);
            }
        }
    }

    pub fn force_release(
        &mut self,
        window: Option<&Window>,
        input: &mut InputState,
        user_triggered: bool,
    ) {
        if user_triggered {
            self.user_released = true;
        }
        self.set_grab_state(input, false);
        self.active_visible = true;
        if let Some(w) = window {
            apply_os_grab(w, false);
            w.set_cursor_visible(true);
        }
    }

    pub fn reset_all(&mut self, window: Option<&Window>, input: &mut InputState) {
        self.desired_locked = false;
        self.desired_visible = true;
        self.user_released = false;
        self.has_viewport_pos = false;
        self.force_release(window, input, false);
    }
}

fn apply_os_grab(window: &Window, grab: bool) {
    if grab {
        if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
            let _ = window.set_cursor_grab(CursorGrabMode::Confined);
        }
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_cursor_capture_states_and_raw_motion_work() {
        let mut cap = EditorCursorCapture::default();
        let mut input = InputState::default();

        assert!(cap.on_game_viewport_pointer(&mut input, [400.0, 250.0]));
        assert_eq!(input.mouse_pos, [400.0, 250.0]);

        cap.apply_window_commands(vec![
            WindowCommand::SetCursorLocked(true),
            WindowCommand::SetCursorVisible(false),
        ]);
        assert!(cap.desired_locked);
        assert!(!cap.desired_visible);
        assert!(cap.can_engage(true));

        assert!(cap.set_grab_state(&mut input, true));
        cap.active_visible = false;
        assert!(cap.is_locked_active());
        assert!(cap.is_cursor_hidden());

        cap.on_device_motion(&mut input, (10000.0, 20000.0));
        assert!(!cap.device_motion);
        cap.on_device_motion(&mut input, (13200.0, 18400.0));
        assert!(cap.device_motion);
        assert_eq!(input.mouse_delta, [100.0, -50.0]);
        assert_eq!(input.mouse_pos, [500.0, 200.0]);

        // Viewport hover does not clobber unbounded raw delta while device_motion is active.
        assert!(!cap.on_game_viewport_pointer(&mut input, [300.0, 180.0]));
        assert_eq!(input.mouse_pos, [500.0, 200.0]);

        // Shift+Esc release restores viewport position and waits for click to re-engage.
        cap.force_release(None, &mut input, true);
        assert!(!cap.is_locked_active());
        assert!(!cap.is_cursor_hidden());
        assert!(!cap.can_engage(true));
        assert_eq!(input.mouse_pos, [300.0, 180.0]);

        cap.on_game_viewport_clicked();
        assert!(cap.can_engage(true));

        // Focus loss drops grab immediately.
        assert!(cap.set_grab_state(&mut input, true));
        cap.set_window_focused(None, &mut input, false);
        assert!(!cap.is_locked_active());
        assert!(!cap.can_engage(true));
        cap.set_window_focused(None, &mut input, true);
        assert!(cap.can_engage(true));

        cap.reset_all(None, &mut input);
        assert!(!cap.desired_locked);
        assert!(cap.desired_visible);
    }
}
