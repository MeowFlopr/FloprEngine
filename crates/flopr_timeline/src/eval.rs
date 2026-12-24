use crate::curve::{
    AudioEnvelope, sample_scalar_keyframes, sample_track_value, sample_vec3_keyframes,
    TrackValue,
};
use crate::tracks::{
    CameraCutClip, EntityProperty, PropertyTarget, SceneProperty, SkeletalClipSpan, TrackKind,
};
use crate::{Sequence, TimelineError};
use flopr_core::cinematics::ScreenOverlayState;
use flopr_core::components::{Camera, CameraMode, SceneData, Sprite2D, Transform, UiElement, UiKind};
use flopr_core::shape2d::{Shape2D, ShapeKind2D};
use flopr_core::scene3d::{
    Animator3D, Light3D, Material3D, MaterialField3D, rotation_deg_looking_at,
};
use flopr_core::world::EngineWorld;
use flopr_core::hecs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SceneBaseSnapshot {
    pub scene: SceneData,
    pub screen_overlay: ScreenOverlayState,
    pub elapsed: f64,
}

impl SceneBaseSnapshot {
    pub fn capture(world: &EngineWorld) -> Self {
        Self {
            scene: world.to_scene_data(),
            screen_overlay: world.screen_overlay.clone(),
            elapsed: world.elapsed,
        }
    }

    pub fn restore(&self, world: &mut EngineWorld) {
        world.load_scene_data(&self.scene);
        world.screen_overlay = self.screen_overlay.clone();
        world.elapsed = self.elapsed;
    }
}

#[derive(Debug, Clone, Default)]
pub struct EvalContext<'a> {
    pub audio_envelopes: &'a [AudioEnvelope],
    pub project_root: Option<&'a Path>,
    pub max_subsequence_depth: usize,
}

impl<'a> EvalContext<'a> {
    pub fn new(project_root: Option<&'a Path>, audio_envelopes: &'a [AudioEnvelope]) -> Self {
        Self {
            audio_envelopes,
            project_root,
            max_subsequence_depth: 4,
        }
    }
}

pub fn evaluate_sequence(
    world: &mut EngineWorld,
    base: &SceneBaseSnapshot,
    seq: &Sequence,
    time_sec: f32,
    ctx: &EvalContext<'_>,
) -> Result<(), TimelineError> {
    seq.validate()?;
    base.restore(world);
    let t = normalize_time(time_sec, seq);
    world.elapsed = t as f64;
    apply_sequence_tracks(world, seq, t, ctx, 0)
}

fn normalize_time(time_sec: f32, seq: &Sequence) -> f32 {
    if !time_sec.is_finite() {
        return 0.0;
    }
    if seq.looping && seq.duration > 0.0 {
        time_sec.rem_euclid(seq.duration)
    } else {
        time_sec.clamp(0.0, seq.duration)
    }
}

fn apply_sequence_tracks(
    world: &mut EngineWorld,
    seq: &Sequence,
    t: f32,
    ctx: &EvalContext<'_>,
    depth: usize,
) -> Result<(), TimelineError> {
    for track in &seq.tracks {
        if !track.enabled || track.muted {
            continue;
        }
        match &track.kind {
            TrackKind::Property {
                target,
                keyframes,
                modifiers,
            } => {
                if let Some(val) = sample_track_value(keyframes, t, modifiers, ctx.audio_envelopes) {
                    apply_property(world, target, &val);
                }
            }
            TrackKind::CameraCut { clips } => {
                if let Some(active_name) = active_camera_cut(clips, t) {
                    let is_main = world
                        .ecs
                        .query::<(&flopr_core::EntityMeta, &Camera)>()
                        .iter()
                        .any(|(meta, cam)| {
                            meta.name == active_name
                                && cam.normalized_render_target().is_none()
                                && world.is_entity_active_in_hierarchy(meta.id)
                        });
                    if is_main {
                        for (meta, cam) in
                            world.ecs.query_mut::<(&flopr_core::EntityMeta, &mut Camera)>()
                        {
                            if cam.normalized_render_target().is_none() {
                                cam.active = meta.name == active_name;
                            }
                        }
                    }
                }
            }
            TrackKind::SplineCamera {
                camera,
                pos_keys,
                target_keys,
                fov_keys,
                roll_keys,
            } => {
                let Some(entity) = resolve_entity(world, camera) else {
                    continue;
                };
                let pos = sample_vec3_keyframes(pos_keys, t);
                let target = sample_vec3_keyframes(target_keys, t);
                let fov = sample_scalar_keyframes(fov_keys, t);
                let roll = sample_scalar_keyframes(roll_keys, t);

                if let (Some(pos), Some(target)) = (pos, target) {
                    let mut rot = rotation_deg_looking_at(pos, target, [0.0, 1.0, 0.0]);
                    if let Some(r) = roll {
                        rot[2] += r;
                    }
                    if let Ok(mut tr) = world.ecs.get::<&mut Transform>(entity) {
                        tr.position = pos;
                        tr.rotation_deg = rot;
                    }
                    if let Ok(mut cam) = world.ecs.get::<&mut Camera>(entity) {
                        let current_fov = match cam.mode {
                            CameraMode::Perspective3D { fov_deg, .. } => fov_deg,
                            CameraMode::Ortho2D { .. } | CameraMode::Ortho3D { .. } => 60.0,
                        };
                        cam.mode = CameraMode::Perspective3D {
                            fov_deg: fov.unwrap_or(current_fov).clamp(5.0, 170.0),
                            target,
                        };
                    }
                } else if let Some(fov) = fov
                    && let Ok(mut cam) = world.ecs.get::<&mut Camera>(entity)
                    && let CameraMode::Perspective3D { fov_deg, .. } = &mut cam.mode
                {
                    *fov_deg = fov.clamp(5.0, 170.0);
                }
            }
            TrackKind::SkeletalClip { entity, clips } => {
                let Some(ent) = resolve_entity(world, entity) else {
                    continue;
                };
                if let Some(span) = active_skeletal_span(clips, t)
                    && let Ok(mut anim) = world.ecs.get::<&mut Animator3D>(ent)
                {
                    anim.current_clip = span.clip_name.clone();
                    anim.playing = true;
                    anim.looping = span.looping;
                    anim.speed = span.speed;
                    anim.time = (t - span.start).max(0.0) * span.speed;
                }
            }
            TrackKind::SubSequence {
                path,
                start,
                duration,
                time_scale,
            } => {
                if depth >= ctx.max_subsequence_depth {
                    return Err(TimelineError::SubSequenceRecursion(path.clone()));
                }
                let end = duration.map(|d| start + d).unwrap_or(seq.duration);
                if t >= *start && t <= end {
                    let resolved = resolve_subsequence_path(path, ctx.project_root);
                    let sub_seq = Sequence::load_file(&resolved)?;
                    let local_t = (t - *start) * *time_scale;
                    let sub_t = normalize_time(local_t, &sub_seq);
                    apply_sequence_tracks(world, &sub_seq, sub_t, ctx, depth + 1)?;
                }
            }
            TrackKind::Audio { .. } => {}
        }
    }
    Ok(())
}

fn resolve_subsequence_path(path: &str, project_root: Option<&Path>) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(root) = project_root {
        root.join(p)
    } else {
        p.to_path_buf()
    }
}

fn active_camera_cut(clips: &[CameraCutClip], t: f32) -> Option<&str> {
    let mut found: Option<&CameraCutClip> = None;
    for clip in clips {
        if t >= clip.start && t <= clip.end {
            found = Some(clip);
        }
    }
    found.map(|c| c.camera.as_str())
}

fn active_skeletal_span(clips: &[SkeletalClipSpan], t: f32) -> Option<&SkeletalClipSpan> {
    let mut found: Option<&SkeletalClipSpan> = None;
    for clip in clips {
        if t >= clip.start && t <= clip.end {
            found = Some(clip);
        }
    }
    found
}

fn resolve_entity(world: &EngineWorld, name_or_id: &str) -> Option<hecs::Entity> {
    for &ent in world.id_to_entity.values() {
        if let Ok(meta) = world.ecs.get::<&flopr_core::EntityMeta>(ent)
            && meta.name == name_or_id
        {
            return Some(ent);
        }
    }
    if let Ok(id) = name_or_id.parse::<u64>() {
        return world.id_to_entity.get(&id).copied();
    }
    None
}

fn as_scalar(v: &TrackValue) -> Option<f32> {
    match v {
        TrackValue::Scalar(x) => Some(*x),
        TrackValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn as_vec2(v: &TrackValue) -> Option<[f32; 2]> {
    match v {
        TrackValue::Vec2(v) => Some(*v),
        TrackValue::Vec3(v) => Some([v[0], v[1]]),
        _ => None,
    }
}

fn as_vec3(v: &TrackValue) -> Option<[f32; 3]> {
    match v {
        TrackValue::Vec3(v) => Some(*v),
        TrackValue::Color(c) => Some([c[0], c[1], c[2]]),
        TrackValue::Vec2(v) => Some([v[0], v[1], 0.0]),
        _ => None,
    }
}

fn as_color4(v: &TrackValue) -> Option<[f32; 4]> {
    match v {
        TrackValue::Color(c) => Some(*c),
        TrackValue::Vec3(v) => Some([v[0], v[1], v[2], 1.0]),
        _ => None,
    }
}

fn apply_property(world: &mut EngineWorld, target: &PropertyTarget, val: &TrackValue) {
    match target {
        PropertyTarget::Entity { entity, property } => {
            let Some(ent) = resolve_entity(world, entity) else {
                return;
            };
            apply_entity_property(world, ent, *property, val);
        }
        PropertyTarget::Scene { property } => apply_scene_property(world, *property, val),
    }
}

fn apply_entity_property(
    world: &mut EngineWorld,
    ent: hecs::Entity,
    prop: EntityProperty,
    val: &TrackValue,
) {
    match prop {
        EntityProperty::Position => {
            if let (Some(v), Ok(mut tr)) = (as_vec3(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.position = v;
            }
        }
        EntityProperty::PositionX => {
            if let (Some(x), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.position[0] = x;
            }
        }
        EntityProperty::PositionY => {
            if let (Some(y), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.position[1] = y;
            }
        }
        EntityProperty::PositionZ => {
            if let (Some(z), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.position[2] = z;
            }
        }
        EntityProperty::RotationDeg => {
            if let (Some(v), Ok(mut tr)) = (as_vec3(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.rotation_deg = v;
            }
        }
        EntityProperty::RotationX => {
            if let (Some(x), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.rotation_deg[0] = x;
            }
        }
        EntityProperty::RotationY => {
            if let (Some(y), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.rotation_deg[1] = y;
            }
        }
        EntityProperty::RotationZ => {
            if let (Some(z), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.rotation_deg[2] = z;
            }
        }
        EntityProperty::Scale => {
            if let (Some(v), Ok(mut tr)) = (as_vec3(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.scale = v;
            }
        }
        EntityProperty::ScaleUniform => {
            if let (Some(s), Ok(mut tr)) = (as_scalar(val), world.ecs.get::<&mut Transform>(ent)) {
                tr.scale = [s, s, s];
            }
        }
        EntityProperty::CameraFov => {
            if let (Some(fov), Ok(mut cam)) = (as_scalar(val), world.ecs.get::<&mut Camera>(ent))
                && let CameraMode::Perspective3D { fov_deg, .. } = &mut cam.mode
            {
                *fov_deg = fov.clamp(5.0, 170.0);
            }
        }
        EntityProperty::CameraZoom => {
            if let (Some(z), Ok(mut cam)) = (as_scalar(val), world.ecs.get::<&mut Camera>(ent))
                && let CameraMode::Ortho2D { zoom } = &mut cam.mode
            {
                *zoom = z.max(0.05);
            }
        }
        EntityProperty::CameraTarget => {
            if let (Some(tgt), Ok(mut cam)) = (as_vec3(val), world.ecs.get::<&mut Camera>(ent))
                && let CameraMode::Perspective3D { target, .. }
                | CameraMode::Ortho3D { target, .. } = &mut cam.mode
            {
                *target = tgt;
            }
        }
        EntityProperty::LightIntensity => {
            if let (Some(i), Ok(mut lgt)) = (as_scalar(val), world.ecs.get::<&mut Light3D>(ent)) {
                lgt.intensity = i.max(0.0);
            }
        }
        EntityProperty::LightColor => {
            if let (Some(c), Ok(mut lgt)) = (as_vec3(val), world.ecs.get::<&mut Light3D>(ent)) {
                lgt.color = [c[0].max(0.0), c[1].max(0.0), c[2].max(0.0)];
            }
        }
        EntityProperty::LightVolumetric => {
            if let (Some(v), Ok(mut lgt)) = (as_scalar(val), world.ecs.get::<&mut Light3D>(ent)) {
                lgt.volumetric = v.max(0.0);
            }
        }
        EntityProperty::LightEnabled => {
            if let (TrackValue::Bool(b), Ok(mut lgt)) = (val, world.ecs.get::<&mut Light3D>(ent)) {
                lgt.enabled = *b;
            }
        }
        EntityProperty::MaterialBaseColor => {
            if let (Some(c), Ok(mut mat)) = (as_color4(val), world.ecs.get::<&mut Material3D>(ent))
            {
                mat.base_color = c;
                mat.mark_field_set(MaterialField3D::BaseColor);
            }
        }
        EntityProperty::MaterialRoughness => {
            if let (Some(r), Ok(mut mat)) = (as_scalar(val), world.ecs.get::<&mut Material3D>(ent)) {
                mat.roughness = r.clamp(0.04, 1.0);
                mat.mark_field_set(MaterialField3D::Roughness);
            }
        }
        EntityProperty::MaterialMetallic => {
            if let (Some(m), Ok(mut mat)) = (as_scalar(val), world.ecs.get::<&mut Material3D>(ent)) {
                mat.metallic = m.clamp(0.0, 1.0);
                mat.mark_field_set(MaterialField3D::Metallic);
            }
        }
        EntityProperty::MaterialEmissiveStrength => {
            if let (Some(e), Ok(mut mat)) = (as_scalar(val), world.ecs.get::<&mut Material3D>(ent)) {
                mat.emissive_strength = e.max(0.0);
                mat.mark_field_set(MaterialField3D::EmissiveStrength);
            }
        }
        EntityProperty::MaterialUvOffset => {
            if let (Some(uv), Ok(mut mat)) = (as_vec2(val), world.ecs.get::<&mut Material3D>(ent))
            {
                mat.uv_offset = uv;
                mat.mark_field_set(MaterialField3D::UvOffset);
            }
        }
        EntityProperty::SpriteColor => {
            if let (Some(c), Ok(mut sp)) = (as_color4(val), world.ecs.get::<&mut Sprite2D>(ent)) {
                sp.color = c;
            }
        }
        EntityProperty::SpriteAlpha => {
            if let (Some(a), Ok(mut sp)) = (as_scalar(val), world.ecs.get::<&mut Sprite2D>(ent)) {
                sp.color[3] = a.clamp(0.0, 1.0);
            }
        }
        EntityProperty::SpriteFrame => {
            if let (Some(f), Ok(mut sp)) = (as_scalar(val), world.ecs.get::<&mut Sprite2D>(ent)) {
                sp.frame = f.max(0.0).round() as u32;
            }
        }
        EntityProperty::UiOffset => {
            if let (Some(o), Ok(mut ui)) = (as_vec2(val), world.ecs.get::<&mut UiElement>(ent)) {
                ui.offset = o;
            }
        }
        EntityProperty::UiScale => {
            if let (Some(s), Ok(mut ui)) = (as_scalar(val), world.ecs.get::<&mut UiElement>(ent)) {
                ui.ui_scale = s.max(0.01);
            }
        }
        EntityProperty::UiAlpha => {
            if let (Some(a), Ok(mut ui)) = (as_scalar(val), world.ecs.get::<&mut UiElement>(ent)) {
                ui.set_alpha(a);
            }
        }
        EntityProperty::UiVisible => {
            if let (TrackValue::Bool(b), Ok(mut ui)) = (val, world.ecs.get::<&mut UiElement>(ent)) {
                ui.visible = *b;
            }
        }
        EntityProperty::UiText => {
            if let (TrackValue::String(txt), Ok(mut ui)) = (val, world.ecs.get::<&mut UiElement>(ent))
            {
                match &mut ui.kind {
                    UiKind::Label { text, .. } | UiKind::Button { text, .. } => {
                        *text = txt.clone();
                    }
                    _ => {}
                }
            }
        }
        EntityProperty::UiVisibleChars => {
            if let (Some(n), Ok(mut ui)) = (as_scalar(val), world.ecs.get::<&mut UiElement>(ent))
                && let UiKind::Label { visible_chars, .. } = &mut ui.kind
            {
                *visible_chars = Some(n.max(0.0).round() as u32);
            }
        }
        EntityProperty::ShapeFillColor => {
            if let (Some(c), Ok(mut sh)) = (as_color4(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.fill_color = c;
            }
        }
        EntityProperty::ShapeStrokeColor => {
            if let (Some(c), Ok(mut sh)) = (as_color4(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.stroke_color = c;
            }
        }
        EntityProperty::ShapeStrokeWidth => {
            if let (Some(w), Ok(mut sh)) = (as_scalar(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.stroke_width = w.max(0.0);
            }
        }
        EntityProperty::ShapeTrimStart => {
            if let (Some(t0), Ok(mut sh)) = (as_scalar(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.trim_start = t0.clamp(0.0, 1.0);
            }
        }
        EntityProperty::ShapeTrimEnd => {
            if let (Some(t1), Ok(mut sh)) = (as_scalar(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.trim_end = t1.clamp(0.0, 1.0);
            }
        }
        EntityProperty::ShapeTrimOffset => {
            if let (Some(off), Ok(mut sh)) = (as_scalar(val), world.ecs.get::<&mut Shape2D>(ent)) {
                sh.trim_offset = off;
            }
        }
        EntityProperty::ShapeCornerRadius => {
            if let (Some(r), Ok(mut sh)) = (as_scalar(val), world.ecs.get::<&mut Shape2D>(ent))
                && let ShapeKind2D::Rect { corner_radius, .. } = &mut sh.kind
            {
                *corner_radius = r.max(0.0);
            }
        }
        EntityProperty::ShapeVisible => {
            if let (TrackValue::Bool(b), Ok(mut sh)) = (val, world.ecs.get::<&mut Shape2D>(ent)) {
                sh.visible = *b;
            }
        }
    }
}

fn apply_scene_property(world: &mut EngineWorld, prop: SceneProperty, val: &TrackValue) {
    match prop {
        SceneProperty::EnvSunDirection => {
            if let Some(d) = as_vec3(val) {
                world.env3d.sun_direction = d;
            }
        }
        SceneProperty::EnvSunIntensity => {
            if let Some(s) = as_scalar(val) {
                world.env3d.sun_intensity = s.max(0.0);
            }
        }
        SceneProperty::EnvSunColor => {
            if let Some(c) = as_vec3(val) {
                world.env3d.sun_color = c;
            }
        }
        SceneProperty::EnvExposure => {
            if let Some(s) = as_scalar(val) {
                world.env3d.exposure = s.clamp(0.05, 8.0);
            }
        }
        SceneProperty::EnvAmbientIntensity => {
            if let Some(s) = as_scalar(val) {
                world.env3d.ambient_intensity = s.max(0.0);
            }
        }
        SceneProperty::EnvIblIntensity => {
            if let Some(s) = as_scalar(val) {
                world.env3d.ibl_intensity = s.max(0.0);
            }
        }
        SceneProperty::EnvHdriRotationDeg => {
            if let Some(s) = as_scalar(val) {
                world.env3d.hdri_rotation_deg = s;
            }
        }
        SceneProperty::EnvFogDensity => {
            if let Some(s) = as_scalar(val) {
                world.env3d.fog_density = s.max(0.0);
                world.env3d.fog_enabled = s > 0.0001;
            }
        }
        SceneProperty::EnvFogHeightFalloff => {
            if let Some(s) = as_scalar(val) {
                world.env3d.fog_height_falloff = s.max(0.0);
            }
        }
        SceneProperty::EnvVolumetricIntensity => {
            if let Some(s) = as_scalar(val) {
                world.env3d.volumetric_intensity = s.clamp(0.0, 4.0);
            }
        }
        SceneProperty::EnvDofEnabled => {
            if let TrackValue::Bool(b) = val {
                world.env3d.dof_enabled = *b;
            }
        }
        SceneProperty::EnvDofFocusDistance => {
            if let Some(s) = as_scalar(val) {
                world.env3d.dof_focus_distance = s.max(0.1);
            }
        }
        SceneProperty::EnvDofFocusRange => {
            if let Some(s) = as_scalar(val) {
                world.env3d.dof_focus_range = s.max(0.1);
            }
        }
        SceneProperty::EnvDofBokehRadius => {
            if let Some(s) = as_scalar(val) {
                world.env3d.dof_bokeh_radius = s.clamp(0.0, 24.0);
            }
        }
        SceneProperty::EnvGradeTemperature => {
            if let Some(s) = as_scalar(val) {
                world.env3d.grade_temperature = s.clamp(-1.0, 1.0);
            }
        }
        SceneProperty::EnvGradeTint => {
            if let Some(s) = as_scalar(val) {
                world.env3d.grade_tint = s.clamp(-1.0, 1.0);
            }
        }
        SceneProperty::EnvGradeSaturation => {
            if let Some(s) = as_scalar(val) {
                world.env3d.grade_saturation = s.clamp(0.0, 2.5);
            }
        }
        SceneProperty::EnvGradeContrast => {
            if let Some(s) = as_scalar(val) {
                world.env3d.grade_contrast = s.clamp(0.2, 2.5);
            }
        }
        SceneProperty::EnvFilmGrain => {
            if let Some(s) = as_scalar(val) {
                world.env3d.film_grain = s.clamp(0.0, 1.0);
            }
        }
        SceneProperty::PostBloomIntensity => {
            if let Some(s) = as_scalar(val) {
                world.post_process.bloom_intensity = s.max(0.0);
            }
        }
        SceneProperty::PostVignette => {
            if let Some(s) = as_scalar(val) {
                world.post_process.vignette = s.clamp(0.0, 1.0);
            }
        }
        SceneProperty::PostChromaticAberration => {
            if let Some(s) = as_scalar(val) {
                world.post_process.chromatic_aberration = s.clamp(0.0, 0.1);
            }
        }
        SceneProperty::OverlayFadeAlpha => {
            if let Some(s) = as_scalar(val) {
                world.screen_overlay.fade_alpha = s.clamp(0.0, 1.0);
            }
        }
        SceneProperty::OverlayFadeColor => {
            if let Some(c) = as_color4(val) {
                world.screen_overlay.fade_color = c;
            }
        }
        SceneProperty::OverlayLetterboxHeight => {
            if let Some(s) = as_scalar(val) {
                world.screen_overlay.letterbox_height = s.clamp(0.0, 0.45);
            }
        }
        SceneProperty::OverlayWipeProgress => {
            if let Some(s) = as_scalar(val) {
                world.screen_overlay.wipe_progress = s.clamp(0.0, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Interpolation, Keyframe};
    use crate::tracks::Track;
    use flopr_core::components::{EntityData, MeshKind, ViewMode};

    #[test]
    fn stateless_scrubbing_forward_and_backward_is_deterministic() {
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut cam_a = EntityData::new_empty(0, "CamA");
        cam_a.transform.position = [0.0, 2.0, 8.0];
        cam_a.camera = Some(Camera {
            active: true,
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.0, 0.0],
            },
            ..Default::default()
        });
        let mut feed = EntityData::new_empty(0, "Feed");
        feed.camera = cam_a.camera.clone();
        feed.camera.as_mut().unwrap().render_target = Some("rt:preview".into());
        let feed_id = world.spawn_from_data(feed);
        world.spawn_from_data(cam_a);

        let mut cam_b = EntityData::new_empty(0, "CamB");
        cam_b.transform.position = [4.0, 3.0, 5.0];
        cam_b.camera = Some(Camera {
            active: false,
            mode: CameraMode::Perspective3D {
                fov_deg: 35.0,
                target: [0.0, 1.0, 0.0],
            },
            ..Default::default()
        });
        world.spawn_from_data(cam_b);

        let mut hero = EntityData::new_empty(0, "Hero");
        hero.mesh = Some(flopr_core::Mesh3D {
            kind: MeshKind::Cube,
            ..Default::default()
        });
        world.spawn_from_data(hero);

        let seq = Sequence {
            name: "DeterminismTest".into(),
            fps: 30.0,
            duration: 4.0,
            tracks: vec![
                Track {
                    name: "HeroPos".into(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Entity {
                            entity: "Hero".into(),
                            property: EntityProperty::Position,
                        },
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: TrackValue::Vec3([0.0, 0.0, 0.0]),
                                interp: Interpolation::ease_in_out(),
                            },
                            Keyframe {
                                time: 4.0,
                                value: TrackValue::Vec3([8.0, 2.0, -4.0]),
                                interp: Interpolation::Linear,
                            },
                        ],
                        modifiers: vec![],
                    },
                },
                Track {
                    name: "Cuts".into(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::CameraCut {
                        clips: vec![
                            CameraCutClip {
                                camera: "CamA".into(),
                                start: 0.0,
                                end: 2.0,
                            },
                            CameraCutClip {
                                camera: "CamB".into(),
                                start: 2.0,
                                end: 4.0,
                            },
                        ],
                    },
                },
                Track {
                    name: "DofFocus".into(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Scene {
                            property: SceneProperty::EnvDofFocusDistance,
                        },
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: TrackValue::Scalar(4.0),
                                interp: Interpolation::Linear,
                            },
                            Keyframe {
                                time: 4.0,
                                value: TrackValue::Scalar(16.0),
                                interp: Interpolation::Linear,
                            },
                        ],
                        modifiers: vec![],
                    },
                },
            ],
            ..Default::default()
        };

        let base = SceneBaseSnapshot::capture(&world);
        let ctx = EvalContext::default();

        evaluate_sequence(&mut world, &base, &seq, 1.5, &ctx).unwrap();
        let snap_15_pos = world
            .ecs
            .get::<&Transform>(resolve_entity(&world, "Hero").unwrap())
            .unwrap()
            .position;
        let snap_15_cam_b = world
            .ecs
            .get::<&Camera>(resolve_entity(&world, "CamB").unwrap())
            .unwrap()
            .active;
        let snap_15_dof = world.env3d.dof_focus_distance;
        assert!(!snap_15_cam_b);

        evaluate_sequence(&mut world, &base, &seq, 3.2, &ctx).unwrap();
        let cam_b_active = world
            .ecs
            .get::<&Camera>(resolve_entity(&world, "CamB").unwrap())
            .unwrap()
            .active;
        assert!(cam_b_active);
        assert_eq!(world.active_render_target_cameras()[0].0, feed_id);

        evaluate_sequence(&mut world, &base, &seq, 1.5, &ctx).unwrap();
        let back_15_pos = world
            .ecs
            .get::<&Transform>(resolve_entity(&world, "Hero").unwrap())
            .unwrap()
            .position;
        let back_15_cam_b = world
            .ecs
            .get::<&Camera>(resolve_entity(&world, "CamB").unwrap())
            .unwrap()
            .active;
        assert_eq!(snap_15_pos, back_15_pos);
        assert_eq!(snap_15_cam_b, back_15_cam_b);
        assert!((snap_15_dof - world.env3d.dof_focus_distance).abs() < 1e-6);

        base.restore(&mut world);
        let base_hero_pos = world
            .ecs
            .get::<&Transform>(resolve_entity(&world, "Hero").unwrap())
            .unwrap()
            .position;
        assert_eq!(base_hero_pos, [0.0, 0.0, 0.0]);
    }
}
