use glam::{Quat, Vec3};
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

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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
}

impl Default for ColliderShape3D {
    fn default() -> Self {
        Self::Box {
            half_extents: [0.5, 0.5, 0.5],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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
    #[serde(skip)]
    pub is_grounded: bool,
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
            is_grounded: false,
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
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(skip)]
    pub is_grounded: bool,
    #[serde(skip)]
    pub ground_normal: [f32; 3],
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
            enabled: true,
            is_grounded: false,
            ground_normal: [0.0, 1.0, 0.0],
        }
    }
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
    pub gravity_scale: f32,
    pub damping: f32,
    pub max_speed: f32,
    pub lock_rotation: [bool; 3],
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

    pub fn scaled_shape(&self) -> ColliderShape3D {
        let sx = self.scale.x.abs().max(0.01);
        let sy = self.scale.y.abs().max(0.01);
        let sz = self.scale.z.abs().max(0.01);
        match self.collider.shape {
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
        }
    }

    pub fn recompute_aabb(&mut self, trimesh_bounds: Option<Aabb3D>) {
        if let Some(local_tb) = trimesh_bounds {
            let c = local_tb.center();
            let h = local_tb.size() * 0.5;
            let mat = glam::Mat3::from_quat(self.rot);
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
        let half = match self.scaled_shape() {
            ColliderShape3D::Box { half_extents } => {
                let h = Vec3::from_array(half_extents);
                let mat = glam::Mat3::from_quat(self.rot);
                mat.x_axis.abs() * h.x + mat.y_axis.abs() * h.y + mat.z_axis.abs() * h.z
            }
            ColliderShape3D::Sphere { radius } => Vec3::splat(radius),
            ColliderShape3D::Capsule {
                radius,
                half_height,
            } => {
                let axis = (self.rot * Vec3::Y).abs();
                axis * half_height + Vec3::splat(radius)
            }
            ColliderShape3D::Cylinder {
                radius,
                half_height,
            } => {
                let axis = (self.rot * Vec3::Y).abs();
                axis * half_height + Vec3::splat(radius)
            }
            ColliderShape3D::TriMesh => Vec3::splat(0.5),
        };
        self.aabb = Aabb3D::from_center_half(center, half + Vec3::splat(0.01));
    }

    pub fn min_extent(&self) -> f32 {
        match self.scaled_shape() {
            ColliderShape3D::Box { half_extents } => {
                half_extents[0].min(half_extents[1]).min(half_extents[2])
            }
            ColliderShape3D::Sphere { radius } => radius,
            ColliderShape3D::Capsule { radius, .. } | ColliderShape3D::Cylinder { radius, .. } => {
                radius
            }
            ColliderShape3D::TriMesh => 0.5,
        }
        .max(0.05)
    }
}

pub fn layers_match(a: &Collider3D, b: &Collider3D) -> bool {
    (a.layer & b.mask) != 0 && (b.layer & a.mask) != 0
}
