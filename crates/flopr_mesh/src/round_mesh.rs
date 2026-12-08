use crate::rot_from_deg;
use crate::sdf3d::Sdf3DNode;
use crate::surface_nets::RawMesh3D;
use glam::{Quat, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

struct Sample {
    radius: f32,
    y: f32,
    normal_radius: f32,
    normal_y: f32,
}

impl Sample {
    fn pole(y: f32, normal_y: f32) -> Self {
        Self {
            radius: 0.0,
            y,
            normal_radius: 0.0,
            normal_y,
        }
    }
}

enum Profile {
    Ellipsoid {
        center: Vec3,
        radii: Vec3,
        rot: Quat,
    },
    Cylinder {
        center: Vec3,
        radius: f32,
        half_height: f32,
        bevel: f32,
        rot: Quat,
    },
    Capsule {
        start: Vec3,
        end: Vec3,
        radius: f32,
    },
}

impl Profile {
    fn from_sdf(node: &Sdf3DNode) -> Option<Self> {
        match node {
            Sdf3DNode::Sphere { center, radius }
                if radius.is_finite() && *radius > 1e-4 && center.iter().all(|v| v.is_finite()) =>
            {
                Some(Self::Ellipsoid {
                    center: Vec3::from_array(*center),
                    radii: Vec3::splat(*radius),
                    rot: Quat::IDENTITY,
                })
            }
            Sdf3DNode::Ellipsoid {
                center,
                radii,
                rotate_deg,
            } if radii.iter().all(|r| r.is_finite() && *r > 1e-4)
                && center.iter().all(|v| v.is_finite()) =>
            {
                Some(Self::Ellipsoid {
                    center: Vec3::from_array(*center),
                    radii: Vec3::from_array(*radii),
                    rot: rot_from_deg(*rotate_deg),
                })
            }
            Sdf3DNode::RoundedCylinder {
                center,
                radius,
                half_height,
                bevel,
                rotate_deg,
            } if *bevel > 1e-5
                && radius.is_finite()
                && half_height.is_finite()
                && radius.abs() > 1e-4
                && half_height.abs() > 1e-4
                && center.iter().all(|v| v.is_finite()) =>
            {
                let radius = radius.abs();
                let half_height = half_height.abs();
                let bevel = bevel.min(radius.min(half_height) * 0.98);
                Some(Self::Cylinder {
                    center: Vec3::from_array(*center),
                    radius: (radius - bevel).max(1e-4) + bevel,
                    half_height: (half_height - bevel).max(1e-4) + bevel,
                    bevel,
                    rot: rot_from_deg(*rotate_deg),
                })
            }
            Sdf3DNode::Capsule { a, b, ra, rb }
                if ra.is_finite() && *ra > 1e-4 && rb.is_none_or(|rb| rb == *ra) =>
            {
                let start = Vec3::from_array(*a);
                let end = Vec3::from_array(*b);
                let distance = start.distance_squared(end);
                (distance.is_finite() && distance >= 1e-7).then_some(Self::Capsule {
                    start,
                    end,
                    radius: *ra,
                })
            }
            _ => None,
        }
    }

    fn triangles_per_side(&self, steps: u32) -> u32 {
        match self {
            Self::Ellipsoid { .. } => 4 * steps - 2,
            Self::Cylinder { .. } => 4 * (steps + 1),
            Self::Capsule { .. } => 4 * steps,
        }
    }

    fn samples(&self, steps: u32) -> (Vec<Sample>, Vec3, Quat, Vec3) {
        let mut profile = Vec::new();
        match *self {
            Self::Ellipsoid { center, radii, rot } => {
                profile.push(Sample::pole(-1.0, -1.0));
                for i in 1..2 * steps {
                    let a = FRAC_PI_2 * (i as f32 / steps as f32 - 1.0);
                    let (ny, nr) = a.sin_cos();
                    profile.push(Sample {
                        radius: nr,
                        y: ny,
                        normal_radius: nr,
                        normal_y: ny,
                    });
                }
                profile.push(Sample::pole(1.0, 1.0));
                (profile, center, rot, radii)
            }
            Self::Cylinder {
                center,
                radius,
                half_height,
                bevel,
                rot,
            } => {
                profile.push(Sample::pole(-half_height, -1.0));
                let edge = half_height - bevel;
                let inner = radius - bevel;
                for (y, start) in [(-edge, -FRAC_PI_2), (edge, 0.0)] {
                    for i in 0..=steps {
                        let angle = start + FRAC_PI_2 * i as f32 / steps as f32;
                        let (ny, nr) = angle.sin_cos();
                        profile.push(Sample {
                            radius: inner + bevel * nr,
                            y: y + bevel * ny,
                            normal_radius: nr,
                            normal_y: ny,
                        });
                    }
                }
                profile.push(Sample::pole(half_height, 1.0));
                (profile, center, rot, Vec3::ONE)
            }
            Self::Capsule { start, end, radius } => {
                let axis = end - start;
                let len = axis.length();
                profile.push(Sample::pole(-radius, -1.0));
                for (y, sign) in [(0.0, -1.0), (len, 1.0)] {
                    for i in 0..steps {
                        let step = if sign < 0.0 { steps - 1 - i } else { i };
                        let a = sign * FRAC_PI_2 * step as f32 / steps as f32;
                        let (ny, nr) = a.sin_cos();
                        profile.push(Sample {
                            radius: radius * nr,
                            y: y + radius * ny,
                            normal_radius: nr,
                            normal_y: ny,
                        });
                    }
                }
                profile.push(Sample::pole(len + radius, 1.0));
                (
                    profile,
                    start,
                    Quat::from_rotation_arc(Vec3::Y, axis / len),
                    Vec3::ONE,
                )
            }
        }
    }
}

pub(crate) fn build(node: &Sdf3DNode, resolution: u32, limit: Option<u32>) -> Option<RawMesh3D> {
    let profile = Profile::from_sdf(node)?;
    let max_sides = resolution.clamp(8, 96).next_multiple_of(4);
    let max_steps = match profile {
        Profile::Cylinder { .. } => (max_sides / 8).clamp(2, 6),
        _ => (max_sides / 4).max(2),
    };
    let (sides, steps) = match limit {
        None => (max_sides, max_steps),
        Some(limit) => (1..=max_steps)
            .filter_map(|steps| {
                let sides = (limit / profile.triangles_per_side(steps)).min(max_sides);
                let sides = if sides >= 8 { sides / 4 * 4 } else { sides };
                (sides >= 6).then_some((sides, steps))
            })
            .max_by_key(|&(sides, steps)| {
                (sides * max_steps).min(steps * max_sides) * max_sides + sides
            })
            .unwrap_or((6, 1)),
    };
    let (samples, origin, rotation, scale) = profile.samples(steps);
    let mut mesh = RawMesh3D::default();
    let push = |mesh: &mut RawMesh3D, p: Vec3, n: Vec3| {
        mesh.positions
            .push((origin + rotation * (p * scale)).to_array());
        mesh.normals
            .push((rotation * (n / scale).normalize()).to_array());
    };
    let last = samples.len() - 1;
    for (i, sample) in samples.iter().enumerate() {
        let count = if i == 0 || i == last { 1 } else { sides };
        for s in 0..count {
            let (sin, cos) = (TAU * s as f32 / sides as f32).sin_cos();
            push(
                &mut mesh,
                Vec3::new(sample.radius * cos, sample.y, sample.radius * sin),
                Vec3::new(
                    sample.normal_radius * cos,
                    sample.normal_y,
                    sample.normal_radius * sin,
                ),
            );
        }
    }
    let top_pole = mesh.positions.len() as u32 - 1;
    for ring in 0..last as u32 - 1 {
        let low = 1 + ring * sides;
        let high = low + sides;
        for s in 0..sides {
            let next = (s + 1) % sides;
            if ring == 0 {
                mesh.indices.extend_from_slice(&[0, low + s, low + next]);
            }
            if high == top_pole {
                mesh.indices
                    .extend_from_slice(&[low + s, top_pole, low + next]);
            } else {
                mesh.indices.extend_from_slice(&[
                    low + s,
                    high + next,
                    low + next,
                    low + s,
                    high + s,
                    high + next,
                ]);
            }
        }
    }
    Some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdf3d::{eval_sdf, sdf_normal};

    #[test]
    fn reduced_profiles_stay_on_surface_with_closed_outward_topology() {
        let nodes = [
            Sdf3DNode::Ellipsoid {
                center: [0.11, 0.05, -0.09],
                radii: [0.20, 0.52, 0.32],
                rotate_deg: [0.0, 0.0, 0.0],
            },
            Sdf3DNode::RoundedCylinder {
                center: [0.25, -0.1, 0.0],
                radius: 0.4,
                half_height: 0.06,
                bevel: 0.02,
                rotate_deg: [0.0, 0.0, 0.0],
            },
            Sdf3DNode::Capsule {
                a: [0.4, 0.2, 0.7],
                b: [-0.1, 0.03, 0.1],
                ra: 0.05,
                rb: None,
            },
        ];
        for node in nodes {
            let mesh = build(&node, 32, Some(128)).unwrap();
            assert!(mesh.indices.len() / 3 <= 128);
            assert_eq!(crate::boundary_edge_count(&mesh.indices), 0);
            assert!(crate::surface_nets::signed_volume(&mesh) > 0.0);
            assert!(mesh.positions.iter().zip(&mesh.normals).all(|(&p, &n)| {
                let p = Vec3::from_array(p);
                eval_sdf(&node, p).abs() < 1e-5
                    && Vec3::from_array(n).dot(sdf_normal(&node, p)) > 0.995
            }));
        }
    }
}
