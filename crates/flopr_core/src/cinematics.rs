use crate::components::{Camera, CameraMode};
use crate::world::EngineWorld;

fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenOverlayState {
    pub fade_alpha: f32,
    pub fade_from: f32,
    pub fade_target: f32,
    pub fade_elapsed: f32,
    pub fade_duration: f32,
    pub fade_color: [f32; 4],
    pub wipe_progress: f32,
    pub wipe_from: f32,
    pub wipe_target: f32,
    pub wipe_elapsed: f32,
    pub wipe_duration: f32,
    pub wipe_color: [f32; 4],
    pub wipe_direction: u8,
    pub letterbox_height: f32,
    pub letterbox_from: f32,
    pub letterbox_target: f32,
    pub letterbox_elapsed: f32,
    pub letterbox_duration: f32,
    pub letterbox_color: [f32; 4],
}

impl Default for ScreenOverlayState {
    fn default() -> Self {
        Self {
            fade_alpha: 0.0,
            fade_from: 0.0,
            fade_target: 0.0,
            fade_elapsed: 0.0,
            fade_duration: 0.0,
            fade_color: [0.0, 0.0, 0.0, 1.0],
            wipe_progress: 0.0,
            wipe_from: 0.0,
            wipe_target: 0.0,
            wipe_elapsed: 0.0,
            wipe_duration: 0.0,
            wipe_color: [0.0, 0.0, 0.0, 1.0],
            wipe_direction: 0,
            letterbox_height: 0.0,
            letterbox_from: 0.0,
            letterbox_target: 0.0,
            letterbox_elapsed: 0.0,
            letterbox_duration: 0.0,
            letterbox_color: [0.02, 0.02, 0.03, 1.0],
        }
    }
}

impl ScreenOverlayState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn fade_to(&mut self, target_alpha: f32, duration: f32, color: [f32; 4]) {
        let tgt = target_alpha.clamp(0.0, 1.0);
        self.fade_color = color;
        if duration <= 0.001 {
            self.fade_alpha = tgt;
            self.fade_from = tgt;
            self.fade_target = tgt;
            self.fade_elapsed = 0.0;
            self.fade_duration = 0.0;
        } else {
            self.fade_from = self.fade_alpha;
            self.fade_target = tgt;
            self.fade_elapsed = 0.0;
            self.fade_duration = duration;
        }
    }

    pub fn wipe_to(&mut self, target: f32, duration: f32, direction: u8, color: [f32; 4]) {
        let tgt = target.clamp(0.0, 1.0);
        self.wipe_direction = direction % 4;
        self.wipe_color = color;
        if duration <= 0.001 {
            self.wipe_progress = tgt;
            self.wipe_from = tgt;
            self.wipe_target = tgt;
            self.wipe_elapsed = 0.0;
            self.wipe_duration = 0.0;
        } else {
            self.wipe_from = self.wipe_progress;
            self.wipe_target = tgt;
            self.wipe_elapsed = 0.0;
            self.wipe_duration = duration;
        }
    }

    pub fn letterbox_to(&mut self, height: f32, duration: f32, color: [f32; 4]) {
        let tgt = height.clamp(0.0, 0.25);
        self.letterbox_color = color;
        if duration <= 0.001 {
            self.letterbox_height = tgt;
            self.letterbox_from = tgt;
            self.letterbox_target = tgt;
            self.letterbox_elapsed = 0.0;
            self.letterbox_duration = 0.0;
        } else {
            self.letterbox_from = self.letterbox_height;
            self.letterbox_target = tgt;
            self.letterbox_elapsed = 0.0;
            self.letterbox_duration = duration;
        }
    }

    pub fn step(&mut self, dt: f32) {
        let d = dt.max(0.0);
        if self.fade_duration > 0.0 {
            self.fade_elapsed += d;
            let u = smoothstep01(self.fade_elapsed / self.fade_duration);
            self.fade_alpha = self.fade_from + (self.fade_target - self.fade_from) * u;
            if self.fade_elapsed >= self.fade_duration {
                self.fade_alpha = self.fade_target;
                self.fade_duration = 0.0;
            }
        }
        if self.wipe_duration > 0.0 {
            self.wipe_elapsed += d;
            let u = smoothstep01(self.wipe_elapsed / self.wipe_duration);
            self.wipe_progress = self.wipe_from + (self.wipe_target - self.wipe_from) * u;
            if self.wipe_elapsed >= self.wipe_duration {
                self.wipe_progress = self.wipe_target;
                self.wipe_duration = 0.0;
            }
        }
        if self.letterbox_duration > 0.0 {
            self.letterbox_elapsed += d;
            let u = smoothstep01(self.letterbox_elapsed / self.letterbox_duration);
            self.letterbox_height =
                self.letterbox_from + (self.letterbox_target - self.letterbox_from) * u;
            if self.letterbox_elapsed >= self.letterbox_duration {
                self.letterbox_height = self.letterbox_target;
                self.letterbox_duration = 0.0;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CutsceneAction {
    Fade {
        target_alpha: f32,
        duration: f32,
        color: [f32; 4],
    },
    Letterbox {
        height: f32,
        duration: f32,
    },
    Camera3D {
        pos: [f32; 3],
        target: [f32; 3],
        fov_deg: Option<f32>,
        duration: f32,
    },
    Camera2D {
        pos: [f32; 2],
        zoom: Option<f32>,
        duration: f32,
    },
    Wait {
        duration: f32,
    },
    Event {
        name: String,
        data: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct CutscenePlayer {
    pub steps: Vec<CutsceneAction>,
    pub active: bool,
    pub skippable: bool,
    pub skip_requested: bool,
    pub index: usize,
    pub step_elapsed: f32,
    pub start_cam_pos: [f32; 3],
    pub start_cam_target: [f32; 3],
    pub start_cam_fov: f32,
    pub start_cam_zoom: f32,
    pub step_initialized: bool,
}

impl CutscenePlayer {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn clear(&mut self) {
        self.steps.clear();
        self.active = false;
        self.skip_requested = false;
        self.index = 0;
        self.step_elapsed = 0.0;
        self.step_initialized = false;
    }

    pub fn push(&mut self, action: CutsceneAction) {
        self.steps.push(action);
    }

    pub fn play(&mut self, skippable: bool) {
        if self.steps.is_empty() {
            self.active = false;
            return;
        }
        self.active = true;
        self.skippable = skippable;
        self.skip_requested = false;
        self.index = 0;
        self.step_elapsed = 0.0;
        self.step_initialized = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn request_skip(&mut self) {
        if self.active && self.skippable {
            self.skip_requested = true;
        }
    }
}

fn active_cam_id(world: &EngineWorld) -> Option<u64> {
    let mut fallback: Option<u64> = None;
    for (meta, cam) in world
        .ecs
        .query::<(&crate::components::EntityMeta, &Camera)>()
        .iter()
    {
        if cam.normalized_render_target().is_some() || !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        if cam.active {
            return Some(meta.id);
        }
        if fallback.is_none() {
            fallback = Some(meta.id);
        }
    }
    fallback
}

fn lerp3(a: [f32; 3], b: [f32; 3], u: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

fn apply_cam3d_pose(world: &mut EngineWorld, pos: [f32; 3], target: [f32; 3], fov_deg: Option<f32>) {
    let Some(id) = active_cam_id(world) else {
        return;
    };
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    world.set_camera_world_position(id, pos);
    if let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent) {
        cam.use_transform_rotation = false;
        match cam.mode {
            CameraMode::Ortho3D { ortho_height, .. } => {
                cam.mode = CameraMode::Ortho3D {
                    ortho_height,
                    target,
                };
            }
            _ => {
                let cur_fov = match cam.mode {
                    CameraMode::Perspective3D { fov_deg: f, .. } => f,
                    _ => 55.0,
                };
                cam.mode = CameraMode::Perspective3D {
                    fov_deg: fov_deg.unwrap_or(cur_fov),
                    target,
                };
            }
        }
    }
}

fn apply_cam2d_pose(world: &mut EngineWorld, pos: [f32; 2], zoom: Option<f32>) {
    let Some(id) = active_cam_id(world) else {
        return;
    };
    let Some(&ent) = world.id_to_entity.get(&id) else {
        return;
    };
    let z = world.world_transform(id).position[2];
    world.set_camera_world_position(id, [pos[0], pos[1], z]);
    if let Ok(mut cam) = world.ecs.get::<&mut Camera>(ent) {
        let cur_zoom = match cam.mode {
            CameraMode::Ortho2D { zoom: z } => z,
            _ => 1.0,
        };
        cam.mode = CameraMode::Ortho2D {
            zoom: zoom.unwrap_or(cur_zoom).max(0.05),
        };
    }
}

pub fn step_cutscene(world: &mut EngineWorld, dt: f32) {
    if !world.cutscene.active {
        return;
    }

    if world.cutscene.skip_requested {
        world.cutscene_skip_count += 1;
        let remaining = world.cutscene.steps[world.cutscene.index.min(world.cutscene.steps.len())..].to_vec();
        for action in remaining {
            match action {
                CutsceneAction::Camera3D {
                    pos,
                    target,
                    fov_deg,
                    ..
                } => apply_cam3d_pose(world, pos, target, fov_deg),
                CutsceneAction::Camera2D { pos, zoom, .. } => apply_cam2d_pose(world, pos, zoom),
                _ => {}
            }
        }
        world
            .screen_overlay
            .letterbox_to(0.0, 0.2, world.screen_overlay.letterbox_color);
        world
            .screen_overlay
            .fade_to(0.0, 0.2, world.screen_overlay.fade_color);
        world.cutscene.active = false;
        world.cutscene.skip_requested = false;
        world
            .pending_events
            .push((String::from("cutscene_skipped"), String::new()));
        return;
    }

    let mut remaining_dt = dt.max(0.0);
    let mut safety = 0usize;

    while world.cutscene.active && safety < 32 {
        safety += 1;
        let idx = world.cutscene.index;
        if idx >= world.cutscene.steps.len() {
            world.cutscene.active = false;
            world
                .pending_events
                .push((String::from("cutscene_finished"), String::new()));
            return;
        }

        let action = world.cutscene.steps[idx].clone();
        if !world.cutscene.step_initialized {
            world.cutscene.step_initialized = true;
            world.cutscene.step_elapsed = 0.0;
            if let Some((tr, cam)) = world.active_camera() {
                world.cutscene.start_cam_pos = tr.position;
                match cam.mode {
                    CameraMode::Perspective3D { fov_deg, target } => {
                        world.cutscene.start_cam_fov = fov_deg;
                        world.cutscene.start_cam_target = if cam.use_transform_rotation {
                            let forward = crate::scene3d::transform_forward(&tr);
                            std::array::from_fn(|i| tr.position[i] + forward[i])
                        } else {
                            target
                        };
                    }
                    CameraMode::Ortho3D {
                        ortho_height,
                        target,
                    } => {
                        world.cutscene.start_cam_fov = ortho_height;
                        world.cutscene.start_cam_target = if cam.use_transform_rotation {
                            let forward = crate::scene3d::transform_forward(&tr);
                            std::array::from_fn(|i| tr.position[i] + forward[i])
                        } else {
                            target
                        };
                    }
                    CameraMode::Ortho2D { zoom } => {
                        world.cutscene.start_cam_zoom = zoom;
                    }
                }
            }
            match &action {
                CutsceneAction::Fade {
                    target_alpha,
                    duration,
                    color,
                } => {
                    world.screen_overlay.fade_to(*target_alpha, *duration, *color);
                    if *duration <= 0.001 {
                        world.cutscene.index += 1;
                        world.cutscene.step_initialized = false;
                        continue;
                    }
                }
                CutsceneAction::Letterbox { height, duration } => {
                    let col = world.screen_overlay.letterbox_color;
                    world.screen_overlay.letterbox_to(*height, *duration, col);
                    if *duration <= 0.001 {
                        world.cutscene.index += 1;
                        world.cutscene.step_initialized = false;
                        continue;
                    }
                }
                CutsceneAction::Event { name, data } => {
                    world.pending_events.push((name.clone(), data.clone()));
                    world.cutscene.index += 1;
                    world.cutscene.step_initialized = false;
                    continue;
                }
                _ => {}
            }
        }

        let dur = match &action {
            CutsceneAction::Fade { duration, .. }
            | CutsceneAction::Letterbox { duration, .. }
            | CutsceneAction::Camera3D { duration, .. }
            | CutsceneAction::Camera2D { duration, .. }
            | CutsceneAction::Wait { duration } => duration.max(0.0),
            CutsceneAction::Event { .. } => 0.0,
        };

        if dur <= 0.001 {
            match action {
                CutsceneAction::Camera3D {
                    pos,
                    target,
                    fov_deg,
                    ..
                } => apply_cam3d_pose(world, pos, target, fov_deg),
                CutsceneAction::Camera2D { pos, zoom, .. } => apply_cam2d_pose(world, pos, zoom),
                _ => {}
            }
            world.cutscene.index += 1;
            world.cutscene.step_initialized = false;
            continue;
        }

        world.cutscene.step_elapsed += remaining_dt;
        let u = smoothstep01(world.cutscene.step_elapsed / dur);

        match action {
            CutsceneAction::Camera3D {
                pos,
                target,
                fov_deg,
                ..
            } => {
                let p = lerp3(world.cutscene.start_cam_pos, pos, u);
                let t = lerp3(world.cutscene.start_cam_target, target, u);
                let f = fov_deg.map(|tf| {
                    world.cutscene.start_cam_fov + (tf - world.cutscene.start_cam_fov) * u
                });
                apply_cam3d_pose(world, p, t, f);
            }
            CutsceneAction::Camera2D { pos, zoom, .. } => {
                let p = [
                    world.cutscene.start_cam_pos[0] + (pos[0] - world.cutscene.start_cam_pos[0]) * u,
                    world.cutscene.start_cam_pos[1] + (pos[1] - world.cutscene.start_cam_pos[1]) * u,
                ];
                let z = zoom.map(|tz| {
                    world.cutscene.start_cam_zoom + (tz - world.cutscene.start_cam_zoom) * u
                });
                apply_cam2d_pose(world, p, z);
            }
            _ => {}
        }

        if world.cutscene.step_elapsed >= dur {
            remaining_dt = world.cutscene.step_elapsed - dur;
            world.cutscene.index += 1;
            world.cutscene.step_initialized = false;
        } else {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{
        Camera, CameraMode, EasingKind, EntityData, TweenProperty, UiElement, ViewMode,
    };
    use crate::scene3d::Light3D;

    #[test]
    fn screen_overlay_fades_wipes_and_letterboxes_smoothly() {
        let mut ov = ScreenOverlayState::default();
        ov.fade_to(1.0, 1.0, [0.1, 0.2, 0.3, 1.0]);
        ov.wipe_to(1.0, 0.5, 2, [0.0, 0.0, 0.0, 1.0]);
        ov.letterbox_to(0.15, 0.5, [0.0, 0.0, 0.0, 1.0]);

        ov.step(0.5);
        assert!((ov.fade_alpha - 0.5).abs() < 1e-4);
        assert!((ov.wipe_progress - 1.0).abs() < 1e-4);
        assert_eq!(ov.wipe_direction, 2);
        assert!((ov.letterbox_height - 0.15).abs() < 1e-4);

        ov.step(0.5);
        assert!((ov.fade_alpha - 1.0).abs() < 1e-4);
    }

    #[test]
    fn camera_path_owns_follow_until_the_last_frame() {
        for fps in [30,60] {
            let mut world = EngineWorld::new();
            let mut rig = EntityData::new_empty(0,"Rig");
            rig.transform.position[0] = 4.0;
            let parent = world.spawn_from_data(rig);
            let mut lens = EntityData::new_empty(0,"Lens");
            lens.parent = Some(parent);
            lens.camera = Some(Camera { active:true, follow_target:Some("Rig".into()), follow_smooth:5.0, ..Default::default() });
            let id = world.spawn_from_data(lens);
            world.cutscene.push(CutsceneAction::Camera2D { pos:[10.0,0.0], zoom:None, duration:0.4 });
            world.cutscene.play(true);
            for frame in 0..=fps*2/5 {
                let t = frame as f32 / (fps*2/5) as f32;
                let x = world.world_transform(id).position[0];
                assert!((x - (4.0 + 6.0*t*t*(3.0-2.0*t))).abs() < 1e-4);
                world.step_physics(1.0/fps as f32);
            }
        }
    }

    #[test]
    fn cutscene_player_drives_3d_camera_events_and_skip() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut cam = EntityData::new_empty(0, "MainCam");
        cam.transform.position = [0.0, 2.0, 10.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        let mut remote = EntityData::new_empty(0, "Remote");
        remote.camera = cam.camera.clone();
        remote.camera.as_mut().unwrap().render_target = Some("rt:remote".into());
        remote.transform.position = [9.0, 0.0, 4.0];
        let remote_id = world.spawn_from_data(remote);
        let cam_id = world.spawn_from_data(cam);

        world.cutscene.push(CutsceneAction::Letterbox {
            height: 0.14,
            duration: 0.2,
        });
        world.cutscene.push(CutsceneAction::Camera3D {
            pos: [4.0, 6.0, 2.0],
            target: [2.0, 1.0, -3.0],
            fov_deg: Some(40.0),
            duration: 1.0,
        });
        world.cutscene.push(CutsceneAction::Event {
            name: String::from("cutscene_mid"),
            data: String::from("ok"),
        });
        world.cutscene.push(CutsceneAction::Wait { duration: 1.0 });
        world.cutscene.play(true);
        assert!(world.cutscene.is_active());

        world.step_physics(0.5);
        world.step_physics(0.8);
        assert!(world.pending_events.iter().any(|(n, _)| n == "cutscene_mid"));

        assert_eq!(world.world_transform(remote_id).position, [9.0, 0.0, 4.0]);
        let ent = world.get_entity_data(cam_id).unwrap();
        assert!((ent.transform.position[0] - 4.0).abs() < 0.05);
        if let CameraMode::Perspective3D { fov_deg, target } = ent.camera.unwrap().mode {
            assert!((fov_deg - 40.0).abs() < 0.2);
            assert!((target[2] - (-3.0)).abs() < 0.05);
        } else {
            panic!("expected perspective3d");
        }

        world.cutscene.request_skip();
        world.step_physics(0.016);
        assert!(!world.cutscene.is_active());
    }

    #[test]
    fn extended_3d_ui_tweens_and_world_to_screen_work() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut cam = EntityData::new_empty(0, "Cam");
        cam.transform.position = [0.0, 0.0, 10.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 60.0,
                target: [0.0, 0.0, 0.0],
            },
            active: true,
            ..Default::default()
        });
        let cam_id = world.spawn_from_data(cam);

        let mut light = EntityData::new_empty(0, "Sun");
        light.light3d = Some(Light3D::default());
        let light_id = world.spawn_from_data(light);

        let mut card = EntityData::new_empty(0, "Card");
        card.ui = Some(UiElement::default());
        let card_id = world.spawn_from_data(card);

        world.start_tween(cam_id, TweenProperty::PosZ, 6.0, 0.5, EasingKind::Linear);
        world.start_tween(cam_id, TweenProperty::RotY, 45.0, 0.5, EasingKind::Linear);
        world.start_tween(cam_id, TweenProperty::CameraFov, 45.0, 0.5, EasingKind::Linear);
        world.start_tween(
            cam_id,
            TweenProperty::CameraTargetX,
            2.0,
            0.5,
            EasingKind::Linear,
        );
        world.start_tween(
            light_id,
            TweenProperty::LightIntensity,
            5.0,
            0.5,
            EasingKind::Linear,
        );
        world.start_tween(card_id, TweenProperty::UiScale, 1.5, 0.5, EasingKind::Linear);

        world.step_physics(0.5);

        let cam_d = world.get_entity_data(cam_id).unwrap();
        assert!((cam_d.transform.position[2] - 6.0).abs() < 1e-3);
        assert!((cam_d.transform.rotation_deg[1] - 45.0).abs() < 1e-3);
        if let CameraMode::Perspective3D { fov_deg, target } = cam_d.camera.unwrap().mode {
            assert!((fov_deg - 45.0).abs() < 1e-3);
            assert!((target[0] - 2.0).abs() < 1e-3);
        }
        assert!((world.get_entity_data(light_id).unwrap().light3d.unwrap().intensity - 5.0).abs() < 1e-3);
        assert!((world.get_entity_data(card_id).unwrap().ui.unwrap().ui_scale - 1.5).abs() < 1e-3);

        let (pt, visible) = world.world_to_screen_3d([2.0, 0.0, 0.0], [1280, 720]);
        assert!(visible);
        assert!((pt[0] - 640.0).abs() < 5.0);
        assert!((pt[1] - 360.0).abs() < 5.0);

        let (_behind, behind_vis) = world.world_to_screen_3d([2.0, 0.0, 12.0], [1280, 720]);
        assert!(!behind_vis);
    }
}
