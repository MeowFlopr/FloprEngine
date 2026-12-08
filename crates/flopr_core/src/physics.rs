use crate::components::{
    AnimKeyframe, AnimTrack, AnimTrackTarget, AnimationPlayer, Camera, CameraAspectMode,
    CameraMode, Collider2D, ColliderShape2D, EntityMeta, KeyframeValue, Particle2D,
    ParticleEmitter2D, PointLight2D, RigidBody2D, Sprite2D, SpriteAnimation, TileMap2D, Transform,
    UiElement, UiKind, Velocity,
};
use crate::scene3d::{Animator3D, ParticleEmitter3D};
use crate::world::EngineWorld;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CollisionEvent {
    pub entity_a: u64,
    pub entity_b: u64,
    pub normal: [f32; 2],
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TriggerEvent {
    pub entity_a: u64,
    pub entity_b: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaycastHit2D {
    pub entity_id: u64,
    pub entity_name: String,
    pub entity_tag: String,
    pub point: [f32; 2],
    pub normal: [f32; 2],
    pub distance: f32,
}

struct ColliderBody {
    id: u64,
    pos: [f32; 2],
    offset: [f32; 2],
    shape: ColliderShape2D,
    half_extents: [f32; 2],
    radius: f32,
    cos: f32,
    sin: f32,
    is_rotated: bool,
    is_static: bool,
    is_trigger: bool,
    is_one_way: bool,
    restitution: f32,
    mass: f32,
    friction: f32,
    layer: u32,
    mask: u32,
}

impl ColliderBody {
    fn center(&self) -> [f32; 2] {
        [self.pos[0] + self.offset[0], self.pos[1] + self.offset[1]]
    }

    fn aabb_half_extents(&self) -> [f32; 2] {
        match self.shape {
            ColliderShape2D::Box => {
                if self.is_rotated {
                    [
                        self.half_extents[0] * self.cos.abs()
                            + self.half_extents[1] * self.sin.abs(),
                        self.half_extents[0] * self.sin.abs()
                            + self.half_extents[1] * self.cos.abs(),
                    ]
                } else {
                    self.half_extents
                }
            }
            ColliderShape2D::Circle { .. } => [self.radius, self.radius],
        }
    }
}

struct TileMapMeta {
    id: u64,
    ent: hecs::Entity,
    origin: [f32; 2],
    tile_size: [f32; 2],
}

impl EngineWorld {
    pub fn step_physics(&mut self, dt: f32) {
        self.tick += 1;
        self.collision_events.clear();
        self.collision_enter_events.clear();
        self.collision_exit_events.clear();
        self.trigger_events.clear();
        self.trigger_enter_events.clear();
        self.trigger_exit_events.clear();

        // Step UI hit-testing before the `scaled_dt <= 0` pause early-return so menus stay interactive when paused.
        self.step_ui_buttons();

        let scaled_dt = (dt * self.time_scale.max(0.0)).max(0.0);
        if scaled_dt <= 0.0 {
            return;
        }

        self.elapsed += scaled_dt as f64;

        let mut pre_step_pos = HashMap::new();
        for (meta, _) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if self.is_entity_active_in_hierarchy(meta.id) {
                let wt = self.world_transform(meta.id);
                pre_step_pos.insert(meta.id, [wt.position[0], wt.position[1]]);
            }
        }

        self.step_animations(scaled_dt);
        self.step_animation_players(scaled_dt);
        crate::controllers::step_controllers_2d_pre(self, scaled_dt);
        self.ensure_rigidbody_velocities();
        self.reset_rigidbody_grounded();

        let (max_steps, fast_ids) = self.compute_ccd_fast_bodies(scaled_dt);

        let mut frame_collisions: Vec<CollisionEvent> = Vec::new();
        let mut frame_triggers: Vec<TriggerEvent> = Vec::new();

        if fast_ids.is_empty() || max_steps <= 1 {
            let mut prev_world_pos = HashMap::new();
            for (meta, _) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
                if self.is_entity_active_in_hierarchy(meta.id) {
                    let wt = self.world_transform(meta.id);
                    prev_world_pos.insert(meta.id, [wt.position[0], wt.position[1]]);
                }
            }

            self.apply_rigidbody_forces(scaled_dt, None);
            self.integrate_velocities(scaled_dt, None);

            self.collision_events.clear();
            self.trigger_events.clear();
            self.resolve_2d_collisions(&prev_world_pos, None);
            frame_collisions.extend(self.collision_events.iter().copied());
            frame_triggers.extend(self.trigger_events.iter().copied());
        } else {
            {
                let mut prev_world_pos = HashMap::new();
                for (meta, _) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
                    if self.is_entity_active_in_hierarchy(meta.id) {
                        let wt = self.world_transform(meta.id);
                        prev_world_pos.insert(meta.id, [wt.position[0], wt.position[1]]);
                    }
                }
                self.apply_rigidbody_forces(scaled_dt, Some((&fast_ids, false)));
                self.integrate_velocities(scaled_dt, Some((&fast_ids, false)));
                self.collision_events.clear();
                self.trigger_events.clear();
                self.resolve_2d_collisions(&prev_world_pos, Some((&fast_ids, false)));
                frame_collisions.extend(self.collision_events.iter().copied());
                frame_triggers.extend(self.trigger_events.iter().copied());
            }

            let sub_dt = scaled_dt / max_steps as f32;
            for _ in 0..max_steps {
                let mut prev_world_pos = HashMap::new();
                for (meta, _) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
                    if self.is_entity_active_in_hierarchy(meta.id) {
                        let wt = self.world_transform(meta.id);
                        prev_world_pos.insert(meta.id, [wt.position[0], wt.position[1]]);
                    }
                }
                self.apply_rigidbody_forces(sub_dt, Some((&fast_ids, true)));
                self.integrate_velocities(sub_dt, Some((&fast_ids, true)));
                self.collision_events.clear();
                self.trigger_events.clear();
                self.resolve_2d_collisions(&prev_world_pos, Some((&fast_ids, true)));
                frame_collisions.extend(self.collision_events.iter().copied());
                frame_triggers.extend(self.trigger_events.iter().copied());
            }
        }

        self.collision_events = frame_collisions;
        self.trigger_events = frame_triggers;
        self.finalize_collision_enter_exit();
        self.carry_moving_platform_riders(&pre_step_pos);
        crate::controllers::step_controllers_2d_post(self);

        self.step_tweens(scaled_dt);
        self.step_timers(scaled_dt);
        self.screen_overlay.step(scaled_dt);
        crate::cinematics::step_cutscene(self, scaled_dt);
        self.step_particles(scaled_dt);
        self.step_particles_3d(scaled_dt);
        crate::controllers::step_third_person_controllers_3d(self, scaled_dt);
        self.step_animators_3d(scaled_dt);
        self.step_physics_3d(scaled_dt);
        self.step_camera_2d(scaled_dt);
        crate::narrative::step_narrative(self, scaled_dt);
        self.snapshot_prev_collider2d_pos();
    }

    fn snapshot_prev_collider2d_pos(&mut self) {
        self.prev_collider2d_pos.clear();
        for (meta, _) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if self.is_entity_active_in_hierarchy(meta.id) {
                let wt = self.world_transform(meta.id);
                self.prev_collider2d_pos
                    .insert(meta.id, [wt.position[0], wt.position[1]]);
            }
        }
    }

    fn integrate_velocities(&mut self, dt: f32, fast_filter: Option<(&HashSet<u64>, bool)>) {
        let active_vel_ids: Vec<u64> = self
            .ecs
            .query::<(&EntityMeta, &Velocity)>()
            .iter()
            .filter_map(|(m, _)| {
                if !self.is_entity_active_in_hierarchy(m.id) {
                    return None;
                }
                if let Some((fast_ids, include_fast)) = fast_filter {
                    if fast_ids.contains(&m.id) != include_fast {
                        return None;
                    }
                }
                Some(m.id)
            })
            .collect();
        for id in active_vel_ids {
            if let Some(&ent) = self.id_to_entity.get(&id) {
                let vel = self.ecs.get::<&Velocity>(ent).ok().map(|v| *v);
                if let (Some(v), Ok(mut tr)) = (vel, self.ecs.get::<&mut Transform>(ent)) {
                    tr.position[0] += v.linear[0] * dt;
                    tr.position[1] += v.linear[1] * dt;
                    tr.position[2] += v.linear[2] * dt;
                    tr.rotation_deg[0] += v.angular_deg[0] * dt;
                    tr.rotation_deg[1] += v.angular_deg[1] * dt;
                    tr.rotation_deg[2] += v.angular_deg[2] * dt;
                }
            }
        }
    }

    fn reset_rigidbody_grounded(&mut self) {
        for (_, rb) in self.ecs.query::<&mut RigidBody2D>().iter().enumerate() {
            rb.is_grounded = false;
        }
    }

    fn compute_ccd_fast_bodies(&self, dt: f32) -> (u32, HashSet<u64>) {
        let mut max_steps = 1u32;
        let mut fast_ids = HashSet::new();
        for (meta, col, vel) in self
            .ecs
            .query::<(&EntityMeta, &Collider2D, &Velocity)>()
            .iter()
        {
            if col.is_static || col.is_kinematic || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let min_ext = match col.shape {
                ColliderShape2D::Box => {
                    let hx = col.half_extents[0] * wt.scale[0].abs();
                    let hy = col.half_extents[1] * wt.scale[1].abs();
                    hx.min(hy).max(1.0)
                }
                ColliderShape2D::Circle { radius } => {
                    (radius * wt.scale[0].abs().max(wt.scale[1].abs())).max(1.0)
                }
            };
            let disp = (vel.linear[0] * dt).hypot(vel.linear[1] * dt);
            let step_limit = if col.ccd { min_ext * 0.45 } else { min_ext * 0.9 };
            if disp > step_limit && step_limit > 0.01 {
                let cap = if col.ccd { 16 } else { 8 };
                let needed = (disp / step_limit).ceil() as u32;
                let clamped = needed.min(cap);
                if clamped > 1 {
                    fast_ids.insert(meta.id);
                    max_steps = max_steps.max(clamped);
                }
            }
        }
        (max_steps, fast_ids)
    }

    fn step_timers(&mut self, dt: f32) {
        let mut fired_events = Vec::new();
        let mut i = 0;
        while i < self.timers.len() {
            self.timers[i].remaining -= dt;
            if self.timers[i].remaining <= 0.0 {
                fired_events.push((
                    self.timers[i].event_name.clone(),
                    self.timers[i].event_data.clone(),
                ));
                if self.timers[i].repeating {
                    let dur = self.timers[i].duration.max(0.001);
                    while self.timers[i].remaining <= 0.0 {
                        self.timers[i].remaining += dur;
                    }
                    i += 1;
                } else {
                    self.timers.swap_remove(i);
                }
            } else {
                i += 1;
            }
        }
        self.pending_events.extend(fired_events);
    }

    fn step_tweens(&mut self, dt: f32) {
        let mut updates = Vec::with_capacity(self.tweens.len());
        let mut i = 0;
        while i < self.tweens.len() {
            self.tweens[i].elapsed += dt;
            let dur = self.tweens[i].duration.max(0.0001);
            let t = (self.tweens[i].elapsed / dur).clamp(0.0, 1.0);
            let eased = self.tweens[i].easing.eval(t);
            let val = self.tweens[i].from + (self.tweens[i].to - self.tweens[i].from) * eased;
            updates.push((self.tweens[i].entity_id, self.tweens[i].property, val));
            if self.tweens[i].elapsed >= dur {
                self.tweens.swap_remove(i);
            } else {
                i += 1;
            }
        }
        for (entity_id, property, val) in updates {
            self.apply_tween_value(entity_id, property, val);
        }
    }

    fn step_particles(&mut self, dt: f32) {
        let active_emitters: Vec<(u64, [f32; 2])> = self
            .ecs
            .query::<(&EntityMeta, &ParticleEmitter2D)>()
            .iter()
            .filter_map(|(m, _)| {
                if self.is_entity_active_in_hierarchy(m.id) {
                    let wt = self.world_transform(m.id);
                    Some((m.id, [wt.position[0], wt.position[1]]))
                } else {
                    None
                }
            })
            .collect();

        for (id, origin) in active_emitters {
            let Some(&ent) = self.id_to_entity.get(&id) else {
                continue;
            };
            let mut rng_draws = Vec::new();
            let actual = {
                let Ok(mut em) = self.ecs.get::<&mut ParticleEmitter2D>(ent) else {
                    continue;
                };
                let gx = em.gravity[0];
                let gy = em.gravity[1];
                for p in &mut em.particles {
                    p.age += dt;
                    p.vel[0] += gx * dt;
                    p.vel[1] += gy * dt;
                    p.pos[0] += p.vel[0] * dt;
                    p.pos[1] += p.vel[1] * dt;
                    p.rotation += p.angular_vel * dt;
                }
                em.particles.retain(|p| p.age < p.lifetime);

                let mut to_spawn = em.burst_queue;
                em.burst_queue = 0;
                if em.emitting && em.rate > 0.0 {
                    em.spawn_accum += em.rate * dt;
                    let count = em.spawn_accum.floor() as u32;
                    em.spawn_accum -= count as f32;
                    to_spawn = to_spawn.saturating_add(count);
                    if em.one_shot && to_spawn > 0 {
                        em.emitting = false;
                    }
                }
                let max_p = em.max_particles as usize;
                let avail = max_p.saturating_sub(em.particles.len());
                (to_spawn as usize).min(avail)
            };
            for _ in 0..actual {
                rng_draws.push((
                    self.rand_f64() as f32,
                    self.rand_f64() as f32,
                    self.rand_f64() as f32,
                    self.rand_f64() as f32,
                ));
            }
            let Ok(mut em) = self.ecs.get::<&mut ParticleEmitter2D>(ent) else {
                continue;
            };
            let lt_min = em.lifetime[0].max(0.02);
            let lt_max = em.lifetime[1].max(lt_min);
            let sp_min = em.speed[0];
            let sp_max = em.speed[1].max(sp_min);
            let direction_deg = em.direction_deg;
            let spread_deg = em.spread_deg;
            let size_start = em.size_start;
            let size_end = em.size_end;
            let color_start = em.color_start;
            let color_end = em.color_end;
            let base_pos = if em.local_space { [0.0, 0.0] } else { origin };
            for (r0, r1, r2, r3) in rng_draws {
                let life = lt_min + (lt_max - lt_min) * r0;
                let speed = sp_min + (sp_max - sp_min) * r1;
                let angle_deg = direction_deg + (r2 - 0.5) * spread_deg;
                let rad = angle_deg.to_radians();
                let ang_vel = (r3 - 0.5) * 180.0;
                em.particles.push(Particle2D {
                    pos: base_pos,
                    vel: [rad.cos() * speed, rad.sin() * speed],
                    age: 0.0,
                    lifetime: life,
                    size_start,
                    size_end,
                    rotation: angle_deg,
                    angular_vel: ang_vel,
                    color_start,
                    color_end,
                });
            }
        }

        let mut to_despawn = Vec::new();
        for (meta, em) in self.ecs.query::<(&EntityMeta, &ParticleEmitter2D)>().iter() {
            if em.auto_despawn
                && !em.emitting
                && em.burst_queue == 0
                && em.particles.is_empty()
            {
                to_despawn.push(meta.id);
            }
        }
        for id in to_despawn {
            let _ = self.despawn(id);
        }
    }

    fn step_particles_3d(&mut self, dt: f32) {
        let active: Vec<(u64, [f32; 3])> = self
            .ecs
            .query::<(&EntityMeta, &ParticleEmitter3D)>()
            .iter()
            .filter_map(|(m, _)| {
                if self.is_entity_active_in_hierarchy(m.id) {
                    Some((m.id, self.world_transform(m.id).position))
                } else {
                    None
                }
            })
            .collect();
        let mut rng = self.rng_state;
        for (id, origin) in active {
            if let Some(&ent) = self.id_to_entity.get(&id)
                && let Ok(mut em) = self.ecs.get::<&mut ParticleEmitter3D>(ent)
            {
                em.step(dt, origin, &mut rng);
            }
        }
        self.rng_state = rng;

        let mut to_despawn = Vec::new();
        for (meta, em) in self.ecs.query::<(&EntityMeta, &ParticleEmitter3D)>().iter() {
            if em.auto_despawn
                && !em.emitting
                && em.burst_queue == 0
                && em.particles.is_empty()
            {
                to_despawn.push(meta.id);
            }
        }
        for id in to_despawn {
            let _ = self.despawn(id);
        }
    }

    fn step_animators_3d(&mut self, dt: f32) {
        let active: Vec<u64> = self
            .ecs
            .query::<(&EntityMeta, &Animator3D)>()
            .iter()
            .filter_map(|(m, a)| (a.playing && self.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
            .collect();
        for id in active {
            if let Some(&ent) = self.id_to_entity.get(&id)
                && let Ok(mut anim) = self.ecs.get::<&mut Animator3D>(ent)
            {
                anim.step(dt);
            }
        }
    }

    pub fn step_ui_buttons(&mut self) {
        self.clicked_ui_buttons.clear();
        self.hovered_ui_elements.clear();
        self.hovered_ui_ids.clear();
        let vw = self.viewport_size[0].max(1) as f32;
        let vh = self.viewport_size[1].max(1) as f32;
        let resolved = self.resolve_all_ui_rects(vw, vh);
        let mx = self.input.mouse_pos[0];
        let my = self.input.mouse_pos[1];

        let mut focusables: Vec<(i32, u64, String, [f32; 4], bool)> = Vec::new();
        let mut scroll_rects: Vec<(i32, u64, [f32; 4], f32)> = Vec::new();

        for (meta, ui) in self.ecs.query::<(&EntityMeta, &UiElement)>().iter() {
            if !ui.visible || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let Some(&(rect, scale)) = resolved.get(&meta.id) else {
                continue;
            };
            if mx >= rect[0]
                && mx <= rect[0] + rect[2]
                && my >= rect[1]
                && my <= rect[1] + rect[3]
            {
                self.hovered_ui_elements.insert(meta.name.clone());
                self.hovered_ui_ids.insert(meta.id);
            }
            match &ui.kind {
                UiKind::Button { .. } | UiKind::Toggle { .. } | UiKind::Slider { .. } => {
                    focusables.push((ui.layer, meta.id, meta.name.clone(), rect, false));
                }
                UiKind::TextInput { .. } => {
                    focusables.push((ui.layer, meta.id, meta.name.clone(), rect, true));
                }
                UiKind::ScrollContainer { .. } => {
                    scroll_rects.push((ui.layer, meta.id, rect, scale));
                }
                _ => {}
            }
        }

        if self.input.mouse_wheel.abs() > 1e-4 && !scroll_rects.is_empty() {
            scroll_rects.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            for (_, sid, srect, scale) in scroll_rects {
                if mx >= srect[0]
                    && mx <= srect[0] + srect[2]
                    && my >= srect[1]
                    && my <= srect[1] + srect[3]
                {
                    let child_total: f32 = self
                        .ecs
                        .query::<(&EntityMeta, &UiElement)>()
                        .iter()
                        .filter(|(cm, cui)| {
                            cm.parent == Some(sid)
                                && cui.visible
                                && self.is_entity_active_in_hierarchy(cm.id)
                        })
                        .map(|(_, cui)| cui.size[1])
                        .sum();
                    if let Some(&ent) = self.id_to_entity.get(&sid)
                        && let Ok(mut ui) = self.ecs.get::<&mut UiElement>(ent)
                        && let UiKind::ScrollContainer {
                            scroll_y,
                            content_height,
                            spacing,
                            padding,
                            ..
                        } = &mut ui.kind
                    {
                        let child_count = self
                            .ecs
                            .query::<&EntityMeta>()
                            .iter()
                            .filter(|cm| cm.parent == Some(sid))
                            .count();
                        let auto_h = child_total
                            + padding[1]
                            + padding[3]
                            + (*spacing) * (child_count.saturating_sub(1) as f32);
                        let eff_h = if *content_height > 0.0 {
                            *content_height
                        } else {
                            auto_h
                        };
                        let max_scroll = (eff_h - (srect[3] / scale.max(0.1))).max(0.0);
                        *scroll_y = (*scroll_y - self.input.mouse_wheel * 24.0).clamp(0.0, max_scroll);
                    }
                    break;
                }
            }
        }

        focusables.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if let Some(fid) = self.focused_ui_id
            && !focusables.iter().any(|f| f.1 == fid)
        {
            self.focused_ui_id = None;
        }

        let text_input_focused = self.focused_ui_id.is_some_and(|fid| {
            focusables.iter().any(|f| f.1 == fid && f.4)
        });

        if text_input_focused && self.input.is_key_just_pressed("escape") {
            self.focused_ui_id = None;
        }

        let tab_pressed = self.input.is_key_just_pressed("tab");
        let shift_down = self.input.is_key_down("shift");
        let focus_prev = (shift_down && tab_pressed)
            || self.input.is_key_just_pressed("gamepad_dpad_up")
            || (self.focused_ui_id.is_some()
                && !text_input_focused
                && self.input.is_key_just_pressed("up"));
        let focus_next = (!shift_down && tab_pressed)
            || self.input.is_key_just_pressed("gamepad_dpad_down")
            || (self.focused_ui_id.is_some()
                && !text_input_focused
                && self.input.is_key_just_pressed("down"));

        if !focusables.is_empty() && (focus_prev || focus_next) {
            let cur_idx = self
                .focused_ui_id
                .and_then(|fid| focusables.iter().position(|f| f.1 == fid));
            let next_idx = match (cur_idx, focus_prev) {
                (None, true) => focusables.len() - 1,
                (None, false) => 0,
                (Some(i), true) => (i + focusables.len() - 1) % focusables.len(),
                (Some(i), false) => (i + 1) % focusables.len(),
            };
            self.focused_ui_id = Some(focusables[next_idx].1);
        }

        if self.input.is_mouse_just_pressed("left") {
            let mut hit_any = false;
            for &(_, id, ref name, rect, _) in focusables.iter().rev() {
                if mx >= rect[0]
                    && mx <= rect[0] + rect[2]
                    && my >= rect[1]
                    && my <= rect[1] + rect[3]
                {
                    hit_any = true;
                    let Some(&ent) = self.id_to_entity.get(&id) else {
                        break;
                    };
                    if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(ent) {
                        match &mut ui.kind {
                            UiKind::Button { event, .. } => {
                                self.focused_ui_id = Some(id);
                                self.clicked_ui_buttons.insert(name.clone());
                                if !event.is_empty() {
                                    self.pending_events.push((event.clone(), name.clone()));
                                }
                            }
                            UiKind::Toggle { checked, event, .. } => {
                                *checked = !*checked;
                                self.focused_ui_id = Some(id);
                                self.clicked_ui_buttons.insert(name.clone());
                                if !event.is_empty() {
                                    self.pending_events
                                        .push((event.clone(), checked.to_string()));
                                }
                            }
                            UiKind::Slider {
                                value,
                                min,
                                max,
                                event,
                                ..
                            } => {
                                let lo = (*min).min(*max);
                                let hi = (*min).max(*max);
                                let t = ((mx - rect[0]) / rect[2].max(1.0)).clamp(0.0, 1.0);
                                *value = lo + (hi - lo) * t;
                                self.focused_ui_id = Some(id);
                                if !event.is_empty() {
                                    self.pending_events
                                        .push((event.clone(), format!("{value:.4}")));
                                }
                            }
                            UiKind::TextInput { .. } => {
                                self.focused_ui_id = Some(id);
                            }
                            _ => {}
                        }
                    }
                    break;
                }
            }
            if !hit_any {
                self.focused_ui_id = None;
            }
        } else if self.input.is_mouse_down("left")
            && let Some(fid) = self.focused_ui_id
            && let Some(&(_, _, _, rect, _)) = focusables.iter().find(|f| f.1 == fid)
            && let Some(&ent) = self.id_to_entity.get(&fid)
            && let Ok(mut ui) = self.ecs.get::<&mut UiElement>(ent)
            && let UiKind::Slider {
                value,
                min,
                max,
                event,
                ..
            } = &mut ui.kind
        {
            let lo = (*min).min(*max);
            let hi = (*min).max(*max);
            let t = ((mx - rect[0]) / rect[2].max(1.0)).clamp(0.0, 1.0);
            let next_v = lo + (hi - lo) * t;
            if (next_v - *value).abs() > 1e-5 {
                *value = next_v;
                if !event.is_empty() {
                    self.pending_events
                        .push((event.clone(), format!("{value:.4}")));
                }
            }
        }

        if let Some(fid) = self.focused_ui_id
            && let Some(&ent) = self.id_to_entity.get(&fid)
            && let Some(name) = focusables.iter().find(|f| f.1 == fid).map(|f| f.2.clone())
        {
            let activate = (!text_input_focused
                && (self.input.is_key_just_pressed("enter")
                    || self.input.is_key_just_pressed("space")))
                || self.input.is_key_just_pressed("gamepad_south");
            let step_left = self.input.is_key_just_pressed("left")
                || self.input.is_key_just_pressed("gamepad_dpad_left");
            let step_right = self.input.is_key_just_pressed("right")
                || self.input.is_key_just_pressed("gamepad_dpad_right");
            let typed: Vec<char> = self.input.typed_chars.clone();
            let bs = self.input.is_key_just_pressed("backspace");
            let enter = self.input.is_key_just_pressed("enter");

            if let Ok(mut ui) = self.ecs.get::<&mut UiElement>(ent) {
                match &mut ui.kind {
                    UiKind::Button { event, .. } => {
                        if activate {
                            self.clicked_ui_buttons.insert(name.clone());
                            if !event.is_empty() {
                                self.pending_events.push((event.clone(), name));
                            }
                        }
                    }
                    UiKind::Toggle { checked, event, .. } => {
                        if activate {
                            *checked = !*checked;
                            self.clicked_ui_buttons.insert(name);
                            if !event.is_empty() {
                                self.pending_events
                                    .push((event.clone(), checked.to_string()));
                            }
                        }
                    }
                    UiKind::Slider {
                        value,
                        min,
                        max,
                        event,
                        ..
                    } => {
                        let lo = (*min).min(*max);
                        let hi = (*min).max(*max);
                        let step = ((hi - lo) * 0.05).max(1e-4);
                        let mut changed = false;
                        if step_left {
                            *value = (*value - step).clamp(lo, hi);
                            changed = true;
                        }
                        if step_right {
                            *value = (*value + step).clamp(lo, hi);
                            changed = true;
                        }
                        if changed && !event.is_empty() {
                            self.pending_events
                                .push((event.clone(), format!("{value:.4}")));
                        }
                    }
                    UiKind::TextInput {
                        text,
                        event,
                        max_len,
                        ..
                    } => {
                        let limit = *max_len as usize;
                        for ch in typed {
                            if text.chars().count() < limit {
                                text.push(ch);
                            }
                        }
                        if bs {
                            text.pop();
                        }
                        if enter && !event.is_empty() {
                            self.pending_events.push((event.clone(), text.clone()));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn step_animation_players(&mut self, dt: f32) {
        let active_ids: Vec<u64> = self
            .ecs
            .query::<(&EntityMeta, &AnimationPlayer)>()
            .iter()
            .filter_map(|(m, p)| (p.playing && self.is_entity_active_in_hierarchy(m.id)).then_some(m.id))
            .collect();

        for id in active_ids {
            let Some(&ent) = self.id_to_entity.get(&id) else {
                continue;
            };
            let Some((clip_data, prev_time, speed, entity_name, blend_from)) = (|| {
                let player = self.ecs.get::<&AnimationPlayer>(ent).ok()?;
                let meta = self.ecs.get::<&EntityMeta>(ent).ok()?;
                let clip = player.clips.get(&player.current_clip)?.clone();
                let blend = player
                    .blend_from_clip
                    .as_ref()
                    .and_then(|name| player.clips.get(name).cloned())
                    .filter(|_| player.blend_duration > 0.001)
                    .map(|from_clip| {
                        (
                            from_clip,
                            player.blend_from_time,
                            player.blend_elapsed,
                            player.blend_duration,
                        )
                    });
                Some((clip, player.time, player.speed, meta.name.clone(), blend))
            })() else {
                continue;
            };

            let dur = clip_data.duration.max(0.0);
            let next_raw = prev_time + dt * speed;
            let (next_time, keep_playing, crossed_events) = if dur <= 0.0 {
                (0.0, clip_data.looping, Vec::new())
            } else if next_raw >= dur {
                let mut evs: Vec<(String, String)> = Vec::new();
                for ev in &clip_data.events {
                    if ev.time > prev_time && ev.time <= dur {
                        evs.push((
                            ev.name.clone(),
                            if ev.payload.is_empty() {
                                entity_name.clone()
                            } else {
                                ev.payload.clone()
                            },
                        ));
                    }
                }
                if clip_data.looping {
                    let wrapped = next_raw % dur;
                    for ev in &clip_data.events {
                        if ev.time >= 0.0 && ev.time <= wrapped {
                            evs.push((
                                ev.name.clone(),
                                if ev.payload.is_empty() {
                                    entity_name.clone()
                                } else {
                                    ev.payload.clone()
                                },
                            ));
                        }
                    }
                    (wrapped, true, evs)
                } else {
                    (dur, false, evs)
                }
            } else {
                let evs = clip_data
                    .events
                    .iter()
                    .filter(|ev| ev.time > prev_time && ev.time <= next_raw)
                    .map(|ev| {
                        (
                            ev.name.clone(),
                            if ev.payload.is_empty() {
                                entity_name.clone()
                            } else {
                                ev.payload.clone()
                            },
                        )
                    })
                    .collect();
                (next_raw, true, evs)
            };

            let blend_eval = blend_from.map(|(from_clip, from_time, elapsed, b_dur)| {
                let next_elapsed = elapsed + dt;
                let alpha = (next_elapsed / b_dur.max(1e-5)).clamp(0.0, 1.0);
                let f_dur = from_clip.duration.max(0.0);
                let f_raw = from_time + dt * speed;
                let next_from_time = if f_dur <= 0.0 {
                    0.0
                } else if f_raw >= f_dur {
                    if from_clip.looping {
                        f_raw % f_dur
                    } else {
                        f_dur
                    }
                } else {
                    f_raw.max(0.0)
                };
                (from_clip, next_from_time, next_elapsed, alpha)
            });

            if let Ok(mut player) = self.ecs.get::<&mut AnimationPlayer>(ent) {
                player.time = next_time;
                player.playing = keep_playing;
                if let Some((_, next_from_time, next_elapsed, alpha)) = &blend_eval {
                    if *alpha >= 1.0 {
                        player.blend_from_clip = None;
                        player.blend_from_time = 0.0;
                        player.blend_elapsed = 0.0;
                        player.blend_duration = 0.0;
                    } else {
                        player.blend_from_time = *next_from_time;
                        player.blend_elapsed = *next_elapsed;
                    }
                }
            }
            for ev in crossed_events {
                self.pending_events.push(ev);
            }
            for track in &clip_data.tracks {
                if let Some(mut val) = eval_anim_track(track, next_time) {
                    if let Some((ref from_clip, next_from_time, _, alpha)) = blend_eval
                        && alpha < 1.0
                        && let Some(from_track) =
                            from_clip.tracks.iter().find(|t| t.target == track.target)
                        && let Some(from_val) = eval_anim_track(from_track, next_from_time)
                    {
                        val = lerp_keyframe_value(from_val, val, alpha);
                    }
                    apply_anim_track_value(&mut self.ecs, ent, track.target, val);
                }
            }
        }
    }

    fn step_animations(&mut self, dt: f32) {
        let active_ids: Vec<u64> = self
            .ecs
            .query::<(&EntityMeta, &SpriteAnimation)>()
            .iter()
            .filter_map(|(m, _)| self.is_entity_active_in_hierarchy(m.id).then_some(m.id))
            .collect();
        for id in active_ids {
            let Some(&ent) = self.id_to_entity.get(&id) else {
                continue;
            };
            let Ok(mut sprite) = self.ecs.get::<&mut Sprite2D>(ent) else {
                continue;
            };
            let Ok(mut anim) = self.ecs.get::<&mut SpriteAnimation>(ent) else {
                continue;
            };
            if !anim.playing {
                continue;
            }
            let (start, end_raw, fps, looping) = anim.active_params();
            let end = end_raw.max(start);
            if sprite.frame < start || sprite.frame > end {
                sprite.frame = start;
            }
            if end == start || fps <= 0.0 {
                continue;
            }
            let frame_duration = 1.0 / fps;
            anim.timer += dt;
            while anim.timer >= frame_duration {
                anim.timer -= frame_duration;
                if sprite.frame < end {
                    sprite.frame += 1;
                } else if looping {
                    sprite.frame = start;
                } else {
                    anim.playing = false;
                    break;
                }
            }
        }
    }

    fn ensure_rigidbody_velocities(&mut self) {
        let missing: Vec<hecs::Entity> = self
            .ecs
            .query::<hecs::Entity>()
            .with::<&RigidBody2D>()
            .without::<&Velocity>()
            .iter()
            .collect();
        for ent in missing {
            let _ = self.ecs.insert_one(ent, Velocity::default());
        }
    }

    fn apply_rigidbody_forces(&mut self, dt: f32, fast_filter: Option<(&HashSet<u64>, bool)>) {
        let gravity = self.gravity;
        let active_ids: Vec<u64> = self
            .ecs
            .query::<(&EntityMeta, &RigidBody2D, &Velocity)>()
            .iter()
            .filter_map(|(m, _, _)| {
                if !self.is_entity_active_in_hierarchy(m.id) {
                    return None;
                }
                if let Some((fast_ids, include_fast)) = fast_filter {
                    if fast_ids.contains(&m.id) != include_fast {
                        return None;
                    }
                }
                Some(m.id)
            })
            .collect();
        for id in active_ids {
            let Some(&ent) = self.id_to_entity.get(&id) else {
                continue;
            };
            let Ok(rb) = self.ecs.get::<&RigidBody2D>(ent) else {
                continue;
            };
            let Ok(mut vel) = self.ecs.get::<&mut Velocity>(ent) else {
                continue;
            };
            vel.linear[0] += gravity[0] * rb.gravity_scale * dt;
            vel.linear[1] += gravity[1] * rb.gravity_scale * dt;
            if rb.drag > 0.0 {
                let damp = (1.0 - rb.drag * dt).max(0.0);
                vel.linear[0] *= damp;
                vel.linear[1] *= damp;
            }
            if rb.max_speed > 0.0 {
                let speed_sq = vel.linear[0] * vel.linear[0] + vel.linear[1] * vel.linear[1];
                if speed_sq > rb.max_speed * rb.max_speed {
                    let scale = rb.max_speed / speed_sq.sqrt();
                    vel.linear[0] *= scale;
                    vel.linear[1] *= scale;
                }
            }
        }
    }

    fn is_tilemap_cell_solid(&self, ent: hecs::Entity, col: i32, row: i32) -> bool {
        self.ecs
            .get::<&TileMap2D>(ent)
            .ok()
            .is_some_and(|tm| {
                tm.tiles
                    .get(&(col, row))
                    .is_some_and(|&tid| tm.is_tile_solid(tid))
            })
    }

    fn resolve_2d_collisions(
        &mut self,
        prev_world_pos: &HashMap<u64, [f32; 2]>,
        fast_filter: Option<(&HashSet<u64>, bool)>,
    ) {
        let mut bodies: Vec<ColliderBody> = Vec::new();
        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let rot_rad = wt.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let is_rotated = matches!(col.shape, ColliderShape2D::Box) && rot_rad.abs() > 1e-4;
            let ox = col.offset[0] * wt.scale[0];
            let oy = col.offset[1] * wt.scale[1];
            let world_offset = if rot_rad.abs() > 1e-4 {
                [ox * cos - oy * sin, ox * sin + oy * cos]
            } else {
                [ox, oy]
            };
            let scale_max = wt.scale[0].abs().max(wt.scale[1].abs());
            let radius = match col.shape {
                ColliderShape2D::Circle { radius } => (radius * scale_max).max(0.5),
                ColliderShape2D::Box => 0.0,
            };
            let (mass, friction) = self
                .id_to_entity
                .get(&meta.id)
                .and_then(|ent| self.ecs.get::<&RigidBody2D>(*ent).ok())
                .map(|rb| (rb.mass.max(0.01), rb.friction.max(0.0)))
                .unwrap_or((1.0, 0.0));
            bodies.push(ColliderBody {
                id: meta.id,
                pos: [wt.position[0], wt.position[1]],
                offset: world_offset,
                shape: col.shape,
                half_extents: [
                    col.half_extents[0] * wt.scale[0].abs(),
                    col.half_extents[1] * wt.scale[1].abs(),
                ],
                radius,
                cos,
                sin,
                is_rotated,
                is_static: col.is_static || col.is_kinematic,
                is_trigger: col.is_trigger,
                is_one_way: col.is_one_way,
                restitution: col.restitution,
                mass,
                friction,
                layer: col.layer,
                mask: col.mask,
            });
        }
        bodies.sort_by_key(|b| b.id);

        let mut tilemaps: Vec<TileMapMeta> = Vec::new();
        for (meta, tm) in self.ecs.query::<(&EntityMeta, &TileMap2D)>().iter() {
            if !tm.solid || tm.tiles.is_empty() || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let Some(&ent) = self.id_to_entity.get(&meta.id) else {
                continue;
            };
            let wt = self.world_transform(meta.id);
            let tw = tm.tile_size[0].abs() * wt.scale[0].abs();
            let th = tm.tile_size[1].abs() * wt.scale[1].abs();
            if tw <= 0.01 || th <= 0.01 {
                continue;
            }
            tilemaps.push(TileMapMeta {
                id: meta.id,
                ent,
                origin: [wt.position[0], wt.position[1]],
                tile_size: [tw, th],
            });
        }
        tilemaps.sort_by_key(|t| t.id);

        let len = bodies.len();
        if len > 1 {
            let mut sum_ext = 0.0f32;
            for b in &bodies {
                let he = b.aabb_half_extents();
                sum_ext += he[0].max(he[1]);
            }
            let cell_size = ((sum_ext / len as f32) * 2.5).clamp(32.0, 256.0);
            let inv_cell = 1.0 / cell_size;
            let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::with_capacity(len * 2);
            let mut large_bodies: Vec<usize> = Vec::new();
            for (idx, b) in bodies.iter().enumerate() {
                let c = b.center();
                let he = b.aabb_half_extents();
                let min_cx = ((c[0] - he[0]) * inv_cell).floor() as i32;
                let max_cx = ((c[0] + he[0]) * inv_cell).floor() as i32;
                let min_cy = ((c[1] - he[1]) * inv_cell).floor() as i32;
                let max_cy = ((c[1] + he[1]) * inv_cell).floor() as i32;
                let span_x = (max_cx - min_cx).saturating_add(1) as i64;
                let span_y = (max_cy - min_cy).saturating_add(1) as i64;
                if span_x * span_y > 64 {
                    large_bodies.push(idx);
                    continue;
                }
                for cx in min_cx..=max_cx {
                    for cy in min_cy..=max_cy {
                        grid.entry((cx, cy)).or_default().push(idx);
                    }
                }
            }

            let mut pairs: Vec<(usize, usize)> = Vec::with_capacity(len * 2);
            for bucket in grid.values() {
                if bucket.len() < 2 {
                    continue;
                }
                for a_idx in 0..bucket.len() {
                    for b_idx in (a_idx + 1)..bucket.len() {
                        let ia = bucket[a_idx];
                        let ib = bucket[b_idx];
                        if ia != ib {
                            pairs.push((ia.min(ib), ia.max(ib)));
                        }
                    }
                }
            }
            for &li in &large_bodies {
                for other in 0..len {
                    if other != li {
                        pairs.push((li.min(other), li.max(other)));
                    }
                }
            }
            pairs.sort_unstable();
            pairs.dedup();

            for (i, j) in pairs {
                if let Some((fast_ids, include_fast)) = fast_filter {
                    let any_fast =
                        fast_ids.contains(&bodies[i].id) || fast_ids.contains(&bodies[j].id);
                    if any_fast != include_fast {
                        continue;
                    }
                }
                let layer_ok = (bodies[i].layer & bodies[j].mask) != 0
                    && (bodies[j].layer & bodies[i].mask) != 0;
                if !layer_ok {
                    continue;
                }
                let either_trigger = bodies[i].is_trigger || bodies[j].is_trigger;
                if bodies[i].is_static && bodies[j].is_static && !either_trigger {
                    continue;
                }

                let ca = bodies[i].center();
                let cb = bodies[j].center();
                let Some((normal, depth)) = collide_bodies(&bodies[i], &bodies[j]) else {
                    continue;
                };

                let id_a = bodies[i].id;
                let id_b = bodies[j].id;

                if either_trigger {
                    self.trigger_events.push(TriggerEvent {
                        entity_a: id_a,
                        entity_b: id_b,
                    });
                    continue;
                }

                let a_static = bodies[i].is_static;
                let b_static = bodies[j].is_static;
                let dy = ca[1] - cb[1];
                let a_he = bodies[i].aabb_half_extents();
                let b_he = bodies[j].aabb_half_extents();
                if a_static && bodies[i].is_one_way && !b_static {
                    if crate::controllers::is_entity_dropping_through_one_way(self, id_b) {
                        continue;
                    }
                    let plat_top = ca[1] + a_he[1];
                    let prev_y = prev_world_pos
                        .get(&id_b)
                        .map(|p| p[1])
                        .unwrap_or(bodies[j].pos[1]);
                    let dyn_prev_bottom = prev_y + bodies[j].offset[1] - b_he[1];
                    let dyn_vy = self.entity_linear_vy(id_b);
                    if normal[1] > -0.5 || dy >= 0.0 || dyn_vy > 0.0 || dyn_prev_bottom < plat_top - 4.0 {
                        continue;
                    }
                } else if b_static && bodies[j].is_one_way && !a_static {
                    if crate::controllers::is_entity_dropping_through_one_way(self, id_a) {
                        continue;
                    }
                    let plat_top = cb[1] + b_he[1];
                    let prev_y = prev_world_pos
                        .get(&id_a)
                        .map(|p| p[1])
                        .unwrap_or(bodies[i].pos[1]);
                    let dyn_prev_bottom = prev_y + bodies[i].offset[1] - a_he[1];
                    let dyn_vy = self.entity_linear_vy(id_a);
                    if normal[1] < 0.5 || dy < 0.0 || dyn_vy > 0.0 || dyn_prev_bottom < plat_top - 4.0 {
                        continue;
                    }
                }

                let rest = bodies[i].restitution.max(bodies[j].restitution);
                let fric = bodies[i].friction.max(bodies[j].friction);

                if !a_static && b_static {
                    let shift = [normal[0] * depth, normal[1] * depth];
                    bodies[i].pos[0] += shift[0];
                    bodies[i].pos[1] += shift[1];
                    self.apply_separation_and_bounce(
                        id_a,
                        shift,
                        normal,
                        rest,
                        fric,
                    );
                } else if a_static && !b_static {
                    let inv_n = [-normal[0], -normal[1]];
                    let shift = [inv_n[0] * depth, inv_n[1] * depth];
                    bodies[j].pos[0] += shift[0];
                    bodies[j].pos[1] += shift[1];
                    self.apply_separation_and_bounce(
                        id_b,
                        shift,
                        inv_n,
                        rest,
                        fric,
                    );
                } else if !a_static && !b_static {
                    let inv_a = 1.0 / bodies[i].mass.max(0.01);
                    let inv_b = 1.0 / bodies[j].mass.max(0.01);
                    let inv_sum = (inv_a + inv_b).max(1e-5);
                    let wa = inv_a / inv_sum;
                    let wb = inv_b / inv_sum;
                    let shift_a = [normal[0] * depth * wa, normal[1] * depth * wa];
                    let shift_b = [-normal[0] * depth * wb, -normal[1] * depth * wb];
                    bodies[i].pos[0] += shift_a[0];
                    bodies[i].pos[1] += shift_a[1];
                    bodies[j].pos[0] += shift_b[0];
                    bodies[j].pos[1] += shift_b[1];
                    self.apply_world_delta_2d(id_a, shift_a);
                    self.apply_world_delta_2d(id_b, shift_b);
                    self.resolve_dynamic_pair_velocity(id_a, id_b, normal, rest, fric, inv_a, inv_b);
                }

                self.collision_events.push(CollisionEvent {
                    entity_a: id_a,
                    entity_b: id_b,
                    normal,
                    depth,
                });
            }
        }

        for body in &mut bodies {
            if body.is_static || body.is_trigger {
                continue;
            }
            if let Some((fast_ids, include_fast)) = fast_filter {
                if fast_ids.contains(&body.id) != include_fast {
                    continue;
                }
            }
            let body_he = body.aabb_half_extents();
            for tm in &tilemaps {
                let tw = tm.tile_size[0];
                let th = tm.tile_size[1];
                let hw = tw * 0.5;
                let hh = th * 0.5;
                let center = body.center();
                let min_col =
                    ((center[0] - body_he[0] - tm.origin[0]) / tw).floor() as i32 - 1;
                let max_col =
                    ((center[0] + body_he[0] - tm.origin[0]) / tw).floor() as i32 + 1;
                let min_row =
                    ((center[1] - body_he[1] - tm.origin[1]) / th).floor() as i32 - 1;
                let max_row =
                    ((center[1] + body_he[1] - tm.origin[1]) / th).floor() as i32 + 1;

                let mut candidates: Vec<(f32, i32, i32, [f32; 2])> = Vec::new();
                for col in min_col..=max_col {
                    for row in min_row..=max_row {
                        if !self.is_tilemap_cell_solid(tm.ent, col, row) {
                            continue;
                        }
                        let tx = tm.origin[0] + (col as f32 + 0.5) * tw;
                        let ty = tm.origin[1] + (row as f32 + 0.5) * th;
                        let dx = center[0] - tx;
                        let dy = center[1] - ty;
                        if dx.abs() < body_he[0] + hw && dy.abs() < body_he[1] + hh {
                            candidates.push((dx * dx + dy * dy, col, row, [tx, ty]));
                        }
                    }
                }
                candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

                for (_, col, row, [tx, ty]) in candidates {
                    let cb = body.center();
                    let (normal, depth) = match body.shape {
                        ColliderShape2D::Box if body.is_rotated => {
                            let Some((n, d)) = collide_obb_obb(
                                cb,
                                body.half_extents,
                                body.cos,
                                body.sin,
                                [tx, ty],
                                [hw, hh],
                                1.0,
                                0.0,
                            ) else {
                                continue;
                            };
                            if n[0].abs() > 0.9
                                && ((n[0] > 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col + 1, row))
                                    || (n[0] < 0.0
                                        && self.is_tilemap_cell_solid(tm.ent, col - 1, row)))
                            {
                                continue;
                            }
                            if n[1].abs() > 0.9
                                && ((n[1] > 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col, row + 1))
                                    || (n[1] < 0.0
                                        && self.is_tilemap_cell_solid(tm.ent, col, row - 1)))
                            {
                                continue;
                            }
                            (n, d)
                        }
                        ColliderShape2D::Box => {
                            let dx = cb[0] - tx;
                            let dy = cb[1] - ty;
                            let px = (body.half_extents[0] + hw) - dx.abs();
                            let py = (body.half_extents[1] + hh) - dy.abs();
                            if px <= 0.0 || py <= 0.0 {
                                continue;
                            }
                            let horiz_blocked = (dx >= 0.0
                                && self.is_tilemap_cell_solid(tm.ent, col + 1, row))
                                || (dx < 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col - 1, row));
                            let vert_blocked = (dy >= 0.0
                                && self.is_tilemap_cell_solid(tm.ent, col, row + 1))
                                || (dy < 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col, row - 1));
                            if horiz_blocked && vert_blocked {
                                continue;
                            }
                            let use_horiz = if px < py {
                                !horiz_blocked || vert_blocked
                            } else {
                                vert_blocked && !horiz_blocked
                            };
                            if use_horiz {
                                ([if dx >= 0.0 { 1.0 } else { -1.0 }, 0.0], px)
                            } else {
                                ([0.0, if dy >= 0.0 { 1.0 } else { -1.0 }], py)
                            }
                        }
                        ColliderShape2D::Circle { .. } => {
                            let Some((n, d)) =
                                collide_circle_box(cb, body.radius, [tx, ty], [hw, hh])
                            else {
                                continue;
                            };
                            if n[0].abs() > 0.9
                                && ((n[0] > 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col + 1, row))
                                    || (n[0] < 0.0
                                        && self.is_tilemap_cell_solid(tm.ent, col - 1, row)))
                            {
                                continue;
                            }
                            if n[1].abs() > 0.9
                                && ((n[1] > 0.0
                                    && self.is_tilemap_cell_solid(tm.ent, col, row + 1))
                                    || (n[1] < 0.0
                                        && self.is_tilemap_cell_solid(tm.ent, col, row - 1)))
                            {
                                continue;
                            }
                            (n, d)
                        }
                    };
                    let shift = [normal[0] * depth, normal[1] * depth];
                    body.pos[0] += shift[0];
                    body.pos[1] += shift[1];
                    self.apply_separation_and_bounce(
                        body.id,
                        shift,
                        normal,
                        body.restitution,
                        body.friction,
                    );
                    self.collision_events.push(CollisionEvent {
                        entity_a: body.id,
                        entity_b: tm.id,
                        normal,
                        depth,
                    });
                }
            }
        }
    }

    fn finalize_collision_enter_exit(&mut self) {

        let mut curr_cols = BTreeSet::new();
        let mut seen_enter_cols = BTreeSet::new();
        for ev in &self.collision_events {
            let pair = (ev.entity_a.min(ev.entity_b), ev.entity_a.max(ev.entity_b));
            curr_cols.insert(pair);
            if !self.prev_collisions.contains(&pair) && seen_enter_cols.insert(pair) {
                self.collision_enter_events.push(*ev);
            }
        }
        for &pair in &self.prev_collisions {
            if !curr_cols.contains(&pair) {
                self.collision_exit_events.push(pair);
            }
        }
        self.prev_collisions = curr_cols;

        let mut curr_trigs = BTreeSet::new();
        let mut seen_enter_trigs = BTreeSet::new();
        for ev in &self.trigger_events {
            let pair = (ev.entity_a.min(ev.entity_b), ev.entity_a.max(ev.entity_b));
            curr_trigs.insert(pair);
            if !self.prev_triggers.contains(&pair) && seen_enter_trigs.insert(pair) {
                self.trigger_enter_events.push(*ev);
            }
        }
        for &pair in &self.prev_triggers {
            if !curr_trigs.contains(&pair) {
                self.trigger_exit_events.push(pair);
            }
        }
        self.prev_triggers = curr_trigs;
    }

    fn entity_linear_vy(&self, id: u64) -> f32 {
        self.id_to_entity
            .get(&id)
            .and_then(|ent| self.ecs.get::<&Velocity>(*ent).ok())
            .map(|v| v.linear[1])
            .unwrap_or(0.0)
    }

    fn apply_world_delta_2d(&mut self, id: u64, delta: [f32; 2]) {
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return;
        };
        let parent_id = self
            .ecs
            .get::<&EntityMeta>(entity)
            .ok()
            .and_then(|m| m.parent)
            .filter(|pid| self.id_to_entity.contains_key(pid));
        let local_delta = if let Some(pid) = parent_id {
            let inv = self.world_matrix(pid).inverse();
            let v = inv.transform_vector3(Vec3::new(delta[0], delta[1], 0.0));
            [v.x, v.y]
        } else {
            delta
        };
        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(entity) {
            tr.position[0] += local_delta[0];
            tr.position[1] += local_delta[1];
        }
    }

    fn apply_separation_and_bounce(
        &mut self,
        id: u64,
        delta: [f32; 2],
        normal: [f32; 2],
        restitution: f32,
        friction: f32,
    ) {
        self.apply_world_delta_2d(id, delta);
        let Some(&entity) = self.id_to_entity.get(&id) else {
            return;
        };
        if let Ok(mut vel) = self.ecs.get::<&mut Velocity>(entity) {
            let vn = vel.linear[0] * normal[0] + vel.linear[1] * normal[1];
            if vn < 0.0 {
                let impulse = -(1.0 + restitution) * vn;
                vel.linear[0] += normal[0] * impulse;
                vel.linear[1] += normal[1] * impulse;
                if friction > 0.0 {
                    let tx = -normal[1];
                    let ty = normal[0];
                    let vt = vel.linear[0] * tx + vel.linear[1] * ty;
                    let jt_max = friction * impulse;
                    let jt = (-vt).clamp(-jt_max, jt_max);
                    vel.linear[0] += tx * jt;
                    vel.linear[1] += ty * jt;
                }
            }
        }
        if normal[1] > 0.5 {
            if let Ok(mut rb) = self.ecs.get::<&mut RigidBody2D>(entity) {
                rb.is_grounded = true;
            }
        }
    }

    fn carry_moving_platform_riders(&mut self, pre_step_pos: &HashMap<u64, [f32; 2]>) {
        let mut carried = HashSet::new();
        let events = self.collision_events.clone();
        for ev in events {
            let Some(&ent_a) = self.id_to_entity.get(&ev.entity_a) else {
                continue;
            };
            let Some(&ent_b) = self.id_to_entity.get(&ev.entity_b) else {
                continue;
            };
            let Ok(col_a) = self.ecs.get::<&Collider2D>(ent_a).map(|c| *c) else {
                continue;
            };
            let Ok(col_b) = self.ecs.get::<&Collider2D>(ent_b).map(|c| *c) else {
                continue;
            };
            let a_plat = col_a.is_static || col_a.is_kinematic;
            let b_plat = col_b.is_static || col_b.is_kinematic;
            let (rider_id, plat_id) = if !a_plat && !col_a.is_trigger && b_plat && !col_b.is_trigger && ev.normal[1] > 0.5 {
                (ev.entity_a, ev.entity_b)
            } else if !b_plat && !col_b.is_trigger && a_plat && !col_a.is_trigger && ev.normal[1] < -0.5 {
                (ev.entity_b, ev.entity_a)
            } else {
                continue;
            };
            if carried.contains(&rider_id) {
                continue;
            }
            let Some(prev) = self
                .prev_collider2d_pos
                .get(&plat_id)
                .copied()
                .or_else(|| pre_step_pos.get(&plat_id).copied())
            else {
                continue;
            };
            let curr_wt = self.world_transform(plat_id);
            let dx = curr_wt.position[0] - prev[0];
            let dy = curr_wt.position[1] - prev[1];
            if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                self.apply_world_delta_2d(rider_id, [dx, dy]);
                carried.insert(rider_id);
            }
        }

        let mut down_plats: Vec<(u64, [f32; 2], [f32; 2], f32, u32, u32)> = Vec::new();
        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if !(col.is_static || col.is_kinematic) || col.is_trigger || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let Some(prev) = self
                .prev_collider2d_pos
                .get(&meta.id)
                .copied()
                .or_else(|| pre_step_pos.get(&meta.id).copied())
            else {
                continue;
            };
            let curr_wt = self.world_transform(meta.id);
            let dx = curr_wt.position[0] - prev[0];
            let dy = curr_wt.position[1] - prev[1];
            if dy < -1e-4 {
                let hw = match col.shape {
                    ColliderShape2D::Box => col.half_extents[0] * curr_wt.scale[0].abs(),
                    ColliderShape2D::Circle { radius } => {
                        radius * curr_wt.scale[0].abs().max(curr_wt.scale[1].abs())
                    }
                };
                let hh = match col.shape {
                    ColliderShape2D::Box => col.half_extents[1] * curr_wt.scale[1].abs(),
                    ColliderShape2D::Circle { radius } => {
                        radius * curr_wt.scale[0].abs().max(curr_wt.scale[1].abs())
                    }
                };
                let prev_cx = prev[0] + col.offset[0] * curr_wt.scale[0];
                let prev_top = prev[1] + col.offset[1] * curr_wt.scale[1] + hh;
                down_plats.push((meta.id, [dx, dy], [prev_cx, prev_top], hw, col.layer, col.mask));
            }
        }
        if !down_plats.is_empty() {
            let mut candidates: Vec<(u64, [f32; 2])> = Vec::new();
            for (meta, col, rb, vel) in self
                .ecs
                .query::<(&EntityMeta, &Collider2D, &RigidBody2D, &Velocity)>()
                .iter()
            {
                if col.is_static
                    || col.is_kinematic
                    || col.is_trigger
                    || carried.contains(&meta.id)
                    || vel.linear[1] > 1.0
                    || !self.is_entity_active_in_hierarchy(meta.id)
                {
                    continue;
                }
                let _ = rb;
                let wt = self.world_transform(meta.id);
                let (rhw, rhh) = match col.shape {
                    ColliderShape2D::Box => (
                        col.half_extents[0] * wt.scale[0].abs(),
                        col.half_extents[1] * wt.scale[1].abs(),
                    ),
                    ColliderShape2D::Circle { radius } => {
                        let r = radius * wt.scale[0].abs().max(wt.scale[1].abs());
                        (r, r)
                    }
                };
                let rcx = wt.position[0] + col.offset[0] * wt.scale[0];
                let r_bot = wt.position[1] + col.offset[1] * wt.scale[1] - rhh;
                for &(_, delta, [pcx, prev_top], phw, p_layer, p_mask) in &down_plats {
                    if (col.layer & p_mask) == 0 || (p_layer & col.mask) == 0 {
                        continue;
                    }
                    let gap = r_bot - prev_top;
                    if (rcx - pcx).abs() < phw + rhw && (-4.0..=2.5).contains(&gap) {
                        candidates.push((meta.id, delta));
                        break;
                    }
                }
            }
            for (rider_id, delta) in candidates {
                self.apply_world_delta_2d(rider_id, delta);
                if let Some(&ent) = self.id_to_entity.get(&rider_id)
                    && let Ok(mut rb) = self.ecs.get::<&mut RigidBody2D>(ent)
                {
                    rb.is_grounded = true;
                }
                carried.insert(rider_id);
            }
        }
    }

    fn step_camera_2d(&mut self, dt: f32) {
        let cam_info = self
            .ecs
            .query::<(&EntityMeta, &Camera)>()
            .iter()
            .find_map(|(meta, cam)| {
                (cam.active && self.is_entity_active_in_hierarchy(meta.id)).then(|| {
                    (
                        meta.id,
                        cam.mode,
                        cam.follow_target.clone(),
                        cam.follow_smooth,
                        cam.bounds_min,
                        cam.bounds_max,
                    )
                })
            });

        if let Some((cam_id, CameraMode::Ortho2D { .. }, follow_target, smooth, bmin, bmax)) =
            cam_info
        {
            if let Some(target_name) = follow_target.as_deref().filter(|s| !s.trim().is_empty()) {
                if let Some(target_id) = self.find_id_by_name(target_name) {
                    let target_wt = self.world_transform(target_id);
                    if let Some(&cam_ent) = self.id_to_entity.get(&cam_id) {
                        if let Ok(mut tr) = self.ecs.get::<&mut Transform>(cam_ent) {
                            let alpha = if smooth <= 0.0 {
                                1.0
                            } else {
                                (1.0 - (-smooth * dt).exp()).clamp(0.0, 1.0)
                            };
                            let mut nx =
                                tr.position[0] + (target_wt.position[0] - tr.position[0]) * alpha;
                            let mut ny =
                                tr.position[1] + (target_wt.position[1] - tr.position[1]) * alpha;
                            if let Some(min_b) = bmin {
                                nx = nx.max(min_b[0]);
                                ny = ny.max(min_b[1]);
                            }
                            if let Some(max_b) = bmax {
                                nx = nx.min(max_b[0]);
                                ny = ny.min(max_b[1]);
                            }
                            tr.position[0] = nx;
                            tr.position[1] = ny;
                        }
                    }
                }
            }
        }

        if self.camera_shake_time > 0.0 {
            self.camera_shake_time = (self.camera_shake_time - dt).max(0.0);
            if self.camera_shake_time > 0.0 {
                let frac =
                    (self.camera_shake_time / self.camera_shake_duration.max(0.001)).clamp(0.0, 1.0);
                let mag = self.camera_shake_intensity * frac;
                let ox = self.rand_range(-1.0, 1.0) as f32 * mag;
                let oy = self.rand_range(-1.0, 1.0) as f32 * mag;
                self.camera_shake_offset = [ox, oy];
            } else {
                self.camera_shake_intensity = 0.0;
                self.camera_shake_duration = 0.0;
                self.camera_shake_offset = [0.0, 0.0];
            }
        } else {
            self.camera_shake_offset = [0.0, 0.0];
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_dynamic_pair_velocity(
        &mut self,
        id_a: u64,
        id_b: u64,
        normal: [f32; 2],
        restitution: f32,
        friction: f32,
        inv_a: f32,
        inv_b: f32,
    ) {
        let Some(&ent_a) = self.id_to_entity.get(&id_a) else {
            return;
        };
        let Some(&ent_b) = self.id_to_entity.get(&id_b) else {
            return;
        };
        let va = self
            .ecs
            .get::<&Velocity>(ent_a)
            .map(|v| [v.linear[0], v.linear[1]])
            .unwrap_or([0.0, 0.0]);
        let vb = self
            .ecs
            .get::<&Velocity>(ent_b)
            .map(|v| [v.linear[0], v.linear[1]])
            .unwrap_or([0.0, 0.0]);

        let inv_sum = (inv_a + inv_b).max(1e-5);
        let rel_vn = (va[0] - vb[0]) * normal[0] + (va[1] - vb[1]) * normal[1];
        if rel_vn < 0.0 {
            let j = -(1.0 + restitution) * rel_vn / inv_sum;
            let mut next_va = [va[0] + normal[0] * j * inv_a, va[1] + normal[1] * j * inv_a];
            let mut next_vb = [vb[0] - normal[0] * j * inv_b, vb[1] - normal[1] * j * inv_b];
            if friction > 0.0 {
                let tx = -normal[1];
                let ty = normal[0];
                let rel_vt = (next_va[0] - next_vb[0]) * tx + (next_va[1] - next_vb[1]) * ty;
                let jt_max = friction * j;
                let jt = (-rel_vt / inv_sum).clamp(-jt_max, jt_max);
                next_va[0] += tx * jt * inv_a;
                next_va[1] += ty * jt * inv_a;
                next_vb[0] -= tx * jt * inv_b;
                next_vb[1] -= ty * jt * inv_b;
            }
            if let Ok(mut v_a) = self.ecs.get::<&mut Velocity>(ent_a) {
                v_a.linear[0] = next_va[0];
                v_a.linear[1] = next_va[1];
            }
            if let Ok(mut v_b) = self.ecs.get::<&mut Velocity>(ent_b) {
                v_b.linear[0] = next_vb[0];
                v_b.linear[1] = next_vb[1];
            }
        }

        if normal[1] > 0.5 {
            if let Ok(mut rb_a) = self.ecs.get::<&mut RigidBody2D>(ent_a) {
                rb_a.is_grounded = true;
            }
        } else if normal[1] < -0.5 {
            if let Ok(mut rb_b) = self.ecs.get::<&mut RigidBody2D>(ent_b) {
                rb_b.is_grounded = true;
            }
        }
    }

    pub fn raycast_2d(
        &self,
        origin: [f32; 2],
        dir: [f32; 2],
        max_dist: f32,
        mask: u32,
        ignore_id: Option<u64>,
        include_triggers: bool,
    ) -> Option<RaycastHit2D> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
        if len < 1e-6 || max_dist <= 0.0 {
            return None;
        }
        let d = [dir[0] / len, dir[1] / len];
        let mut best: Option<RaycastHit2D> = None;
        let mut best_dist = max_dist;

        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if Some(meta.id) == ignore_id || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if !include_triggers && col.is_trigger {
                continue;
            }
            if (col.layer & mask) == 0 {
                continue;
            }

            let tr = self.world_transform(meta.id);
            let rot_rad = tr.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let ox = col.offset[0] * tr.scale[0];
            let oy = col.offset[1] * tr.scale[1];
            let cx = tr.position[0] + if rot_rad.abs() > 1e-4 { ox * cos - oy * sin } else { ox };
            let cy = tr.position[1] + if rot_rad.abs() > 1e-4 { ox * sin + oy * cos } else { oy };
            let hit = match col.shape {
                ColliderShape2D::Box => {
                    let hx = col.half_extents[0] * tr.scale[0].abs();
                    let hy = col.half_extents[1] * tr.scale[1].abs();
                    if rot_rad.abs() > 1e-4 {
                        intersect_ray_obb_2d(origin, d, [cx, cy], [hx, hy], cos, sin, best_dist)
                    } else {
                        intersect_ray_aabb_2d(
                            origin,
                            d,
                            [cx - hx, cy - hy],
                            [cx + hx, cy + hy],
                            best_dist,
                        )
                    }
                }
                ColliderShape2D::Circle { radius } => {
                    let r = (radius * tr.scale[0].abs().max(tr.scale[1].abs())).max(0.5);
                    intersect_ray_circle_2d(origin, d, [cx, cy], r, best_dist)
                }
            };

            if let Some((t, normal)) = hit {
                best_dist = t;
                best = Some(RaycastHit2D {
                    entity_id: meta.id,
                    entity_name: meta.name.clone(),
                    entity_tag: meta.tag.clone(),
                    point: [origin[0] + d[0] * t, origin[1] + d[1] * t],
                    normal,
                    distance: t,
                });
            }
        }

        for (meta, tm) in self.ecs.query::<(&EntityMeta, &TileMap2D)>().iter() {
            if !tm.solid
                || Some(meta.id) == ignore_id
                || !self.is_entity_active_in_hierarchy(meta.id)
            {
                continue;
            }
            let tr = self.world_transform(meta.id);
            let tw = tm.tile_size[0].abs() * tr.scale[0].abs();
            let th = tm.tile_size[1].abs() * tr.scale[1].abs();
            if tw <= 0.01 || th <= 0.01 {
                continue;
            }
            if let Some((t, normal)) = raycast_tilemap_dda(
                origin,
                d,
                best_dist,
                [tr.position[0], tr.position[1]],
                [tw, th],
                &tm.tiles,
                tm.solid,
                &tm.solid_tiles,
            ) {
                best_dist = t;
                best = Some(RaycastHit2D {
                    entity_id: meta.id,
                    entity_name: meta.name.clone(),
                    entity_tag: meta.tag.clone(),
                    point: [origin[0] + d[0] * t, origin[1] + d[1] * t],
                    normal,
                    distance: t,
                });
            }
        }

        best
    }

    /// Picks the topmost 2D entity at `world_xy` (active sprites sorted by `(layer, z, id)` win over colliders).
    ///
    /// INVARIANT: `Sprite2D.pivot` bounds math must match `flopr_render::batch2d::push_sprite_quad`.
    pub fn pick_entity_2d(&self, world_xy: [f32; 2]) -> Option<u64> {
        let p = Vec3::new(world_xy[0], world_xy[1], 0.0);
        let mut sprite_hits: Vec<(i32, f32, u64)> = Vec::new();
        for (meta, sp) in self.ecs.query::<(&EntityMeta, &Sprite2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let mut tr_2d = self.world_transform(meta.id);
            let wz = tr_2d.position[2];
            tr_2d.position[2] = 0.0;
            let inv = tr_2d.matrix().inverse();
            let local = inv.transform_point3(p);
            let min_x = -sp.size[0] * sp.pivot[0];
            let max_x = sp.size[0] * (1.0 - sp.pivot[0]);
            let min_y = -sp.size[1] * sp.pivot[1];
            let max_y = sp.size[1] * (1.0 - sp.pivot[1]);
            if local.x >= min_x && local.x <= max_x && local.y >= min_y && local.y <= max_y {
                sprite_hits.push((sp.layer, wz, meta.id));
            }
        }
        if !sprite_hits.is_empty() {
            sprite_hits.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
                    .then_with(|| b.2.cmp(&a.2))
            });
            return Some(sprite_hits[0].2);
        }

        let mut col_hits: Vec<(f32, u64)> = Vec::new();
        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let tr = self.world_transform(meta.id);
            let rot_rad = tr.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let ox = col.offset[0] * tr.scale[0];
            let oy = col.offset[1] * tr.scale[1];
            let cx = tr.position[0] + if rot_rad.abs() > 1e-4 { ox * cos - oy * sin } else { ox };
            let cy = tr.position[1] + if rot_rad.abs() > 1e-4 { ox * sin + oy * cos } else { oy };
            let hit = match col.shape {
                ColliderShape2D::Box => {
                    let hx = col.half_extents[0] * tr.scale[0].abs();
                    let hy = col.half_extents[1] * tr.scale[1].abs();
                    let dx = world_xy[0] - cx;
                    let dy = world_xy[1] - cy;
                    if rot_rad.abs() > 1e-4 {
                        let lx = dx * cos + dy * sin;
                        let ly = -dx * sin + dy * cos;
                        lx.abs() <= hx && ly.abs() <= hy
                    } else {
                        dx.abs() <= hx && dy.abs() <= hy
                    }
                }
                ColliderShape2D::Circle { radius } => {
                    let r = (radius * tr.scale[0].abs().max(tr.scale[1].abs())).max(0.5);
                    let dx = world_xy[0] - cx;
                    let dy = world_xy[1] - cy;
                    dx * dx + dy * dy <= r * r
                }
            };
            if hit {
                col_hits.push((tr.position[2], meta.id));
            }
        }
        if !col_hits.is_empty() {
            col_hits.sort_by(|a, b| {
                b.0.partial_cmp(&a.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.1.cmp(&a.1))
            });
            return Some(col_hits[0].1);
        }

        let mut tm_hits: Vec<(i32, u64)> = Vec::new();
        for (meta, tm) in self.ecs.query::<(&EntityMeta, &TileMap2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let tr = self.world_transform(meta.id);
            let tw = tm.tile_size[0].abs() * tr.scale[0].abs();
            let th = tm.tile_size[1].abs() * tr.scale[1].abs();
            if tw <= 0.01 || th <= 0.01 {
                continue;
            }
            let col = ((world_xy[0] - tr.position[0]) / tw).floor() as i32;
            let row = ((world_xy[1] - tr.position[1]) / th).floor() as i32;
            if tm.tiles.contains_key(&(col, row)) {
                tm_hits.push((tm.layer, meta.id));
            }
        }
        if !tm_hits.is_empty() {
            tm_hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            return Some(tm_hits[0].1);
        }
        None
    }

    pub fn pick_entities_in_rect_2d(&self, a: [f32; 2], b: [f32; 2]) -> Vec<u64> {
        let min_x = a[0].min(b[0]);
        let max_x = a[0].max(b[0]);
        let min_y = a[1].min(b[1]);
        let max_y = a[1].max(b[1]);
        let mut out = Vec::new();
        for (meta, sp, col, ui) in self
            .ecs
            .query::<(
                &EntityMeta,
                Option<&Sprite2D>,
                Option<&Collider2D>,
                Option<&UiElement>,
            )>()
            .iter()
        {
            if ui.is_some() || !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let (cx, cy, hx, hy) = if let Some(s) = sp {
                (
                    wt.position[0] + (0.5 - s.pivot[0]) * s.size[0] * wt.scale[0],
                    wt.position[1] + (0.5 - s.pivot[1]) * s.size[1] * wt.scale[1],
                    (s.size[0] * 0.5 * wt.scale[0].abs()).max(1.0),
                    (s.size[1] * 0.5 * wt.scale[1].abs()).max(1.0),
                )
            } else if let Some(c) = col {
                let (hx, hy) = match c.shape {
                    ColliderShape2D::Box => (
                        c.half_extents[0] * wt.scale[0].abs(),
                        c.half_extents[1] * wt.scale[1].abs(),
                    ),
                    ColliderShape2D::Circle { radius } => {
                        let r = (radius * wt.scale[0].abs().max(wt.scale[1].abs())).max(0.5);
                        (r, r)
                    }
                };
                (
                    wt.position[0] + c.offset[0] * wt.scale[0],
                    wt.position[1] + c.offset[1] * wt.scale[1],
                    hx,
                    hy,
                )
            } else {
                (wt.position[0], wt.position[1], 4.0, 4.0)
            };
            if cx + hx >= min_x && cx - hx <= max_x && cy + hy >= min_y && cy - hy <= max_y {
                out.push(meta.id);
            }
        }
        out.sort_unstable();
        out
    }

    /// Converts viewport pixel coordinates to 2D world coordinates.
    ///
    /// INVARIANT: `Expand`/`Fit`/`Cover` aspect math and `vp` rect must match `flopr_render::ortho2d_half_extents`
    /// and `flopr_render::compute_camera` so editor and script picking align with rendered frames.
    pub fn screen_to_world_2d(
        &self,
        viewport_px: [f32; 2],
        viewport_size: [u32; 2],
        cam_override: Option<([f32; 2], f32)>,
    ) -> [f32; 2] {
        let w = viewport_size[0].max(1) as f32;
        let h = viewport_size[1].max(1) as f32;
        if let Some((c, z)) = cam_override {
            let zoom = z.max(0.05);
            let half_h = (h * 0.5) / zoom;
            let half_w = half_h * (w / h);
            let ndc_x = (viewport_px[0] / w) * 2.0 - 1.0;
            let ndc_y = 1.0 - (viewport_px[1] / h) * 2.0;
            return [c[0] + ndc_x * half_w, c[1] + ndc_y * half_h];
        }
        if let Some((tr, cam)) = self.active_camera() {
            if let CameraMode::Ortho2D { zoom } = cam.mode {
                let z = zoom.max(0.05);
                let vp = self.compute_camera_viewport_rect(w, h);
                let vp_w = vp[2].max(1.0);
                let vp_h = vp[3].max(1.0);
                let vp_aspect = vp_w / vp_h;
                let base_h = cam.virtual_height.filter(|&vh| vh > 1.0).unwrap_or(vp_h);
                let (half_w, half_h) = match cam.aspect_mode {
                    CameraAspectMode::Expand | CameraAspectMode::Fit => {
                        let hh = (base_h * 0.5) / z;
                        (hh * vp_aspect, hh)
                    }
                    CameraAspectMode::Cover => {
                        let target_aspect = self.camera_target_aspect(&cam);
                        let base_w = cam
                            .virtual_width
                            .filter(|&vw| vw > 1.0)
                            .unwrap_or(base_h * target_aspect);
                        let cover_scale = (vp_w / base_w).max(vp_h / base_h).max(1e-4);
                        ((vp_w / cover_scale * 0.5) / z, (vp_h / cover_scale * 0.5) / z)
                    }
                };
                let ndc_x = ((viewport_px[0] - vp[0]) / vp_w) * 2.0 - 1.0;
                let ndc_y = 1.0 - ((viewport_px[1] - vp[1]) / vp_h) * 2.0;
                return [
                    tr.position[0] + ndc_x * half_w,
                    tr.position[1] + ndc_y * half_h,
                ];
            }
        }
        let half_h = h * 0.5;
        let half_w = half_h * (w / h);
        let ndc_x = (viewport_px[0] / w) * 2.0 - 1.0;
        let ndc_y = 1.0 - (viewport_px[1] / h) * 2.0;
        [ndc_x * half_w, ndc_y * half_h]
    }

    pub fn overlap_circle_2d(
        &self,
        center: [f32; 2],
        radius: f32,
        mask: u32,
        include_triggers: bool,
    ) -> Vec<u64> {
        let mut out = Vec::new();
        if radius <= 0.0 {
            return out;
        }
        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if !include_triggers && col.is_trigger {
                continue;
            }
            if (col.layer & mask) == 0 {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let rot_rad = wt.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let ox = col.offset[0] * wt.scale[0];
            let oy = col.offset[1] * wt.scale[1];
            let c = [
                wt.position[0] + if rot_rad.abs() > 1e-4 { ox * cos - oy * sin } else { ox },
                wt.position[1] + if rot_rad.abs() > 1e-4 { ox * sin + oy * cos } else { oy },
            ];
            let hit = match col.shape {
                ColliderShape2D::Box => {
                    let he = [
                        col.half_extents[0] * wt.scale[0].abs(),
                        col.half_extents[1] * wt.scale[1].abs(),
                    ];
                    if rot_rad.abs() > 1e-4 {
                        overlap_circle_obb_2d(center, radius, c, he, cos, sin)
                    } else {
                        overlap_circle_aabb_2d(center, radius, c, he)
                    }
                }
                ColliderShape2D::Circle { radius: br } => {
                    let r = (br * wt.scale[0].abs().max(wt.scale[1].abs())).max(0.5);
                    overlap_circle_circle_2d(center, radius, c, r)
                }
            };
            if hit {
                out.push(meta.id);
            }
        }
        out.sort_unstable();
        out
    }

    pub fn overlap_box_2d(
        &self,
        center: [f32; 2],
        half_extents: [f32; 2],
        mask: u32,
        include_triggers: bool,
    ) -> Vec<u64> {
        let mut out = Vec::new();
        let he = [half_extents[0].max(0.0), half_extents[1].max(0.0)];
        for (meta, col) in self.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
            if !self.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if !include_triggers && col.is_trigger {
                continue;
            }
            if (col.layer & mask) == 0 {
                continue;
            }
            let wt = self.world_transform(meta.id);
            let rot_rad = wt.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let ox = col.offset[0] * wt.scale[0];
            let oy = col.offset[1] * wt.scale[1];
            let c = [
                wt.position[0] + if rot_rad.abs() > 1e-4 { ox * cos - oy * sin } else { ox },
                wt.position[1] + if rot_rad.abs() > 1e-4 { ox * sin + oy * cos } else { oy },
            ];
            let hit = match col.shape {
                ColliderShape2D::Box => {
                    let bhe = [
                        col.half_extents[0] * wt.scale[0].abs(),
                        col.half_extents[1] * wt.scale[1].abs(),
                    ];
                    if rot_rad.abs() > 1e-4 {
                        overlap_obb_aabb_2d(c, bhe, cos, sin, center, he)
                    } else {
                        overlap_aabb_aabb_2d(center, he, c, bhe)
                    }
                }
                ColliderShape2D::Circle { radius: br } => {
                    let r = (br * wt.scale[0].abs().max(wt.scale[1].abs())).max(0.5);
                    overlap_circle_aabb_2d(c, r, center, he)
                }
            };
            if hit {
                out.push(meta.id);
            }
        }
        out.sort_unstable();
        out
    }

    pub fn point_query_2d(&self, point: [f32; 2], mask: u32, include_triggers: bool) -> Vec<u64> {
        self.overlap_box_2d(point, [0.001, 0.001], mask, include_triggers)
    }
}

pub fn overlap_aabb_aabb_2d(c1: [f32; 2], he1: [f32; 2], c2: [f32; 2], he2: [f32; 2]) -> bool {
    (c1[0] - c2[0]).abs() <= he1[0] + he2[0] && (c1[1] - c2[1]).abs() <= he1[1] + he2[1]
}

pub fn overlap_circle_circle_2d(c1: [f32; 2], r1: f32, c2: [f32; 2], r2: f32) -> bool {
    let dx = c1[0] - c2[0];
    let dy = c1[1] - c2[1];
    let r = r1 + r2;
    dx * dx + dy * dy <= r * r
}

pub fn overlap_circle_aabb_2d(cc: [f32; 2], r: f32, bc: [f32; 2], bhe: [f32; 2]) -> bool {
    let qx = cc[0].clamp(bc[0] - bhe[0], bc[0] + bhe[0]);
    let qy = cc[1].clamp(bc[1] - bhe[1], bc[1] + bhe[1]);
    let dx = cc[0] - qx;
    let dy = cc[1] - qy;
    dx * dx + dy * dy <= r * r
}

pub fn overlap_circle_obb_2d(
    cc: [f32; 2],
    r: f32,
    bc: [f32; 2],
    bhe: [f32; 2],
    cos: f32,
    sin: f32,
) -> bool {
    let dx = cc[0] - bc[0];
    let dy = cc[1] - bc[1];
    let lx = dx * cos + dy * sin;
    let ly = -dx * sin + dy * cos;
    overlap_circle_aabb_2d([lx, ly], r, [0.0, 0.0], bhe)
}

pub fn collide_aabb_aabb_2d(
    c1: [f32; 2],
    he1: [f32; 2],
    c2: [f32; 2],
    he2: [f32; 2],
) -> Option<([f32; 2], f32)> {
    let dx = c1[0] - c2[0];
    let dy = c1[1] - c2[1];
    let px = (he1[0] + he2[0]) - dx.abs();
    let py = (he1[1] + he2[1]) - dy.abs();
    if px <= 0.0 || py <= 0.0 {
        return None;
    }
    if px < py {
        let sign = if dx >= 0.0 { 1.0 } else { -1.0 };
        Some(([sign, 0.0], px))
    } else {
        let sign = if dy >= 0.0 { 1.0 } else { -1.0 };
        Some(([0.0, sign], py))
    }
}

pub fn collide_circle_circle_2d(
    c1: [f32; 2],
    r1: f32,
    c2: [f32; 2],
    r2: f32,
) -> Option<([f32; 2], f32)> {
    collide_circle_circle(c1, r1, c2, r2)
}

pub fn collide_circle_aabb_2d(
    cc: [f32; 2],
    r: f32,
    bc: [f32; 2],
    bhe: [f32; 2],
) -> Option<([f32; 2], f32)> {
    collide_circle_box(cc, r, bc, bhe)
}

pub fn collide_circle_obb_2d(
    cc: [f32; 2],
    r: f32,
    bc: [f32; 2],
    bhe: [f32; 2],
    cos: f32,
    sin: f32,
) -> Option<([f32; 2], f32)> {
    collide_circle_obb(cc, r, bc, bhe, cos, sin)
}

#[allow(clippy::too_many_arguments)]
pub fn collide_obb_obb_2d(
    c1: [f32; 2],
    he1: [f32; 2],
    cos1: f32,
    sin1: f32,
    c2: [f32; 2],
    he2: [f32; 2],
    cos2: f32,
    sin2: f32,
) -> Option<([f32; 2], f32)> {
    collide_obb_obb(c1, he1, cos1, sin1, c2, he2, cos2, sin2)
}

pub fn overlap_obb_aabb_2d(
    oc: [f32; 2],
    ohe: [f32; 2],
    cos: f32,
    sin: f32,
    ac: [f32; 2],
    ahe: [f32; 2],
) -> bool {
    collide_obb_obb(oc, ohe, cos, sin, ac, ahe, 1.0, 0.0).is_some()
}

fn collide_bodies(a: &ColliderBody, b: &ColliderBody) -> Option<([f32; 2], f32)> {
    let ca = a.center();
    let cb = b.center();
    match (a.shape, b.shape) {
        (ColliderShape2D::Box, ColliderShape2D::Box) => {
            if !a.is_rotated && !b.is_rotated {
                let dx = ca[0] - cb[0];
                let dy = ca[1] - cb[1];
                let px = (a.half_extents[0] + b.half_extents[0]) - dx.abs();
                let py = (a.half_extents[1] + b.half_extents[1]) - dy.abs();
                if px <= 0.0 || py <= 0.0 {
                    return None;
                }
                if px < py {
                    let sign = if dx >= 0.0 { 1.0 } else { -1.0 };
                    Some(([sign, 0.0], px))
                } else {
                    let sign = if dy >= 0.0 { 1.0 } else { -1.0 };
                    Some(([0.0, sign], py))
                }
            } else {
                collide_obb_obb(
                    ca,
                    a.half_extents,
                    a.cos,
                    a.sin,
                    cb,
                    b.half_extents,
                    b.cos,
                    b.sin,
                )
            }
        }
        (ColliderShape2D::Circle { .. }, ColliderShape2D::Circle { .. }) => {
            collide_circle_circle(ca, a.radius, cb, b.radius)
        }
        (ColliderShape2D::Circle { .. }, ColliderShape2D::Box) => {
            if !b.is_rotated {
                collide_circle_box(ca, a.radius, cb, b.half_extents)
            } else {
                collide_circle_obb(ca, a.radius, cb, b.half_extents, b.cos, b.sin)
            }
        }
        (ColliderShape2D::Box, ColliderShape2D::Circle { .. }) => {
            let hit = if !a.is_rotated {
                collide_circle_box(cb, b.radius, ca, a.half_extents)
            } else {
                collide_circle_obb(cb, b.radius, ca, a.half_extents, a.cos, a.sin)
            };
            hit.map(|(n, d)| ([-n[0], -n[1]], d))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collide_obb_obb(
    ca: [f32; 2],
    hea: [f32; 2],
    cosa: f32,
    sina: f32,
    cb: [f32; 2],
    heb: [f32; 2],
    cosb: f32,
    sinb: f32,
) -> Option<([f32; 2], f32)> {
    let ax0 = [cosa, sina];
    let ax1 = [-sina, cosa];
    let bx0 = [cosb, sinb];
    let bx1 = [-sinb, cosb];
    let axes = [ax0, ax1, bx0, bx1];
    let d = [ca[0] - cb[0], ca[1] - cb[1]];
    let mut min_depth = f32::INFINITY;
    let mut best_normal = [0.0f32, 1.0f32];
    for axis in axes {
        let proj_a = hea[0] * (ax0[0] * axis[0] + ax0[1] * axis[1]).abs()
            + hea[1] * (ax1[0] * axis[0] + ax1[1] * axis[1]).abs();
        let proj_b = heb[0] * (bx0[0] * axis[0] + bx0[1] * axis[1]).abs()
            + heb[1] * (bx1[0] * axis[0] + bx1[1] * axis[1]).abs();
        let dist = d[0] * axis[0] + d[1] * axis[1];
        let overlap = proj_a + proj_b - dist.abs();
        if overlap <= 0.0 {
            return None;
        }
        if overlap < min_depth {
            min_depth = overlap;
            best_normal = if dist >= 0.0 {
                axis
            } else {
                [-axis[0], -axis[1]]
            };
        }
    }
    Some((best_normal, min_depth))
}

fn collide_circle_obb(
    cc: [f32; 2],
    r: f32,
    bc: [f32; 2],
    bhe: [f32; 2],
    cos: f32,
    sin: f32,
) -> Option<([f32; 2], f32)> {
    let dx = cc[0] - bc[0];
    let dy = cc[1] - bc[1];
    let lx = dx * cos + dy * sin;
    let ly = -dx * sin + dy * cos;
    let (ln, depth) = collide_circle_box([lx, ly], r, [0.0, 0.0], bhe)?;
    Some(([ln[0] * cos - ln[1] * sin, ln[0] * sin + ln[1] * cos], depth))
}

fn collide_circle_circle(
    ca: [f32; 2],
    ra: f32,
    cb: [f32; 2],
    rb: f32,
) -> Option<([f32; 2], f32)> {
    let dx = ca[0] - cb[0];
    let dy = ca[1] - cb[1];
    let r_sum = ra + rb;
    let dist_sq = dx * dx + dy * dy;
    if dist_sq >= r_sum * r_sum {
        return None;
    }
    let dist = dist_sq.sqrt();
    if dist < 1e-5 {
        Some(([0.0, 1.0], r_sum))
    } else {
        Some(([dx / dist, dy / dist], r_sum - dist))
    }
}

fn collide_circle_box(
    cc: [f32; 2],
    r: f32,
    bc: [f32; 2],
    bhe: [f32; 2],
) -> Option<([f32; 2], f32)> {
    let min_x = bc[0] - bhe[0];
    let max_x = bc[0] + bhe[0];
    let min_y = bc[1] - bhe[1];
    let max_y = bc[1] + bhe[1];
    let qx = cc[0].clamp(min_x, max_x);
    let qy = cc[1].clamp(min_y, max_y);
    let dx = cc[0] - qx;
    let dy = cc[1] - qy;
    let dist_sq = dx * dx + dy * dy;
    if dist_sq > 1e-8 {
        if dist_sq >= r * r {
            return None;
        }
        let dist = dist_sq.sqrt();
        return Some(([dx / dist, dy / dist], r - dist));
    }
    let dl = (cc[0] - min_x).abs();
    let dr = (max_x - cc[0]).abs();
    let db = (cc[1] - min_y).abs();
    let dt = (max_y - cc[1]).abs();
    let min_d = dl.min(dr).min(db).min(dt);
    let normal = if (min_d - dl).abs() < 1e-5 {
        [-1.0, 0.0]
    } else if (min_d - dr).abs() < 1e-5 {
        [1.0, 0.0]
    } else if (min_d - db).abs() < 1e-5 {
        [0.0, -1.0]
    } else {
        [0.0, 1.0]
    };
    Some((normal, min_d + r))
}

pub fn intersect_ray_circle_2d(
    origin: [f32; 2],
    dir: [f32; 2],
    center: [f32; 2],
    radius: f32,
    max_dist: f32,
) -> Option<(f32, [f32; 2])> {
    let oc_x = origin[0] - center[0];
    let oc_y = origin[1] - center[1];
    let b = oc_x * dir[0] + oc_y * dir[1];
    let c = oc_x * oc_x + oc_y * oc_y - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let mut t = -b - sqrt_d;
    if t < 0.0 {
        t = -b + sqrt_d;
    }
    if t < 0.0 || t > max_dist {
        return None;
    }
    let hx = origin[0] + dir[0] * t - center[0];
    let hy = origin[1] + dir[1] * t - center[1];
    let n = Vec2::new(hx, hy).normalize_or_zero();
    let normal = if n.length_squared() < 1e-6 {
        [-dir[0], -dir[1]]
    } else {
        [n.x, n.y]
    };
    Some((t, normal))
}

pub fn intersect_ray_aabb_2d(
    origin: [f32; 2],
    dir: [f32; 2],
    min_b: [f32; 2],
    max_b: [f32; 2],
    max_dist: f32,
) -> Option<(f32, [f32; 2])> {
    let mut tmin = 0.0_f32;
    let mut tmax = max_dist;
    let mut hit_normal = [0.0_f32, 0.0_f32];

    for axis in 0..2 {
        if dir[axis].abs() < 1e-8 {
            if origin[axis] < min_b[axis] || origin[axis] > max_b[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[axis];
            let mut t1 = (min_b[axis] - origin[axis]) * inv;
            let mut t2 = (max_b[axis] - origin[axis]) * inv;
            let mut n = [0.0_f32, 0.0_f32];
            n[axis] = if inv >= 0.0 { -1.0 } else { 1.0 };
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
                n[axis] = -n[axis];
            }
            if t1 > tmin {
                tmin = t1;
                hit_normal = n;
            }
            if t2 < tmax {
                tmax = t2;
            }
            if tmin > tmax {
                return None;
            }
        }
    }

    if tmin >= 0.0 && tmin <= max_dist {
        if hit_normal == [0.0, 0.0] {
            let v = Vec2::new(-dir[0], -dir[1]).normalize_or_zero();
            hit_normal = [v.x, v.y];
        }
        Some((tmin, hit_normal))
    } else {
        None
    }
}

pub fn intersect_ray_obb_2d(
    origin: [f32; 2],
    dir: [f32; 2],
    center: [f32; 2],
    half_extents: [f32; 2],
    cos: f32,
    sin: f32,
    max_dist: f32,
) -> Option<(f32, [f32; 2])> {
    let dx = origin[0] - center[0];
    let dy = origin[1] - center[1];
    let lo = [dx * cos + dy * sin, -dx * sin + dy * cos];
    let ld = [dir[0] * cos + dir[1] * sin, -dir[0] * sin + dir[1] * cos];
    let (t, ln) = intersect_ray_aabb_2d(
        lo,
        ld,
        [-half_extents[0], -half_extents[1]],
        [half_extents[0], half_extents[1]],
        max_dist,
    )?;
    Some((t, [ln[0] * cos - ln[1] * sin, ln[0] * sin + ln[1] * cos]))
}

#[allow(clippy::too_many_arguments)]
pub fn raycast_tilemap_dda(
    origin: [f32; 2],
    dir: [f32; 2],
    max_dist: f32,
    tm_origin: [f32; 2],
    tile_size: [f32; 2],
    tiles: &BTreeMap<(i32, i32), u32>,
    solid: bool,
    solid_tiles: &BTreeSet<u32>,
) -> Option<(f32, [f32; 2])> {
    if !solid || tiles.is_empty() || max_dist <= 0.0 {
        return None;
    }
    let tw = tile_size[0].abs();
    let th = tile_size[1].abs();
    if tw <= 0.01 || th <= 0.01 {
        return None;
    }
    let dlen = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
    if dlen < 1e-6 {
        return None;
    }
    let d = [dir[0] / dlen, dir[1] / dlen];
    let is_solid = |c: i32, r: i32| -> bool {
        tiles
            .get(&(c, r))
            .is_some_and(|&tid| solid_tiles.is_empty() || solid_tiles.contains(&tid))
    };

    let mut col = ((origin[0] - tm_origin[0]) / tw).floor() as i32;
    let mut row = ((origin[1] - tm_origin[1]) / th).floor() as i32;
    if is_solid(col, row) {
        let x0 = tm_origin[0] + col as f32 * tw;
        let y0 = tm_origin[1] + row as f32 * th;
        if let Some(hit) = intersect_ray_aabb_2d(origin, d, [x0, y0], [x0 + tw, y0 + th], max_dist) {
            return Some(hit);
        }
    }

    let step_x = if d[0] > 1e-6 {
        1
    } else if d[0] < -1e-6 {
        -1
    } else {
        0
    };
    let step_y = if d[1] > 1e-6 {
        1
    } else if d[1] < -1e-6 {
        -1
    } else {
        0
    };

    let t_delta_x = if step_x != 0 {
        (tw / d[0]).abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if step_y != 0 {
        (th / d[1]).abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if step_x > 0 {
        let next_x = tm_origin[0] + (col + 1) as f32 * tw;
        (next_x - origin[0]) / d[0]
    } else if step_x < 0 {
        let next_x = tm_origin[0] + col as f32 * tw;
        (next_x - origin[0]) / d[0]
    } else {
        f32::INFINITY
    };

    let mut t_max_y = if step_y > 0 {
        let next_y = tm_origin[1] + (row + 1) as f32 * th;
        (next_y - origin[1]) / d[1]
    } else if step_y < 0 {
        let next_y = tm_origin[1] + row as f32 * th;
        (next_y - origin[1]) / d[1]
    } else {
        f32::INFINITY
    };

    let max_steps = ((max_dist / tw.min(th)).ceil() as usize + 8).clamp(16, 16384);

    for _ in 0..max_steps {
        let (t_curr, last_normal) = if t_max_x < t_max_y {
            let t = t_max_x;
            t_max_x += t_delta_x;
            col += step_x;
            (t, [-(step_x as f32), 0.0])
        } else {
            let t = t_max_y;
            t_max_y += t_delta_y;
            row += step_y;
            (t, [0.0, -(step_y as f32)])
        };
        if t_curr > max_dist {
            break;
        }
        if t_curr >= 0.0 && is_solid(col, row) {
            return Some((t_curr, last_normal));
        }
    }
    None
}

fn eval_anim_track(track: &AnimTrack, time: f32) -> Option<KeyframeValue> {
    if track.keyframes.is_empty() {
        return None;
    }
    let already_sorted = track.keyframes.windows(2).all(|w| w[0].time <= w[1].time);
    let owned_sorted;
    let keys: &[AnimKeyframe] = if already_sorted {
        &track.keyframes
    } else {
        let mut s = track.keyframes.clone();
        s.sort_by(|a, b| {
            a.time
                .partial_cmp(&b.time)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        owned_sorted = s;
        &owned_sorted
    };
    if time <= keys[0].time {
        return Some(keys[0].value);
    }
    let last = keys.last()?;
    if time >= last.time {
        return Some(last.value);
    }
    for win in keys.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if time >= a.time && time <= b.time {
            let span = (b.time - a.time).max(1e-6);
            let t = b.easing.eval(((time - a.time) / span).clamp(0.0, 1.0));
            return Some(lerp_keyframe_value(a.value, b.value, t));
        }
    }
    Some(last.value)
}

fn lerp_keyframe_value(a: KeyframeValue, b: KeyframeValue, t: f32) -> KeyframeValue {
    match (a, b) {
        (KeyframeValue::Float(x), KeyframeValue::Float(y)) => {
            KeyframeValue::Float(x + (y - x) * t)
        }
        (KeyframeValue::Vec2(x), KeyframeValue::Vec2(y)) => {
            KeyframeValue::Vec2([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t])
        }
        (KeyframeValue::Vec3(x), KeyframeValue::Vec3(y)) => KeyframeValue::Vec3([
            x[0] + (y[0] - x[0]) * t,
            x[1] + (y[1] - x[1]) * t,
            x[2] + (y[2] - x[2]) * t,
        ]),
        (KeyframeValue::Color(x), KeyframeValue::Color(y)) => KeyframeValue::Color([
            x[0] + (y[0] - x[0]) * t,
            x[1] + (y[1] - x[1]) * t,
            x[2] + (y[2] - x[2]) * t,
            x[3] + (y[3] - x[3]) * t,
        ]),
        (KeyframeValue::Int(x), KeyframeValue::Int(y)) => {
            KeyframeValue::Int((x as f32 + (y - x) as f32 * t).round() as i32)
        }
        _ => a,
    }
}

fn apply_anim_track_value(
    ecs: &mut hecs::World,
    ent: hecs::Entity,
    target: AnimTrackTarget,
    val: KeyframeValue,
) {
    match target {
        AnimTrackTarget::Position => {
            if let Ok(mut tr) = ecs.get::<&mut Transform>(ent) {
                match val {
                    KeyframeValue::Vec3(p) => tr.position = p,
                    KeyframeValue::Vec2(p) => {
                        tr.position[0] = p[0];
                        tr.position[1] = p[1];
                    }
                    _ => {}
                }
            }
        }
        AnimTrackTarget::RotationZ => {
            if let (Ok(mut tr), KeyframeValue::Float(deg)) = (ecs.get::<&mut Transform>(ent), val) {
                tr.rotation_deg[2] = deg;
            }
        }
        AnimTrackTarget::Scale => {
            if let Ok(mut tr) = ecs.get::<&mut Transform>(ent) {
                match val {
                    KeyframeValue::Vec3(s) => tr.scale = s,
                    KeyframeValue::Vec2(s) => {
                        tr.scale[0] = s[0];
                        tr.scale[1] = s[1];
                    }
                    KeyframeValue::Float(s) => {
                        tr.scale[0] = s;
                        tr.scale[1] = s;
                    }
                    _ => {}
                }
            }
        }
        AnimTrackTarget::SpriteColor => {
            if let (Ok(mut sp), KeyframeValue::Color(c)) = (ecs.get::<&mut Sprite2D>(ent), val) {
                sp.color = c;
            }
        }
        AnimTrackTarget::SpriteFrame => {
            if let Ok(mut sp) = ecs.get::<&mut Sprite2D>(ent) {
                match val {
                    KeyframeValue::Int(f) => sp.frame = f.max(0) as u32,
                    KeyframeValue::Float(f) => sp.frame = f.max(0.0).round() as u32,
                    _ => {}
                }
            }
        }
        AnimTrackTarget::LightIntensity => {
            if let (Ok(mut light), KeyframeValue::Float(i)) =
                (ecs.get::<&mut PointLight2D>(ent), val)
            {
                light.intensity = i.max(0.0);
            }
        }
    }
}
