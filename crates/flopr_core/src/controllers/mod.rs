//! Built-in 2D/3D movement controllers (`PlatformerController2D`, `TopDownController2D`, `ThirdPersonController3D`).

mod step;

use crate::world::EngineWorld;
use serde::{Deserialize, Serialize};

pub(crate) use step::*;

pub(crate) fn input_down(world: &EngineWorld, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if world.input_map.contains_key(trimmed) {
        return world.input.is_action_down(trimmed, &world.input_map);
    }
    if let Some(btn) = trimmed.strip_prefix("mouse_") {
        world.input.is_mouse_down(btn)
    } else {
        world.input.is_key_down(trimmed)
    }
}

pub(crate) fn input_just_pressed(world: &EngineWorld, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if world.input_map.contains_key(trimmed) {
        return world.input.is_action_just_pressed(trimmed, &world.input_map);
    }
    if let Some(btn) = trimmed.strip_prefix("mouse_") {
        world.input.is_mouse_just_pressed(btn)
    } else {
        world.input.is_key_just_pressed(trimmed)
    }
}

pub(crate) fn input_just_released(world: &EngineWorld, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if world.input_map.contains_key(trimmed) {
        return world.input.is_action_just_released(trimmed, &world.input_map);
    }
    if let Some(btn) = trimmed.strip_prefix("mouse_") {
        world.input.is_mouse_just_released(btn)
    } else {
        world.input.is_key_just_released(trimmed)
    }
}

pub(crate) fn move_toward(cur: f32, target: f32, max_delta: f32) -> f32 {
    let diff = target - cur;
    if diff.abs() <= max_delta {
        target
    } else {
        cur + diff.signum() * max_delta
    }
}

pub(crate) fn angle_move_toward_deg(cur: f32, target: f32, max_delta: f32) -> f32 {
    let diff = (target - cur).rem_euclid(360.0);
    let signed = if diff > 180.0 { diff - 360.0 } else { diff };
    if signed.abs() <= max_delta {
        target
    } else {
        cur + signed.signum() * max_delta
    }
}

pub(crate) fn is_gameplay_paused_for_controllers(
    world: &EngineWorld,
    pause_during_dialogue: bool,
) -> bool {
    world.cutscene.is_active() || (pause_during_dialogue && world.dialogue.active)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformerController2D {
    pub enabled: bool,
    pub move_speed: f32,
    pub ground_accel: f32,
    pub ground_decel: f32,
    pub air_accel: f32,
    pub air_decel: f32,
    pub jump_velocity: f32,
    pub jump_cut_multiplier: f32,
    pub coyote_time: f32,
    pub jump_buffer_time: f32,
    pub max_fall_speed: f32,
    pub max_air_jumps: u8,
    pub allow_drop_through: bool,
    pub auto_flip_x: bool,
    pub facing_right: bool,
    pub pause_during_dialogue: bool,
    pub left_action: String,
    pub right_action: String,
    pub down_action: String,
    pub jump_action: String,
    pub idle_clip: String,
    pub run_clip: String,
    pub jump_clip: String,
    pub fall_clip: String,
    #[serde(skip)]
    pub coyote_timer: f32,
    #[serde(skip)]
    pub jump_buffer_timer: f32,
    #[serde(skip)]
    pub air_jumps_left: u8,
    #[serde(skip)]
    pub drop_through_timer: f32,
    #[serde(skip)]
    pub just_jumped: bool,
    #[serde(skip)]
    pub just_landed: bool,
    #[serde(skip)]
    pub was_grounded: bool,
}

impl Default for PlatformerController2D {
    fn default() -> Self {
        Self {
            enabled: true,
            move_speed: 240.0,
            ground_accel: 1800.0,
            ground_decel: 2200.0,
            air_accel: 1200.0,
            air_decel: 600.0,
            jump_velocity: 480.0,
            jump_cut_multiplier: 0.5,
            coyote_time: 0.12,
            jump_buffer_time: 0.12,
            max_fall_speed: 720.0,
            max_air_jumps: 0,
            allow_drop_through: true,
            auto_flip_x: true,
            facing_right: true,
            pause_during_dialogue: true,
            left_action: String::from("move_left"),
            right_action: String::from("move_right"),
            down_action: String::from("move_down"),
            jump_action: String::from("jump"),
            idle_clip: String::from("idle"),
            run_clip: String::from("run"),
            jump_clip: String::from("jump"),
            fall_clip: String::from("fall"),
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            air_jumps_left: 0,
            drop_through_timer: 0.0,
            just_jumped: false,
            just_landed: false,
            was_grounded: false,
        }
    }
}

impl PlatformerController2D {
    pub fn preserve_runtime_from(&mut self, prev: &Self) {
        self.coyote_timer = prev.coyote_timer;
        self.jump_buffer_timer = prev.jump_buffer_timer;
        self.air_jumps_left = prev.air_jumps_left;
        self.drop_through_timer = prev.drop_through_timer;
        self.just_jumped = prev.just_jumped;
        self.just_landed = prev.just_landed;
        self.was_grounded = prev.was_grounded;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TopDownFacingMode {
    None,
    #[default]
    FlipX,
    RotateToMove,
}

impl TopDownFacingMode {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Some(Self::None),
            "flip_x" | "flipx" | "flip" => Some(Self::FlipX),
            "rotate_to_move" | "rotate" => Some(Self::RotateToMove),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TopDownController2D {
    pub enabled: bool,
    pub move_speed: f32,
    pub acceleration: f32,
    pub friction: f32,
    pub dash_enabled: bool,
    pub dash_speed: f32,
    pub dash_duration: f32,
    pub dash_cooldown: f32,
    pub dash_action: String,
    pub facing_mode: TopDownFacingMode,
    pub rotation_offset_deg: f32,
    pub turn_speed_deg: f32,
    pub pause_during_dialogue: bool,
    pub left_action: String,
    pub right_action: String,
    pub up_action: String,
    pub down_action: String,
    pub idle_clip: String,
    pub move_clip: String,
    pub dash_clip: String,
    #[serde(skip)]
    pub dash_timer: f32,
    #[serde(skip)]
    pub dash_cooldown_timer: f32,
    #[serde(skip)]
    pub dash_dir: [f32; 2],
    #[serde(skip)]
    pub facing_dir: [f32; 2],
}

impl Default for TopDownController2D {
    fn default() -> Self {
        Self {
            enabled: true,
            move_speed: 220.0,
            acceleration: 1600.0,
            friction: 1800.0,
            dash_enabled: false,
            dash_speed: 560.0,
            dash_duration: 0.15,
            dash_cooldown: 0.65,
            dash_action: String::from("shift"),
            facing_mode: TopDownFacingMode::FlipX,
            rotation_offset_deg: 0.0,
            turn_speed_deg: 720.0,
            pause_during_dialogue: true,
            left_action: String::from("move_left"),
            right_action: String::from("move_right"),
            up_action: String::from("move_up"),
            down_action: String::from("move_down"),
            idle_clip: String::from("idle"),
            move_clip: String::from("walk"),
            dash_clip: String::from("dash"),
            dash_timer: 0.0,
            dash_cooldown_timer: 0.0,
            dash_dir: [1.0, 0.0],
            facing_dir: [1.0, 0.0],
        }
    }
}

impl TopDownController2D {
    pub fn preserve_runtime_from(&mut self, prev: &Self) {
        self.dash_timer = prev.dash_timer;
        self.dash_cooldown_timer = prev.dash_cooldown_timer;
        self.dash_dir = prev.dash_dir;
        if prev.facing_dir[0].abs() > 1e-4 || prev.facing_dir[1].abs() > 1e-4 {
            self.facing_dir = prev.facing_dir;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThirdPersonController3D {
    pub enabled: bool,
    pub move_speed: f32,
    pub sprint_speed: f32,
    pub acceleration: f32,
    pub deceleration: f32,
    pub air_control: f32,
    pub jump_velocity: f32,
    pub gravity_scale: f32,
    pub coyote_time: f32,
    pub jump_buffer_time: f32,
    pub turn_speed_deg: f32,
    pub model_yaw_offset_deg: f32,
    pub camera_follow: bool,
    pub camera_distance: f32,
    pub camera_height: f32,
    pub camera_look_height: f32,
    pub camera_smooth: f32,
    pub camera_orbit_speed_deg: f32,
    pub camera_yaw_deg: f32,
    pub mouse_look: bool,
    pub mouse_sensitivity: f32,
    pub camera_pitch_deg: f32,
    pub camera_pitch_min_deg: f32,
    pub camera_pitch_max_deg: f32,
    pub camera_collision: bool,
    pub first_person_toggle_action: String,
    pub first_person_eye_height: f32,
    pub orbit_left_key: String,
    pub orbit_right_key: String,
    pub sprint_action: String,
    pub left_action: String,
    pub right_action: String,
    pub forward_action: String,
    pub backward_action: String,
    // Defaults to `space` rather than the `"jump"` action because `default_input_map` binds `w`/`up` to `"jump"`.
    pub jump_action: String,
    pub auto_animate: bool,
    pub anim_crossfade: f32,
    pub idle_clip: String,
    pub walk_clip: String,
    pub run_clip: String,
    pub jump_clip: String,
    pub pause_during_dialogue: bool,
    #[serde(skip)]
    pub vel: [f32; 3],
    #[serde(skip)]
    pub coyote_timer: f32,
    #[serde(skip)]
    pub jump_buffer_timer: f32,
    #[serde(skip)]
    pub is_grounded: bool,
    #[serde(skip)]
    pub just_jumped: bool,
    #[serde(skip)]
    pub just_landed: bool,
    #[serde(skip)]
    pub was_grounded: bool,
    #[serde(skip)]
    pub current_cam_yaw_deg: f32,
    #[serde(skip)]
    pub cam_yaw_initialized: bool,
    #[serde(skip)]
    pub current_cam_pitch_deg: f32,
    #[serde(skip)]
    pub cam_pitch_initialized: bool,
    #[serde(skip)]
    pub first_person: bool,
}

impl Default for ThirdPersonController3D {
    fn default() -> Self {
        Self {
            enabled: true,
            move_speed: 5.5,
            sprint_speed: 8.5,
            acceleration: 28.0,
            deceleration: 32.0,
            air_control: 0.45,
            jump_velocity: 6.8,
            gravity_scale: 1.6,
            coyote_time: 0.12,
            jump_buffer_time: 0.12,
            turn_speed_deg: 540.0,
            model_yaw_offset_deg: 0.0,
            camera_follow: true,
            camera_distance: 7.0,
            camera_height: 3.2,
            camera_look_height: 1.2,
            camera_smooth: 10.0,
            camera_orbit_speed_deg: 110.0,
            camera_yaw_deg: 0.0,
            mouse_look: false,
            mouse_sensitivity: 0.18,
            camera_pitch_deg: 16.0,
            camera_pitch_min_deg: -65.0,
            camera_pitch_max_deg: 70.0,
            camera_collision: true,
            first_person_toggle_action: String::new(),
            first_person_eye_height: 1.6,
            orbit_left_key: String::new(),
            orbit_right_key: String::new(),
            sprint_action: String::from("shift"),
            left_action: String::from("move_left"),
            right_action: String::from("move_right"),
            forward_action: String::from("move_up"),
            backward_action: String::from("move_down"),
            jump_action: String::from("space"),
            auto_animate: true,
            anim_crossfade: 0.15,
            idle_clip: String::from("idle"),
            walk_clip: String::from("walk"),
            run_clip: String::from("run"),
            jump_clip: String::from("jump"),
            pause_during_dialogue: true,
            vel: [0.0, 0.0, 0.0],
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            is_grounded: false,
            just_jumped: false,
            just_landed: false,
            was_grounded: false,
            current_cam_yaw_deg: 0.0,
            cam_yaw_initialized: false,
            current_cam_pitch_deg: 16.0,
            cam_pitch_initialized: false,
            first_person: false,
        }
    }
}

impl ThirdPersonController3D {
    pub fn preserve_runtime_from(&mut self, prev: &Self) {
        self.vel = prev.vel;
        self.coyote_timer = prev.coyote_timer;
        self.jump_buffer_timer = prev.jump_buffer_timer;
        self.is_grounded = prev.is_grounded;
        self.just_jumped = prev.just_jumped;
        self.just_landed = prev.just_landed;
        self.was_grounded = prev.was_grounded;
        self.current_cam_yaw_deg = prev.current_cam_yaw_deg;
        self.cam_yaw_initialized = prev.cam_yaw_initialized;
        self.current_cam_pitch_deg = prev.current_cam_pitch_deg;
        self.cam_pitch_initialized = prev.cam_pitch_initialized;
        self.first_person = prev.first_person;
    }
}
