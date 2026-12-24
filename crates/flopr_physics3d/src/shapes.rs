use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_friction() -> f32 {
    0.5
}

fn default_layer() -> u32 {
    1
}

fn default_mask() -> u32 {
    u32::MAX
}

fn default_slope() -> f32 {
    48.0
}

fn default_step_h() -> f32 {
    0.35
}

fn default_skin() -> f32 {
    0.02
}

fn default_snap() -> f32 {
    0.15
}

fn default_push_force() -> f32 {
    4.0
}

fn default_quat_identity() -> Quat {
    Quat::IDENTITY
}

pub const MAX_COMPOUND_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubCollider3D {
    #[serde(default)]
    pub local_pos: Vec3,
    #[serde(default = "default_quat_identity")]
    pub local_rot: Quat,
    #[serde(default)]
    pub shape: ColliderShape3D,
}

impl Default for SubCollider3D {
    fn default() -> Self {
        Self {
            local_pos: Vec3::ZERO,
            local_rot: Quat::IDENTITY,
            shape: ColliderShape3D::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ColliderShape3D {
    Box {
        half_extents: [f32; 3],
    },
    Sphere {
        radius: f32,
    },
    Capsule {
        radius: f32,
        half_height: f32,
    },
    Cylinder {
        radius: f32,
        half_height: f32,
    },
    TriMesh,
    ConvexHull(Vec<Vec3>),
    Compound(Vec<SubCollider3D>),
}

impl Default for ColliderShape3D {
    fn default() -> Self {
        Self::Box {
            half_extents: [0.5, 0.5, 0.5],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collider3D {
    #[serde(default)]
    pub shape: ColliderShape3D,
    #[serde(default)]
    pub offset: [f32; 3],
    #[serde(default)]
    pub is_static: bool,
    #[serde(default)]
    pub is_trigger: bool,
    #[serde(default)]
    pub ccd: bool,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default = "default_layer")]
    pub layer: u32,
    #[serde(default = "default_mask")]
    pub mask: u32,
}

impl Default for Collider3D {
    fn default() -> Self {
        Self {
            shape: ColliderShape3D::default(),
            offset: [0.0, 0.0, 0.0],
            is_static: false,
            is_trigger: false,
            ccd: false,
            restitution: 0.0,
            friction: default_friction(),
            layer: 1,
            mask: u32::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BodyType3D {
    #[default]
    Dynamic,
    Static,
    Kinematic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigidBody3D {
    #[serde(default)]
    pub body_type: BodyType3D,
    #[serde(default = "default_one")]
    pub gravity_scale: f32,
    #[serde(default)]
    pub linear_damping: f32,
    #[serde(default)]
    pub angular_damping: f32,
    #[serde(default = "default_one")]
    pub mass: f32,
    #[serde(default)]
    pub max_speed: f32,
    #[serde(default)]
    pub lock_rotation: [bool; 3],
    #[serde(default = "default_true")]
    pub allow_sleep: bool,
    #[serde(skip)]
    pub is_grounded: bool,
    #[serde(skip)]
    pub is_sleeping: bool,
}

impl Default for RigidBody3D {
    fn default() -> Self {
        Self {
            body_type: BodyType3D::Dynamic,
            gravity_scale: 1.0,
            linear_damping: 0.05,
            angular_damping: 0.1,
            mass: 1.0,
            max_speed: 0.0,
            lock_rotation: [false, false, false],
            allow_sleep: true,
            is_grounded: false,
            is_sleeping: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharacterController3D {
    #[serde(default = "default_char_radius")]
    pub radius: f32,
    #[serde(default = "default_char_hh")]
    pub half_height: f32,
    #[serde(default = "default_slope")]
    pub max_slope_deg: f32,
    #[serde(default = "default_step_h")]
    pub step_height: f32,
    #[serde(default = "default_skin")]
    pub skin_width: f32,
    #[serde(default = "default_snap")]
    pub ground_snap: f32,
    #[serde(default = "default_push_force")]
    pub push_force: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(skip)]
    pub is_grounded: bool,
    #[serde(skip)]
    pub ground_normal: [f32; 3],
    #[serde(skip)]
    pub ground_entity_id: Option<u64>,
    #[serde(skip)]
    pub platform_velocity: [f32; 3],
}

fn default_char_radius() -> f32 {
    0.38
}

fn default_char_hh() -> f32 {
    0.55
}

impl Default for CharacterController3D {
    fn default() -> Self {
        Self {
            radius: default_char_radius(),
            half_height: default_char_hh(),
            max_slope_deg: default_slope(),
            step_height: default_step_h(),
            skin_width: default_skin(),
            ground_snap: default_snap(),
            push_force: default_push_force(),
            enabled: true,
            is_grounded: false,
            ground_normal: [0.0, 1.0, 0.0],
            ground_entity_id: None,
            platform_velocity: [0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterPush3D {
    pub entity_id: u64,
    pub impulse: Vec3,
    pub point: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CollisionEvent3D {
    pub entity_a: u64,
    pub entity_b: u64,
    pub normal: [f32; 3],
    pub depth: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerEvent3D {
    pub entity_a: u64,
    pub entity_b: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaycastHit3D {
    pub entity_id: u64,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb3D {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3D {
    pub fn from_center_half(center: Vec3, half: Vec3) -> Self {
        Self {
            min: center - half,
            max: center + half,
        }
    }

    pub fn expand(&self, margin: f32) -> Self {
        let m = Vec3::splat(margin);
        Self {
            min: self.min - m,
            max: self.max + m,
        }
    }

    pub fn merge(&self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
            && self.min.z <= other.max.z
            && self.max.z >= other.min.z
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Contact3D {
    pub normal: Vec3,
    pub depth: f32,
    pub point: Vec3,
}

#[derive(Debug, Clone)]
pub struct BodyState3D {
    pub id: u64,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: Vec3,
    pub vel: Vec3,
    pub ang_vel: Vec3,
    pub collider: Collider3D,
    pub inv_mass: f32,
    pub inv_inertia_local: Vec3,
    pub inv_inertia_world: Mat3,
    pub gravity_scale: f32,
    pub damping: f32,
    pub angular_damping: f32,
    pub max_speed: f32,
    pub lock_rotation: [bool; 3],
    pub allow_sleep: bool,
    pub is_sleeping: bool,
    pub sleep_timer: f32,
    pub is_dynamic: bool,
    pub is_kinematic: bool,
    pub is_grounded: bool,
    pub trimesh_idx: Option<usize>,
    pub aabb: Aabb3D,
}

impl BodyState3D {
    pub fn world_center(&self) -> Vec3 {
        self.pos + self.rot * (Vec3::from_array(self.collider.offset) * self.scale)
    }

    pub fn wake(&mut self) {
        self.is_sleeping = false;
        self.sleep_timer = 0.0;
    }

    pub fn scaled_shape(&self) -> ColliderShape3D {
        scale_shape(&self.collider.shape, self.scale, 0)
    }

    pub fn refresh_inertia(&mut self) {
        if !self.is_dynamic || self.inv_mass <= 0.0 {
            self.inv_inertia_local = Vec3::ZERO;
            self.inv_inertia_world = Mat3::ZERO;
            return;
        }
        let shape = self.scaled_shape();
        let raw = crate::convex_hull::compute_local_inv_inertia(&shape, self.inv_mass);
        self.inv_inertia_local = crate::convex_hull::apply_lock_rotation(raw, self.lock_rotation);
        self.refresh_world_inertia();
    }

    pub fn refresh_world_inertia(&mut self) {
        if !self.is_dynamic {
            self.inv_inertia_world = Mat3::ZERO;
            return;
        }
        self.inv_inertia_world =
            crate::convex_hull::world_inv_inertia_tensor(self.inv_inertia_local, self.rot);
    }

    pub fn recompute_aabb(&mut self, trimesh_bounds: Option<Aabb3D>) {
        if let Some(local_tb) = trimesh_bounds {
            let c = local_tb.center();
            let h = local_tb.size() * 0.5;
            let mat = Mat3::from_quat(self.rot);
            let rx = mat.x_axis.abs();
            let ry = mat.y_axis.abs();
            let rz = mat.z_axis.abs();
            let wh = rx * (h.x * self.scale.x.abs())
                + ry * (h.y * self.scale.y.abs())
                + rz * (h.z * self.scale.z.abs());
            let wc = self.pos + self.rot * (c * self.scale);
            self.aabb = Aabb3D::from_center_half(wc, wh + Vec3::splat(0.02));
            return;
        }
        let center = self.world_center();
        let shape = self.scaled_shape();
        self.aabb = shape_world_aabb(&shape, center, self.rot, 0).expand(0.01);
    }

    pub fn min_extent(&self) -> f32 {
        shape_min_extent(&self.scaled_shape(), 0).max(0.05)
    }
}

pub fn scale_shape(shape: &ColliderShape3D, scale: Vec3, depth: usize) -> ColliderShape3D {
    let sx = scale.x.abs().max(0.01);
    let sy = scale.y.abs().max(0.01);
    let sz = scale.z.abs().max(0.01);
    match shape {
        ColliderShape3D::Box { half_extents } => ColliderShape3D::Box {
            half_extents: [
                half_extents[0] * sx,
                half_extents[1] * sy,
                half_extents[2] * sz,
            ],
        },
        ColliderShape3D::Sphere { radius } => ColliderShape3D::Sphere {
            radius: radius * sx.max(sy).max(sz),
        },
        ColliderShape3D::Capsule {
            radius,
            half_height,
        } => ColliderShape3D::Capsule {
            radius: radius * sx.max(sz),
            half_height: half_height * sy,
        },
        ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => ColliderShape3D::Cylinder {
            radius: radius * sx.max(sz),
            half_height: half_height * sy,
        },
        ColliderShape3D::TriMesh => ColliderShape3D::TriMesh,
        ColliderShape3D::ConvexHull(pts) => {
            let s = Vec3::new(sx, sy, sz);
            ColliderShape3D::ConvexHull(pts.iter().map(|&p| p * s).collect())
        }
        ColliderShape3D::Compound(children) => {
            if depth >= MAX_COMPOUND_DEPTH {
                return ColliderShape3D::Box {
                    half_extents: [0.5 * sx, 0.5 * sy, 0.5 * sz],
                };
            }
            let s = Vec3::new(sx, sy, sz);
            ColliderShape3D::Compound(
                children
                    .iter()
                    .map(|c| SubCollider3D {
                        local_pos: c.local_pos * s,
                        local_rot: c.local_rot.normalize(),
                        shape: scale_shape(&c.shape, s, depth + 1),
                    })
                    .collect(),
            )
        }
    }
}

pub fn shape_world_aabb(shape: &ColliderShape3D, center: Vec3, rot: Quat, depth: usize) -> Aabb3D {
    match shape {
        ColliderShape3D::Box { half_extents } => {
            let h = Vec3::from_array(*half_extents);
            let mat = Mat3::from_quat(rot);
            let wh = mat.x_axis.abs() * h.x + mat.y_axis.abs() * h.y + mat.z_axis.abs() * h.z;
            Aabb3D::from_center_half(center, wh)
        }
        ColliderShape3D::Sphere { radius } => Aabb3D::from_center_half(center, Vec3::splat(*radius)),
        ColliderShape3D::Capsule {
            radius,
            half_height,
        }
        | ColliderShape3D::Cylinder {
            radius,
            half_height,
        } => {
            let axis = (rot * Vec3::Y).abs();
            Aabb3D::from_center_half(center, axis * *half_height + Vec3::splat(*radius))
        }
        ColliderShape3D::TriMesh => Aabb3D::from_center_half(center, Vec3::splat(0.5)),
        ColliderShape3D::ConvexHull(pts) => {
            if pts.is_empty() {
                return Aabb3D::from_center_half(center, Vec3::splat(0.05));
            }
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for &p in pts {
                let w = center + rot * p;
                mn = mn.min(w);
                mx = mx.max(w);
            }
            Aabb3D { min: mn, max: mx }
        }
        ColliderShape3D::Compound(children) => {
            if children.is_empty() || depth >= MAX_COMPOUND_DEPTH {
                return Aabb3D::from_center_half(center, Vec3::splat(0.05));
            }
            let mut acc: Option<Aabb3D> = None;
            for c in children {
                let cp = center + rot * c.local_pos;
                let cr = (rot * c.local_rot).normalize();
                let child_aabb = shape_world_aabb(&c.shape, cp, cr, depth + 1);
                acc = Some(match acc {
                    Some(prev) => prev.merge(child_aabb),
                    None => child_aabb,
                });
            }
            acc.unwrap_or_else(|| Aabb3D::from_center_half(center, Vec3::splat(0.05)))
        }
    }
}

pub fn shape_min_extent(shape: &ColliderShape3D, depth: usize) -> f32 {
    match shape {
        ColliderShape3D::Box { half_extents } => {
            half_extents[0].min(half_extents[1]).min(half_extents[2])
        }
        ColliderShape3D::Sphere { radius } => *radius,
        ColliderShape3D::Capsule { radius, .. } | ColliderShape3D::Cylinder { radius, .. } => {
            *radius
        }
        ColliderShape3D::TriMesh => 0.5,
        ColliderShape3D::ConvexHull(pts) => {
            let aabb = shape_world_aabb(&ColliderShape3D::ConvexHull(pts.clone()), Vec3::ZERO, Quat::IDENTITY, depth);
            let h = aabb.size() * 0.5;
            h.x.min(h.y).min(h.z)
        }
        ColliderShape3D::Compound(children) => {
            if children.is_empty() || depth >= MAX_COMPOUND_DEPTH {
                return 0.5;
            }
            children
                .iter()
                .map(|c| shape_min_extent(&c.shape, depth + 1))
                .fold(f32::INFINITY, f32::min)
        }
    }
}

pub fn layers_match(a: &Collider3D, b: &Collider3D) -> bool {
    (a.layer & b.mask) != 0 && (b.layer & a.mask) != 0
}
