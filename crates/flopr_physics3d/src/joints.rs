//! PGS velocity/position constraint solver for 3D joints (`Fixed`, `Hinge`, `BallSocket`, `SpringDistance`).

use crate::shapes::BodyState3D;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

fn default_joint_axis() -> Vec3 {
    Vec3::Y
}

fn default_hinge_min() -> f32 {
    -90.0
}

fn default_hinge_max() -> f32 {
    90.0
}

fn default_rest_len() -> f32 {
    1.0
}

fn default_stiffness() -> f32 {
    40.0
}

fn default_damping() -> f32 {
    4.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum JointKind3D {
    Fixed,
    Hinge {
        #[serde(default = "default_joint_axis")]
        axis: Vec3,
        #[serde(default = "default_hinge_min")]
        min_deg: f32,
        #[serde(default = "default_hinge_max")]
        max_deg: f32,
        #[serde(default)]
        motor_vel: f32,
        #[serde(default)]
        max_torque: f32,
    },
    BallSocket,
    SpringDistance {
        #[serde(default = "default_rest_len")]
        rest_len: f32,
        #[serde(default = "default_stiffness")]
        stiffness: f32,
        #[serde(default = "default_damping")]
        damping: f32,
    },
}

impl Default for JointKind3D {
    fn default() -> Self {
        Self::BallSocket
    }
}

/// Serialized component stored on `EntityData` linking this entity to `target_entity`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint3D {
    #[serde(default)]
    pub target_entity: String,
    #[serde(default)]
    pub anchor_a: [f32; 3],
    #[serde(default)]
    pub anchor_b: [f32; 3],
    #[serde(default)]
    pub kind: JointKind3D,
    #[serde(default)]
    pub collide_connected: bool,
}

impl Default for Joint3D {
    fn default() -> Self {
        Self {
            target_entity: String::new(),
            anchor_a: [0.0, 0.0, 0.0],
            anchor_b: [0.0, 0.0, 0.0],
            kind: JointKind3D::BallSocket,
            collide_connected: false,
        }
    }
}

/// Runtime constraint descriptor referencing body indices inside a `step_physics_3d` slice.
#[derive(Debug, Clone, Copy)]
pub struct JointConstraint3D {
    pub body_a: usize,
    pub body_b: usize,
    pub anchor_a: Vec3,
    pub anchor_b: Vec3,
    pub kind: JointKind3D,
    pub collide_connected: bool,
    pub ref_rel_rot: Quat,
}

impl JointConstraint3D {
    pub fn new(
        body_a: usize,
        body_b: usize,
        anchor_a: Vec3,
        anchor_b: Vec3,
        kind: JointKind3D,
        collide_connected: bool,
        bodies: &[BodyState3D],
    ) -> Self {
        let ref_rel_rot = if let (Some(a), Some(b)) = (bodies.get(body_a), bodies.get(body_b)) {
            (a.rot.conjugate() * b.rot).normalize()
        } else {
            Quat::IDENTITY
        };
        Self {
            body_a,
            body_b,
            anchor_a,
            anchor_b,
            kind,
            collide_connected,
            ref_rel_rot,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PreparedJoint {
    pub body_a: usize,
    pub body_b: usize,
    pub anchor_a: Vec3,
    pub anchor_b: Vec3,
    pub ra: Vec3,
    pub rb: Vec3,
    pub pos_err: Vec3,
    pub axis_w: Vec3,
    pub t1: Vec3,
    pub t2: Vec3,
    pub swing_err: (f32, f32),
    pub angle_rad: f32,
    pub min_rad: f32,
    pub max_rad: f32,
    pub motor_vel: f32,
    pub max_torque: f32,
    pub twist_err: Vec3,
    pub rest_len: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub kind_tag: JointTag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JointTag {
    Fixed,
    Hinge,
    BallSocket,
    SpringDistance,
}

fn body_inv_mass_and_inertia(b: &BodyState3D) -> (f32, Mat3) {
    if b.is_dynamic {
        (b.inv_mass, b.inv_inertia_world)
    } else {
        (0.0, Mat3::ZERO)
    }
}

fn effective_point_mass_dir(
    inv_ma: f32,
    inv_ia: Mat3,
    ra: Vec3,
    inv_mb: f32,
    inv_ib: Mat3,
    rb: Vec3,
    dir: Vec3,
) -> f32 {
    let ra_n = ra.cross(dir);
    let rb_n = rb.cross(dir);
    inv_ma + inv_mb + dir.dot((inv_ia * ra_n).cross(ra) + (inv_ib * rb_n).cross(rb))
}

fn apply_point_impulse(
    bodies: &mut [BodyState3D],
    ia: usize,
    ib: usize,
    ra: Vec3,
    rb: Vec3,
    impulse: Vec3,
) {
    if impulse.length_squared() <= 1e-14 {
        return;
    }
    if bodies[ia].is_dynamic {
        bodies[ia].vel -= impulse * bodies[ia].inv_mass;
        bodies[ia].ang_vel -= bodies[ia].inv_inertia_world * ra.cross(impulse);
        if impulse.length_squared() > 1e-8 {
            bodies[ia].wake();
        }
    }
    if bodies[ib].is_dynamic {
        bodies[ib].vel += impulse * bodies[ib].inv_mass;
        bodies[ib].ang_vel += bodies[ib].inv_inertia_world * rb.cross(impulse);
        if impulse.length_squared() > 1e-8 {
            bodies[ib].wake();
        }
    }
}

fn apply_angular_impulse(
    bodies: &mut [BodyState3D],
    ia: usize,
    ib: usize,
    ang_impulse: Vec3,
) {
    if ang_impulse.length_squared() <= 1e-14 {
        return;
    }
    if bodies[ia].is_dynamic {
        bodies[ia].ang_vel -= bodies[ia].inv_inertia_world * ang_impulse;
        if ang_impulse.length_squared() > 1e-8 {
            bodies[ia].wake();
        }
    }
    if bodies[ib].is_dynamic {
        bodies[ib].ang_vel += bodies[ib].inv_inertia_world * ang_impulse;
        if ang_impulse.length_squared() > 1e-8 {
            bodies[ib].wake();
        }
    }
}

pub(crate) fn prepare_joints(
    bodies: &[BodyState3D],
    joints: &[JointConstraint3D],
    out: &mut Vec<PreparedJoint>,
) {
    out.clear();
    for j in joints {
        if j.body_a >= bodies.len() || j.body_b >= bodies.len() || j.body_a == j.body_b {
            continue;
        }
        let a = &bodies[j.body_a];
        let b = &bodies[j.body_b];
        if !a.is_dynamic && !b.is_dynamic {
            continue;
        }
        let ra = a.rot * j.anchor_a;
        let rb = b.rot * j.anchor_b;
        let pa = a.pos + ra;
        let pb = b.pos + rb;
        let pos_err = pb - pa;

        let (kind_tag, axis_w, t1, t2, swing_err, angle_rad, min_rad, max_rad, motor_vel, max_torque, twist_err, rest_len, stiffness, damping) =
            match j.kind {
                JointKind3D::BallSocket => (
                    JointTag::BallSocket,
                    Vec3::Y,
                    Vec3::X,
                    Vec3::Z,
                    (0.0, 0.0),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    Vec3::ZERO,
                    0.0,
                    0.0,
                    0.0,
                ),
                JointKind3D::Fixed => {
                    let q_err = ((a.rot.conjugate() * b.rot) * j.ref_rel_rot.conjugate()).normalize();
                    let (axis, mut angle) = q_err.to_axis_angle();
                    if angle > std::f32::consts::PI {
                        angle -= std::f32::consts::TAU;
                    }
                    let err_w = (a.rot * axis) * angle;
                    (
                        JointTag::Fixed,
                        Vec3::Y,
                        Vec3::X,
                        Vec3::Z,
                        (0.0, 0.0),
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        err_w,
                        0.0,
                        0.0,
                        0.0,
                    )
                }
                JointKind3D::Hinge {
                    axis,
                    min_deg,
                    max_deg,
                    motor_vel,
                    max_torque,
                } => {
                    let local_axis = axis.normalize_or_zero();
                    let local_axis = if local_axis.length_squared() < 1e-6 {
                        Vec3::Y
                    } else {
                        local_axis
                    };
                    let axis_a = (a.rot * local_axis).normalize_or_zero();
                    let axis_b = (b.rot * (j.ref_rel_rot.conjugate() * local_axis)).normalize_or_zero();
                    let t1 = axis_a.any_orthonormal_vector();
                    let t2 = axis_a.cross(t1).normalize_or_zero();
                    // Alignment error pushes axis_b toward axis_a around tangent axes t1, t2.
                    let align = axis_b.cross(axis_a);
                    let swing_err = (align.dot(t1), align.dot(t2));

                    let q_rel = ((a.rot.conjugate() * b.rot) * j.ref_rel_rot.conjugate()).normalize();
                    let twist_vec = Vec3::new(q_rel.x, q_rel.y, q_rel.z);
                    let proj = twist_vec.dot(local_axis);
                    let mut angle = 2.0 * proj.atan2(q_rel.w);
                    if angle > std::f32::consts::PI {
                        angle -= std::f32::consts::TAU;
                    } else if angle < -std::f32::consts::PI {
                        angle += std::f32::consts::TAU;
                    }
                    let lo = min_deg.min(max_deg).to_radians();
                    let hi = max_deg.max(min_deg).to_radians();
                    (
                        JointTag::Hinge,
                        axis_a,
                        t1,
                        t2,
                        swing_err,
                        angle,
                        lo,
                        hi,
                        motor_vel,
                        max_torque.max(0.0),
                        Vec3::ZERO,
                        0.0,
                        0.0,
                        0.0,
                    )
                }
                JointKind3D::SpringDistance {
                    rest_len,
                    stiffness,
                    damping,
                } => (
                    JointTag::SpringDistance,
                    Vec3::Y,
                    Vec3::X,
                    Vec3::Z,
                    (0.0, 0.0),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    Vec3::ZERO,
                    rest_len.max(0.0),
                    stiffness.max(0.0),
                    damping.max(0.0),
                ),
            };

        out.push(PreparedJoint {
            body_a: j.body_a,
            body_b: j.body_b,
            anchor_a: j.anchor_a,
            anchor_b: j.anchor_b,
            ra,
            rb,
            pos_err,
            axis_w,
            t1,
            t2,
            swing_err,
            angle_rad,
            min_rad,
            max_rad,
            motor_vel,
            max_torque,
            twist_err,
            rest_len,
            stiffness,
            damping,
            kind_tag,
        });
    }
}

pub(crate) fn wake_connected_pairs(bodies: &mut [BodyState3D], joints: &[JointConstraint3D]) {
    for j in joints {
        if j.body_a >= bodies.len() || j.body_b >= bodies.len() {
            continue;
        }
        let a_active = bodies[j.body_a].is_kinematic
            || (bodies[j.body_a].is_dynamic && !bodies[j.body_a].is_sleeping);
        let b_active = bodies[j.body_b].is_kinematic
            || (bodies[j.body_b].is_dynamic && !bodies[j.body_b].is_sleeping);
        if a_active && !b_active && bodies[j.body_b].is_dynamic {
            bodies[j.body_b].wake();
        } else if b_active && !a_active && bodies[j.body_a].is_dynamic {
            bodies[j.body_a].wake();
        }
    }
}

pub(crate) fn solve_joint_velocity(bodies: &mut [BodyState3D], j: &PreparedJoint, dt: f32) {
    let ia = j.body_a;
    let ib = j.body_b;
    let (inv_ma, inv_ia) = body_inv_mass_and_inertia(&bodies[ia]);
    let (inv_mb, inv_ib) = body_inv_mass_and_inertia(&bodies[ib]);
    if inv_ma + inv_mb <= 1e-9 && inv_ia == Mat3::ZERO && inv_ib == Mat3::ZERO {
        return;
    }
    if bodies[ia].is_sleeping && bodies[ib].is_sleeping {
        return;
    }

    match j.kind_tag {
        JointTag::SpringDistance => {
            let delta = j.pos_err;
            let dist = delta.length();
            let dir = if dist > 1e-5 { delta / dist } else { Vec3::Y };
            let eff = effective_point_mass_dir(inv_ma, inv_ia, j.ra, inv_mb, inv_ib, j.rb, dir);
            if eff <= 1e-8 {
                return;
            }
            let va = bodies[ia].vel + bodies[ia].ang_vel.cross(j.ra);
            let vb = bodies[ib].vel + bodies[ib].ang_vel.cross(j.rb);
            let rel_v = (vb - va).dot(dir);
            let stretch = dist - j.rest_len;
            // Semi-implicit spring-damper impulse scaled to stay stable at stiff values.
            let force = -(j.stiffness * stretch + j.damping * rel_v);
            let raw_imp = force * dt;
            let max_stable = (stretch.abs() / dt + rel_v.abs()) / eff * 1.2;
            let imp = raw_imp.clamp(-max_stable.max(1e-3), max_stable.max(1e-3));
            apply_point_impulse(bodies, ia, ib, j.ra, j.rb, dir * imp);
        }
        JointTag::BallSocket | JointTag::Fixed | JointTag::Hinge => {
            let baumgarte = 0.25 / dt.max(1e-4);
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                let eff = effective_point_mass_dir(inv_ma, inv_ia, j.ra, inv_mb, inv_ib, j.rb, axis);
                if eff <= 1e-8 {
                    continue;
                }
                let va = bodies[ia].vel + bodies[ia].ang_vel.cross(j.ra);
                let vb = bodies[ib].vel + bodies[ib].ang_vel.cross(j.rb);
                let rel_v = (vb - va).dot(axis);
                let bias = j.pos_err.dot(axis) * baumgarte;
                let lambda = -(rel_v + bias) / eff;
                apply_point_impulse(bodies, ia, ib, j.ra, j.rb, axis * lambda);
            }

            if j.kind_tag == JointTag::Fixed {
                let ang_bias = j.twist_err * (0.28 / dt.max(1e-4));
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    let ang_eff = axis.dot(inv_ia * axis + inv_ib * axis);
                    if ang_eff <= 1e-8 {
                        continue;
                    }
                    let rel_w = (bodies[ib].ang_vel - bodies[ia].ang_vel).dot(axis);
                    let lambda = -(rel_w + ang_bias.dot(axis)) / ang_eff;
                    apply_angular_impulse(bodies, ia, ib, axis * lambda);
                }
            } else if j.kind_tag == JointTag::Hinge {
                let ang_baumgarte = 0.30 / dt.max(1e-4);
                for (t_axis, err) in [(j.t1, j.swing_err.0), (j.t2, j.swing_err.1)] {
                    let ang_eff = t_axis.dot(inv_ia * t_axis + inv_ib * t_axis);
                    if ang_eff <= 1e-8 {
                        continue;
                    }
                    let rel_w = (bodies[ib].ang_vel - bodies[ia].ang_vel).dot(t_axis);
                    let lambda = -(rel_w - err * ang_baumgarte) / ang_eff;
                    apply_angular_impulse(bodies, ia, ib, t_axis * lambda);
                }

                let axis_eff = j.axis_w.dot(inv_ia * j.axis_w + inv_ib * j.axis_w);
                if axis_eff > 1e-8 {
                    let rel_w = (bodies[ib].ang_vel - bodies[ia].ang_vel).dot(j.axis_w);
                    if j.max_torque > 0.0 {
                        let max_imp = j.max_torque * dt;
                        let motor_imp = ((j.motor_vel - rel_w) / axis_eff).clamp(-max_imp, max_imp);
                        apply_angular_impulse(bodies, ia, ib, j.axis_w * motor_imp);
                    }

                    let rel_w_after = (bodies[ib].ang_vel - bodies[ia].ang_vel).dot(j.axis_w);
                    if j.angle_rad < j.min_rad {
                        let err = j.min_rad - j.angle_rad;
                        let bias = -err * ang_baumgarte;
                        let mut lambda = -(rel_w_after + bias) / axis_eff;
                        if lambda < 0.0 {
                            lambda = 0.0;
                        }
                        apply_angular_impulse(bodies, ia, ib, j.axis_w * lambda);
                    } else if j.angle_rad > j.max_rad {
                        let err = j.angle_rad - j.max_rad;
                        let bias = err * ang_baumgarte;
                        let mut lambda = -(rel_w_after + bias) / axis_eff;
                        if lambda > 0.0 {
                            lambda = 0.0;
                        }
                        apply_angular_impulse(bodies, ia, ib, j.axis_w * lambda);
                    }
                }
            }
        }
    }
}

pub(crate) fn solve_joint_position(bodies: &mut [BodyState3D], j: &PreparedJoint) {
    if j.kind_tag == JointTag::SpringDistance {
        return;
    }
    let ia = j.body_a;
    let ib = j.body_b;
    let inv_ma = if bodies[ia].is_dynamic && !bodies[ia].is_sleeping {
        bodies[ia].inv_mass
    } else {
        0.0
    };
    let inv_mb = if bodies[ib].is_dynamic && !bodies[ib].is_sleeping {
        bodies[ib].inv_mass
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    if inv_sum <= 1e-8 {
        return;
    }

    let pa = bodies[ia].pos + bodies[ia].rot * j.anchor_a;
    let pb = bodies[ib].pos + bodies[ib].rot * j.anchor_b;
    let err = pb - pa;
    if err.length_squared() <= 1e-8 {
        return;
    }
    let corr = err * (0.45 / inv_sum);
    if inv_ma > 0.0 {
        bodies[ia].pos += corr * inv_ma;
    }
    if inv_mb > 0.0 {
        bodies[ib].pos -= corr * inv_mb;
    }
}
