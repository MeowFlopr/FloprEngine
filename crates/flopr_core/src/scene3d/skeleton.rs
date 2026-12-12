use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint3D {
    pub name: String,
    pub parent: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_index: Option<usize>,
    pub rest_translation: [f32; 3],
    pub rest_rotation: [f32; 4],
    pub rest_scale: [f32; 3],
    pub inverse_bind_matrix: [[f32; 4]; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Skeleton3D {
    pub joints: Vec<Joint3D>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AnimInterpolation3D {
    Step,
    #[default]
    Linear,
    CubicSpline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimPath3D {
    Translation,
    Rotation,
    Scale,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimChannel3D {
    pub joint_index: usize,
    pub path: AnimPath3D,
    pub interpolation: AnimInterpolation3D,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodePoseRest3D {
    pub parent: Option<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimClip3D {
    pub name: String,
    pub duration: f32,
    #[serde(default = "default_true")]
    pub looping: bool,
    pub channels: Vec<AnimChannel3D>,
    #[serde(default)]
    pub node_channels: Vec<AnimChannel3D>,
}

impl Default for AnimClip3D {
    fn default() -> Self {
        Self {
            name: String::new(),
            duration: 0.0,
            looping: true,
            channels: Vec::new(),
            node_channels: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodeOverride3D {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f32; 3]>,
    #[serde(default = "default_true")]
    pub additive: bool,
    #[serde(default = "default_one")]
    pub weight: f32,
}

impl Default for NodeOverride3D {
    fn default() -> Self {
        Self {
            translation: None,
            rotation_deg: None,
            scale: None,
            additive: true,
            weight: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Animator3D {
    #[serde(default)]
    pub current_clip: String,
    #[serde(default = "default_true")]
    pub playing: bool,
    #[serde(default = "default_true")]
    pub looping: bool,
    #[serde(default = "default_one")]
    pub speed: f32,
    #[serde(skip)]
    pub time: f32,
    #[serde(skip)]
    pub blend_from_clip: Option<String>,
    #[serde(skip)]
    pub blend_from_time: f32,
    #[serde(skip)]
    pub interrupted_blends: Vec<(String, f32, f32)>,
    #[serde(skip)]
    pub blend_elapsed: f32,
    #[serde(skip)]
    pub blend_duration: f32,
    #[serde(skip)]
    pub overlay_clip: Option<String>,
    #[serde(skip)]
    pub overlay_weight: f32,
    #[serde(skip)]
    pub overlay_time: f32,
    #[serde(skip)]
    pub overlay_speed: f32,
    #[serde(skip)]
    pub overlay_looping: bool,
    #[serde(skip)]
    pub overlay_mask: Vec<String>,
    #[serde(skip)]
    pub bone_overrides: BTreeMap<String, NodeOverride3D>,
}

impl Default for Animator3D {
    fn default() -> Self {
        Self {
            current_clip: String::new(),
            playing: true,
            looping: true,
            speed: 1.0,
            time: 0.0,
            blend_from_clip: None,
            blend_from_time: 0.0,
            interrupted_blends: Vec::new(),
            blend_elapsed: 0.0,
            blend_duration: 0.0,
            overlay_clip: None,
            overlay_weight: 0.0,
            overlay_time: 0.0,
            overlay_speed: 1.0,
            overlay_looping: true,
            overlay_mask: Vec::new(),
            bone_overrides: BTreeMap::new(),
        }
    }
}

impl Animator3D {
    pub fn play(&mut self, clip: &str) {
        if self.current_clip != clip {
            self.current_clip = clip.to_string();
            self.time = 0.0;
        }
        self.blend_from_clip = None;
        self.interrupted_blends.clear();
        self.blend_elapsed = 0.0;
        self.blend_duration = 0.0;
        self.playing = true;
    }

    pub fn crossfade(&mut self, clip: &str, duration: f32) {
        if self.current_clip == clip {
            self.playing = true;
            return;
        }
        if duration <= 0.001 || self.current_clip.is_empty() {
            self.play(clip);
            return;
        }
        if let Some(previous) = self.blend_from_clip.take() {
            let weight = self.blend_weight();
            if self.interrupted_blends.len() >= 16 {
                self.interrupted_blends.remove(0);
            }
            self.interrupted_blends.push((previous, self.blend_from_time, weight));
        }
        self.blend_from_clip = Some(self.current_clip.clone());
        self.blend_from_time = self.time;
        self.blend_elapsed = 0.0;
        self.blend_duration = duration;
        self.current_clip = clip.to_string();
        self.time = 0.0;
        self.playing = true;
    }

    fn blend_weight(&self) -> f32 {
        let t = (self.blend_elapsed / self.blend_duration.max(1e-4)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.time = 0.0;
        self.blend_from_clip = None;
        self.interrupted_blends.clear();
        self.blend_elapsed = 0.0;
        self.blend_duration = 0.0;
    }

    pub fn play_layer(
        &mut self,
        clip: &str,
        weight: f32,
        looping: bool,
        speed: f32,
        mask: Vec<String>,
    ) {
        if clip.is_empty() {
            self.stop_layer();
            return;
        }
        if self.overlay_clip.as_deref() != Some(clip) {
            self.overlay_time = 0.0;
        }
        self.overlay_clip = Some(clip.to_string());
        self.overlay_weight = weight.clamp(0.0, 1.0);
        self.overlay_looping = looping;
        self.overlay_speed = speed;
        self.overlay_mask = mask;
    }

    pub fn set_layer_weight(&mut self, weight: f32) {
        self.overlay_weight = weight.clamp(0.0, 1.0);
    }

    pub fn stop_layer(&mut self) {
        self.overlay_clip = None;
        self.overlay_weight = 0.0;
        self.overlay_time = 0.0;
        self.overlay_mask.clear();
    }

    pub fn set_bone_rotation(&mut self, bone: &str, rotation_deg: [f32; 3]) {
        let entry = self.bone_overrides.entry(bone.to_string()).or_default();
        entry.rotation_deg = Some(rotation_deg);
        entry.additive = true;
        entry.weight = 1.0;
    }

    pub fn set_bone_translation(&mut self, bone: &str, translation: [f32; 3]) {
        let entry = self.bone_overrides.entry(bone.to_string()).or_default();
        entry.translation = Some(translation);
        entry.additive = true;
        entry.weight = 1.0;
    }

    pub fn set_bone_override(&mut self, bone: &str, override_pose: NodeOverride3D) {
        self.bone_overrides.insert(bone.to_string(), override_pose);
    }

    pub fn clear_bone_override(&mut self, bone: &str) {
        self.bone_overrides.remove(bone);
    }

    pub fn clear_bone_overrides(&mut self) {
        self.bone_overrides.clear();
    }

    pub fn step(&mut self, dt: f32) {
        if !self.playing {
            return;
        }
        self.time += dt * self.speed;
        if self.blend_from_clip.is_some() {
            if self.interrupted_blends.is_empty() {
                self.blend_from_time += dt * self.speed;
            }
            self.blend_elapsed += dt;
            if self.blend_elapsed + 1e-6 >= self.blend_duration {
                self.interrupted_blends.clear();
                self.blend_from_clip = None;
                self.blend_elapsed = 0.0;
                self.blend_duration = 0.0;
            }
        }
        if self.overlay_clip.is_some() {
            self.overlay_time += dt * self.overlay_speed;
        }
    }
}

fn safe_quat(q: [f32; 4]) -> Quat {
    let v = Quat::from_array(q);
    if v.length_squared() > 1e-8 {
        v.normalize()
    } else {
        Quat::IDENTITY
    }
}

fn slerp_shortest(a: Quat, mut b: Quat, alpha: f32) -> Quat {
    if a.dot(b) < 0.0 {
        b = -b;
    }
    a.slerp(b, alpha).normalize()
}

fn sample_vec3(ch: &AnimChannel3D, time: f32) -> Vec3 {
    let count = ch.times.len();
    if count == 0 || ch.values.len() < 3 {
        return Vec3::ZERO;
    }
    let is_cubic = ch.interpolation == AnimInterpolation3D::CubicSpline;
    let stride = if is_cubic { 9 } else { 3 };
    let read_slot = |idx: usize, slot: usize| -> Vec3 {
        let base = idx * stride + slot * 3;
        if base + 2 < ch.values.len() {
            Vec3::new(ch.values[base], ch.values[base + 1], ch.values[base + 2])
        } else {
            Vec3::ZERO
        }
    };
    let read_val = |idx: usize| -> Vec3 { read_slot(idx, if is_cubic { 1 } else { 0 }) };

    if time <= ch.times[0] || count == 1 {
        return read_val(0);
    }
    if time >= ch.times[count - 1] {
        return read_val(count - 1);
    }
    let idx = ch
        .times
        .partition_point(|&t| t <= time)
        .saturating_sub(1)
        .min(count - 2);
    let t0 = ch.times[idx];
    let t1 = ch.times[idx + 1];
    let dt = t1 - t0;
    let u = if dt.abs() > 1e-6 {
        ((time - t0) / dt).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v0 = read_val(idx);
    if ch.interpolation == AnimInterpolation3D::Step {
        return v0;
    }
    let v1 = read_val(idx + 1);
    if is_cubic && dt > 1e-6 {
        let out_tan0 = read_slot(idx, 2);
        let in_tan1 = read_slot(idx + 1, 0);
        let u2 = u * u;
        let u3 = u2 * u;
        let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
        let h10 = u3 - 2.0 * u2 + u;
        let h01 = -2.0 * u3 + 3.0 * u2;
        let h11 = u3 - u2;
        return v0 * h00 + out_tan0 * (dt * h10) + v1 * h01 + in_tan1 * (dt * h11);
    }
    v0.lerp(v1, u)
}

fn sample_quat(ch: &AnimChannel3D, time: f32) -> Quat {
    let count = ch.times.len();
    if count == 0 || ch.values.len() < 4 {
        return Quat::IDENTITY;
    }
    let is_cubic = ch.interpolation == AnimInterpolation3D::CubicSpline;
    let stride = if is_cubic { 12 } else { 4 };
    let read_slot = |idx: usize, slot: usize| -> glam::Vec4 {
        let base = idx * stride + slot * 4;
        if base + 3 < ch.values.len() {
            glam::Vec4::new(
                ch.values[base],
                ch.values[base + 1],
                ch.values[base + 2],
                ch.values[base + 3],
            )
        } else {
            glam::Vec4::new(0.0, 0.0, 0.0, 1.0)
        }
    };
    let read_q = |idx: usize| -> Quat {
        let v = read_slot(idx, if is_cubic { 1 } else { 0 });
        safe_quat([v.x, v.y, v.z, v.w])
    };

    if time <= ch.times[0] || count == 1 {
        return read_q(0);
    }
    if time >= ch.times[count - 1] {
        return read_q(count - 1);
    }
    let idx = ch
        .times
        .partition_point(|&t| t <= time)
        .saturating_sub(1)
        .min(count - 2);
    let t0 = ch.times[idx];
    let t1 = ch.times[idx + 1];
    let dt = t1 - t0;
    let u = if dt.abs() > 1e-6 {
        ((time - t0) / dt).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q0 = read_q(idx);
    if ch.interpolation == AnimInterpolation3D::Step {
        return q0;
    }
    let mut q1 = read_q(idx + 1);
    if is_cubic && dt > 1e-6 {
        let v0 = glam::Vec4::new(q0.x, q0.y, q0.z, q0.w);
        let mut v1 = glam::Vec4::new(q1.x, q1.y, q1.z, q1.w);
        let out_tan0 = read_slot(idx, 2);
        let mut in_tan1 = read_slot(idx + 1, 0);
        if v0.dot(v1) < 0.0 {
            v1 = -v1;
            in_tan1 = -in_tan1;
        }
        let u2 = u * u;
        let u3 = u2 * u;
        let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
        let h10 = u3 - 2.0 * u2 + u;
        let h01 = -2.0 * u3 + 3.0 * u2;
        let h11 = u3 - u2;
        let res = v0 * h00 + out_tan0 * (dt * h10) + v1 * h01 + in_tan1 * (dt * h11);
        if res.length_squared() > 1e-8 {
            return Quat::from_xyzw(res.x, res.y, res.z, res.w).normalize();
        }
        return q0;
    }
    if q0.dot(q1) < 0.0 {
        q1 = -q1;
    }
    q0.slerp(q1, u)
}

fn apply_clip_channels(
    pose: &mut [(Vec3, Quat, Vec3)],
    clip: Option<&AnimClip3D>,
    channels_fn: impl Fn(&AnimClip3D) -> &[AnimChannel3D],
    raw_time: f32,
    looping: bool,
) {
    let Some(clip) = clip else {
        return;
    };
    let effective_loop = looping && clip.looping;
    let t = if clip.duration > 1e-5 {
        if effective_loop {
            raw_time.rem_euclid(clip.duration)
        } else {
            raw_time.clamp(0.0, clip.duration)
        }
    } else {
        0.0
    };

    for ch in channels_fn(clip) {
        if ch.joint_index >= pose.len() {
            continue;
        }
        match ch.path {
            AnimPath3D::Translation => pose[ch.joint_index].0 = sample_vec3(ch, t),
            AnimPath3D::Rotation => pose[ch.joint_index].1 = sample_quat(ch, t),
            AnimPath3D::Scale => pose[ch.joint_index].2 = sample_vec3(ch, t),
        }
    }
}

fn apply_bone_override(pose: &mut (Vec3, Quat, Vec3), ov: &NodeOverride3D) {
    let w = ov.weight.clamp(0.0, 1.0);
    if w <= 1e-5 {
        return;
    }
    let (cur_t, cur_r, cur_s) = *pose;
    let t_target = match ov.translation {
        Some(t) => {
            let tv = Vec3::from_array(t);
            if ov.additive { cur_t + tv } else { tv }
        }
        None => cur_t,
    };
    let r_target = match ov.rotation_deg {
        Some(r) => {
            let rq = Quat::from_euler(
                EulerRot::XYZ,
                r[0].to_radians(),
                r[1].to_radians(),
                r[2].to_radians(),
            );
            if ov.additive {
                (cur_r * rq).normalize()
            } else {
                rq.normalize()
            }
        }
        None => cur_r,
    };
    let s_target = match ov.scale {
        Some(s) => {
            let sv = Vec3::from_array(s);
            if ov.additive { cur_s * sv } else { sv }
        }
        None => cur_s,
    };
    if w >= 0.9999 {
        *pose = (t_target, r_target, s_target);
    } else {
        *pose = (
            cur_t.lerp(t_target, w),
            slerp_shortest(cur_r, r_target, w),
            cur_s.lerp(s_target, w),
        );
    }
}

fn evaluate_poses_in_place<'a>(
    pose: &mut Vec<(Vec3, Quat, Vec3)>,
    clips: &[AnimClip3D],
    animator: Option<&Animator3D>,
    channels_fn: impl Fn(&AnimClip3D) -> &[AnimChannel3D] + Copy,
    name_fn: impl Fn(usize) -> &'a str,
) {
    let Some(anim) = animator else {
        return;
    };
    let find_primary = |name: &str| -> Option<&AnimClip3D> {
        if name.is_empty() {
            clips.first()
        } else {
            clips.iter().find(|c| c.name == name)
        }
    };

    let prev_clip = anim
        .blend_from_clip
        .as_deref()
        .filter(|_| anim.blend_duration > 1e-4)
        .and_then(find_primary);
    let ov_clip = anim
        .overlay_clip
        .as_deref()
        .filter(|n| !n.is_empty() && anim.overlay_weight > 1e-4)
        .and_then(|n| clips.iter().find(|c| c.name == n));

    let mut rest_snapshot = if prev_clip.is_some() || ov_clip.is_some() {
        Some(pose.clone())
    } else {
        None
    };

    apply_clip_channels(
        pose,
        find_primary(&anim.current_clip),
        channels_fn,
        anim.time,
        anim.looping,
    );

    if let Some(prev) = prev_clip
        && let Some(mut prev_pose) = if ov_clip.is_some() || !anim.interrupted_blends.is_empty() {
            rest_snapshot.clone()
        } else {
            rest_snapshot.take()
        }
    {
        if let Some(rest) = &rest_snapshot
            && let Some((first, time, _)) = anim.interrupted_blends.first()
        {
            apply_clip_channels(&mut prev_pose, find_primary(first), channels_fn, *time, anim.looping);
            let mut source = rest.clone();
            for (i, (_, _, weight)) in anim.interrupted_blends.iter().enumerate() {
                let (clip, time) = anim.interrupted_blends.get(i + 1)
                    .map(|(name, time, _)| (find_primary(name), *time))
                    .unwrap_or((Some(prev), anim.blend_from_time));
                source.clone_from(rest);
                apply_clip_channels(&mut source, clip, channels_fn, time, anim.looping);
                for (dst, &(t, r, s)) in prev_pose.iter_mut().zip(&source) {
                    dst.0 = dst.0.lerp(t, *weight);
                    dst.1 = slerp_shortest(dst.1, r, *weight);
                    dst.2 = dst.2.lerp(s, *weight);
                }
            }
        } else {
            apply_clip_channels(
                &mut prev_pose,
                Some(prev),
                channels_fn,
                anim.blend_from_time,
                anim.looping,
            );
        }
        let alpha = anim.blend_weight();
        for (dst, &(t0, r0, s0)) in pose.iter_mut().zip(prev_pose.iter()) {
            dst.0 = t0.lerp(dst.0, alpha);
            dst.1 = slerp_shortest(r0, dst.1, alpha);
            dst.2 = s0.lerp(dst.2, alpha);
        }
    }

    if let (Some(ov), Some(mut ov_pose)) = (ov_clip, rest_snapshot) {
        let ov_channels = channels_fn(ov);
        let has_mask = !anim.overlay_mask.is_empty();
        if has_mask || !ov_channels.is_empty() {
            apply_clip_channels(
                &mut ov_pose,
                Some(ov),
                channels_fn,
                anim.overlay_time,
                anim.overlay_looping,
            );
            let w = anim.overlay_weight.clamp(0.0, 1.0);
            if has_mask {
                for (i, (dst, &(t_ov, r_ov, s_ov))) in pose.iter_mut().zip(ov_pose.iter()).enumerate()
                {
                    let bname = name_fn(i);
                    if !bname.is_empty() && anim.overlay_mask.iter().any(|m| m == bname) {
                        dst.0 = dst.0.lerp(t_ov, w);
                        dst.1 = slerp_shortest(dst.1, r_ov, w);
                        dst.2 = dst.2.lerp(s_ov, w);
                    }
                }
            } else {
                let mut touched_bits = vec![0u8; pose.len()];
                for ch in ov_channels {
                    if ch.joint_index < touched_bits.len() {
                        let bit = match ch.path {
                            AnimPath3D::Translation => 1,
                            AnimPath3D::Rotation => 2,
                            AnimPath3D::Scale => 4,
                        };
                        touched_bits[ch.joint_index] |= bit;
                    }
                }
                for (i, (dst, &(t_ov, r_ov, s_ov))) in pose.iter_mut().zip(ov_pose.iter()).enumerate()
                {
                    let bits = touched_bits[i];
                    if bits & 1 != 0 {
                        dst.0 = dst.0.lerp(t_ov, w);
                    }
                    if bits & 2 != 0 {
                        dst.1 = slerp_shortest(dst.1, r_ov, w);
                    }
                    if bits & 4 != 0 {
                        dst.2 = dst.2.lerp(s_ov, w);
                    }
                }
            }
        }
    }

    if !anim.bone_overrides.is_empty() {
        for (i, dst) in pose.iter_mut().enumerate() {
            let bname = name_fn(i);
            if !bname.is_empty()
                && let Some(ov) = anim.bone_overrides.get(bname)
            {
                apply_bone_override(dst, ov);
            }
        }
    }
}

fn resolve_hierarchy_globals(
    pose: &[(Vec3, Quat, Vec3)],
    parent_fn: impl Fn(usize) -> Option<usize>,
) -> Vec<Mat4> {
    let count = pose.len();
    let mut globals: Vec<Mat4> = pose
        .iter()
        .map(|&(t, r, s)| Mat4::from_scale_rotation_translation(s, r, t))
        .collect();
    let mut state = vec![0u8; count];
    let mut chain = Vec::with_capacity(16);
    for i in 0..count {
        if state[i] == 2 {
            continue;
        }
        chain.clear();
        let mut cur = Some(i);
        while let Some(idx) = cur {
            if idx >= count || state[idx] != 0 {
                break;
            }
            state[idx] = 1;
            chain.push(idx);
            cur = parent_fn(idx);
        }
        let mut mat = match cur {
            Some(pid) if pid < count && state[pid] == 2 => globals[pid],
            _ => Mat4::IDENTITY,
        };
        for &idx in chain.iter().rev() {
            mat *= globals[idx];
            globals[idx] = mat;
            state[idx] = 2;
        }
    }
    globals
}

pub fn evaluate_skinning_matrices(
    skeleton: &Skeleton3D,
    clips: &[AnimClip3D],
    animator: Option<&Animator3D>,
) -> Vec<Mat4> {
    let count = skeleton.joints.len();
    if count == 0 {
        return Vec::new();
    }

    let mut pose: Vec<(Vec3, Quat, Vec3)> = skeleton
        .joints
        .iter()
        .map(|j| {
            (
                Vec3::from_array(j.rest_translation),
                safe_quat(j.rest_rotation),
                Vec3::from_array(j.rest_scale),
            )
        })
        .collect();
    evaluate_poses_in_place(
        &mut pose,
        clips,
        animator,
        |c| &c.channels,
        |i| skeleton.joints.get(i).map(|j| j.name.as_str()).unwrap_or(""),
    );

    let mut mats = resolve_hierarchy_globals(&pose, |i| skeleton.joints[i].parent);
    for (m, joint) in mats.iter_mut().zip(skeleton.joints.iter()) {
        *m *= Mat4::from_cols_array_2d(&joint.inverse_bind_matrix);
    }
    mats
}

pub fn evaluate_skinning_matrices_with_nodes(
    skeleton: &Skeleton3D,
    node_globals: &[Mat4],
    mesh_node_index: Option<usize>,
) -> Vec<Mat4> {
    let count = skeleton.joints.len();
    if count == 0 {
        return Vec::new();
    }
    let inv_mesh = mesh_node_index
        .and_then(|ni| node_globals.get(ni))
        .and_then(|m| (m.determinant().abs() > 1e-12).then(|| m.inverse()))
        .unwrap_or(Mat4::IDENTITY);

    if skeleton
        .joints
        .iter()
        .all(|j| j.node_index.is_some_and(|ni| ni < node_globals.len()))
    {
        let mut skin = Vec::with_capacity(count);
        for joint in &skeleton.joints {
            let ni = joint.node_index.unwrap_or(0);
            let ibm = Mat4::from_cols_array_2d(&joint.inverse_bind_matrix);
            skin.push(inv_mesh * node_globals[ni] * ibm);
        }
        return skin;
    }

    let pose: Vec<(Vec3, Quat, Vec3)> = skeleton
        .joints
        .iter()
        .map(|j| {
            (
                Vec3::from_array(j.rest_translation),
                safe_quat(j.rest_rotation),
                Vec3::from_array(j.rest_scale),
            )
        })
        .collect();
    let mut mats = resolve_hierarchy_globals(&pose, |i| skeleton.joints[i].parent);
    for (m, joint) in mats.iter_mut().zip(skeleton.joints.iter()) {
        let global = joint
            .node_index
            .and_then(|ni| node_globals.get(ni).copied())
            .unwrap_or(*m);
        *m = inv_mesh * global * Mat4::from_cols_array_2d(&joint.inverse_bind_matrix);
    }
    mats
}

pub fn evaluate_node_matrices(
    nodes: &[NodePoseRest3D],
    clips: &[AnimClip3D],
    animator: Option<&Animator3D>,
) -> Vec<Mat4> {
    evaluate_node_matrices_named(nodes, &[], clips, animator)
}

pub fn evaluate_node_matrices_named(
    nodes: &[NodePoseRest3D],
    node_names: &[String],
    clips: &[AnimClip3D],
    animator: Option<&Animator3D>,
) -> Vec<Mat4> {
    let count = nodes.len();
    if count == 0 {
        return Vec::new();
    }

    let mut pose: Vec<(Vec3, Quat, Vec3)> = nodes
        .iter()
        .map(|n| {
            (
                Vec3::from_array(n.translation),
                safe_quat(n.rotation),
                Vec3::from_array(n.scale),
            )
        })
        .collect();
    evaluate_poses_in_place(
        &mut pose,
        clips,
        animator,
        |c| &c.node_channels,
        |i| node_names.get(i).map(|s| s.as_str()).unwrap_or(""),
    );
    resolve_hierarchy_globals(&pose, |i| nodes[i].parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_spline_and_node_hierarchy_with_out_of_order_parent_work() {
        let nodes = vec![
            NodePoseRest3D {
                parent: Some(1),
                translation: [0.0, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
            NodePoseRest3D {
                parent: None,
                translation: [2.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
        ];

        let clip_a = AnimClip3D {
            name: String::from("move"),
            duration: 1.0,
            looping: true,
            channels: Vec::new(),
            node_channels: vec![
                AnimChannel3D {
                    joint_index: 1,
                    path: AnimPath3D::Translation,
                    interpolation: AnimInterpolation3D::CubicSpline,
                    times: vec![0.0, 1.0],
                    values: vec![
                        0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                        0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                    ],
                },
                AnimChannel3D {
                    joint_index: 0,
                    path: AnimPath3D::Rotation,
                    interpolation: AnimInterpolation3D::Linear,
                    times: vec![0.0, 1.0],
                    values: vec![
                        0.0, 0.0, 0.0, 1.0,
                        0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2,
                    ],
                },
            ],
        };
        let clip_b = AnimClip3D {
            name: String::from("idle"),
            duration: 1.0,
            looping: true,
            channels: Vec::new(),
            node_channels: Vec::new(),
        };

        let mut anim = Animator3D {
            current_clip: String::from("move"),
            playing: true,
            looping: true,
            speed: 1.0,
            time: 0.5,
            ..Default::default()
        };

        let mats = evaluate_node_matrices(&nodes, &[clip_a.clone(), clip_b.clone()], Some(&anim));
        let child_pos = mats[0].w_axis.truncate();
        assert!((child_pos.x - 3.0).abs() < 1e-3);
        assert!((child_pos.y - 1.0).abs() < 1e-3);

        let rot_dir = mats[0].transform_vector3(Vec3::Z);
        assert!((rot_dir.x - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-2);

        anim.crossfade("idle", 1.0);
        anim.step(0.75);
        let clips = [clip_a, clip_b];
        let blended = evaluate_node_matrices(&nodes, &clips, Some(&anim));
        for fps in [30, 60] {
            let mut state = Animator3D { current_clip: "move".into(), time: 0.3, speed: 0.5, ..Default::default() };
            for next in ["idle", "move", "idle"] {
                let before = evaluate_node_matrices(&nodes, &clips, Some(&state));
                state.crossfade(next, 0.4);
                let after = evaluate_node_matrices(&nodes, &clips, Some(&state));
                assert!(before.iter().zip(after).all(|(a,b)| a.abs_diff_eq(b, 1e-5)));
                for _ in 0..fps / 10 {
                    state.crossfade(next, 0.4);
                    state.step(1.0 / fps as f32);
                }
            }
            assert_eq!(state.interrupted_blends.len(), 2);
            state.step(0.31);
            assert!(state.interrupted_blends.is_empty());
        }
        let blended_pos = blended[0].w_axis.truncate();
        assert!(blended_pos.x > 2.01 && blended_pos.x < 2.9);
    }

    #[test]
    fn skinning_out_of_order_parents_overrides_and_overlay_layer_work() {
        let skeleton = Skeleton3D {
            joints: vec![
                Joint3D {
                    name: String::from("head"),
                    parent: Some(2),
                    node_index: Some(0),
                    rest_translation: [0.0, 1.0, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                    rest_scale: [1.0, 1.0, 1.0],
                    inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.0, -3.0, 0.0))
                        .to_cols_array_2d(),
                },
                Joint3D {
                    name: String::from("leg_l"),
                    parent: Some(2),
                    node_index: Some(1),
                    rest_translation: [-0.2, 0.0, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                    rest_scale: [1.0, 1.0, 1.0],
                    inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.2, -2.0, 0.0))
                        .to_cols_array_2d(),
                },
                Joint3D {
                    name: String::from("hips"),
                    parent: None,
                    node_index: Some(2),
                    rest_translation: [0.0, 2.0, 0.0],
                    rest_rotation: [0.0, 0.0, 0.0, 1.0],
                    rest_scale: [1.0, 1.0, 1.0],
                    inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.0, -2.0, 0.0))
                        .to_cols_array_2d(),
                },
            ],
        };

        let rest_mats = evaluate_skinning_matrices(&skeleton, &[], None);
        assert_eq!(rest_mats.len(), 3);
        for m in &rest_mats {
            let p = m.transform_point3(Vec3::new(1.0, 3.0, 0.0));
            assert!((p - Vec3::new(1.0, 3.0, 0.0)).length() < 1e-4);
        }

        let walk_q = Quat::from_rotation_x(90.0_f32.to_radians());
        let wave_q = Quat::from_rotation_z(90.0_f32.to_radians());
        let walk_clip = AnimClip3D {
            name: String::from("walk"),
            duration: 1.0,
            looping: true,
            channels: vec![
                AnimChannel3D {
                    joint_index: 1,
                    path: AnimPath3D::Rotation,
                    interpolation: AnimInterpolation3D::Step,
                    times: vec![0.0],
                    values: vec![walk_q.x, walk_q.y, walk_q.z, walk_q.w],
                },
                AnimChannel3D {
                    joint_index: 0,
                    path: AnimPath3D::Rotation,
                    interpolation: AnimInterpolation3D::Step,
                    times: vec![0.0],
                    values: vec![0.0, 0.0, 0.0, 1.0],
                },
            ],
            node_channels: Vec::new(),
        };
        let upper_clip = AnimClip3D {
            name: String::from("wave"),
            duration: 1.0,
            looping: false,
            channels: vec![
                AnimChannel3D {
                    joint_index: 0,
                    path: AnimPath3D::Rotation,
                    interpolation: AnimInterpolation3D::Step,
                    times: vec![0.0],
                    values: vec![wave_q.x, wave_q.y, wave_q.z, wave_q.w],
                },
                AnimChannel3D {
                    joint_index: 1,
                    path: AnimPath3D::Rotation,
                    interpolation: AnimInterpolation3D::Step,
                    times: vec![0.0],
                    values: vec![0.0, 0.0, 0.0, 1.0],
                },
            ],
            node_channels: Vec::new(),
        };

        let mut anim = Animator3D {
            current_clip: String::from("walk"),
            ..Default::default()
        };
        anim.play_layer("wave", 1.0, false, 1.0, vec![String::from("head")]);
        anim.set_bone_translation("hips", [0.0, 0.5, 0.0]);

        let clips = [walk_clip, upper_clip];
        let layered = evaluate_skinning_matrices(&skeleton, &clips, Some(&anim));
        let hips_pt = layered[2].transform_point3(Vec3::new(0.0, 2.0, 0.0));
        assert!((hips_pt - Vec3::new(0.0, 2.5, 0.0)).length() < 1e-4);

        let leg_dir = layered[1].transform_vector3(Vec3::Z);
        assert!((leg_dir - Vec3::NEG_Y).length() < 1e-3);

        let head_up = layered[0].transform_vector3(Vec3::Y);
        assert!((head_up - Vec3::NEG_X).length() < 1e-3);

        anim.clear_bone_override("hips");
        anim.set_bone_rotation("head", [0.0, 0.0, -90.0]);
        let aimed = evaluate_skinning_matrices(&skeleton, &clips, Some(&anim));
        let head_up_aimed = aimed[0].transform_vector3(Vec3::Y);
        assert!((head_up_aimed - Vec3::Y).length() < 1e-3);
    }

    #[test]
    fn non_looping_clip_clamps_and_ron_backward_compat_works() {
        let legacy_anim: Animator3D = ron::from_str("(current_clip:\"idle\")").unwrap();
        assert!(legacy_anim.playing);
        assert!(legacy_anim.looping);
        assert!(legacy_anim.overlay_clip.is_none());
        assert!(legacy_anim.bone_overrides.is_empty());

        let legacy_clip: AnimClip3D =
            ron::from_str("(name:\"jump\",duration:1.0,channels:[])").unwrap();
        assert!(legacy_clip.looping);

        let nodes = vec![NodePoseRest3D {
            parent: None,
            translation: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        }];
        let clip = AnimClip3D {
            name: String::from("oneshot"),
            duration: 1.0,
            looping: false,
            channels: Vec::new(),
            node_channels: vec![AnimChannel3D {
                joint_index: 0,
                path: AnimPath3D::Translation,
                interpolation: AnimInterpolation3D::Linear,
                times: vec![0.0, 1.0],
                values: vec![0.0, 0.0, 0.0, 5.0, 0.0, 0.0],
            }],
        };
        let anim = Animator3D {
            current_clip: String::from("oneshot"),
            looping: true,
            time: 1.4,
            ..Default::default()
        };
        let mats = evaluate_node_matrices(&nodes, &[clip], Some(&anim));
        let p = mats[0].w_axis.truncate();
        assert!((p.x - 5.0).abs() < 1e-4);
    }

    #[test]
    fn skinning_with_nodes_handles_non_joint_ancestors_and_mesh_parent() {
        let nodes = vec![
            NodePoseRest3D {
                parent: None,
                translation: [0.0, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [0.5, 0.5, 0.5],
            },
            NodePoseRest3D {
                parent: Some(0),
                translation: [2.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
            NodePoseRest3D {
                parent: Some(0),
                translation: [0.0, 2.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
        ];
        let node_names = vec![
            String::from("Armature"),
            String::from("MeshNode"),
            String::from("RootJoint"),
        ];
        let g_arm = Mat4::from_scale_rotation_translation(
            Vec3::splat(0.5),
            Quat::IDENTITY,
            Vec3::new(0.0, 1.0, 0.0),
        );
        let g_mesh = g_arm * Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0));
        let g_joint = g_arm * Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0));
        let ibm = g_joint.inverse() * g_mesh;

        let skeleton = Skeleton3D {
            joints: vec![Joint3D {
                name: String::from("RootJoint"),
                parent: None,
                node_index: Some(2),
                rest_translation: [0.0, 2.0, 0.0],
                rest_rotation: [0.0, 0.0, 0.0, 1.0],
                rest_scale: [1.0, 1.0, 1.0],
                inverse_bind_matrix: ibm.to_cols_array_2d(),
            }],
        };

        let mut anim = Animator3D::default();
        anim.set_bone_translation("Armature", [4.0, 0.0, 0.0]);
        let node_globals = evaluate_node_matrices_named(&nodes, &node_names, &[], Some(&anim));
        let skin = evaluate_skinning_matrices_with_nodes(&skeleton, &node_globals, Some(1));
        let final_m = node_globals[1] * skin[0];
        let p = final_m.transform_point3(Vec3::ZERO);
        assert!((p - Vec3::new(5.0, 1.0, 0.0)).length() < 1e-4);
    }
}
