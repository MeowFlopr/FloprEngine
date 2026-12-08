use crate::subd::{PolyMesh3D, build_subd_poly, poly_to_raw};
use crate::surface_nets::RawMesh3D;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BodySection {
    pub y: f32,
    pub half_width: f32,
    pub front: f32,
    pub back: f32,
    #[serde(default)]
    pub center_xz: [f32; 2],
    #[serde(default = "default_exponent")]
    pub exponent: f32,
}

fn default_exponent() -> f32 {
    2.0
}

pub fn build_section_loft_poly(
    sections: &[BodySection],
    sides: u32,
    subdivisions: u32,
) -> PolyMesh3D {
    if sections.len() < 2
        || sections.windows(2).any(|pair| pair[0].y >= pair[1].y)
        || sections.iter().any(|s| {
            !s.y.is_finite()
                || !s.center_xz.iter().all(|v| v.is_finite())
                || [s.front, s.back, s.half_width, s.exponent]
                    .iter()
                    .any(|v| !v.is_finite() || *v <= 0.0)
        })
    {
        return PolyMesh3D::default();
    }
    let sides = sides.clamp(4, 64).next_multiple_of(4);
    let mut cage = Vec::new();
    let mut faces = vec![(0..sides).collect()];
    for (i, section) in sections.iter().enumerate() {
        let power = 2.0 / section.exponent.clamp(1.0, 8.0);
        for j in 0..sides {
            let (z, x) = (TAU * j as f32 / sides as f32).sin_cos();
            let contour = |v: f32| {
                if v.abs() < 1e-6 {
                    0.0
                } else {
                    v.signum() * v.abs().powf(power)
                }
            };
            let depth = if z >= 0.0 {
                section.front
            } else {
                section.back
            };
            cage.push([
                section.center_xz[0] + section.half_width * contour(x),
                section.y,
                section.center_xz[1] + depth * contour(z),
            ]);
            if i > 0 {
                let lower = (i as u32 - 1) * sides;
                let a = lower + j;
                let b = lower + (j + 1) % sides;
                faces.push(vec![a, a + sides, b + sides, b]);
            }
        }
    }
    let top = cage.len() as u32;
    faces.push((top - sides..top).rev().collect());
    build_subd_poly(&cage, &faces, subdivisions.min(3), false, 0.0, &[], 180.0)
}

pub fn build_section_loft(sections: &[BodySection], sides: u32, subdivisions: u32) -> RawMesh3D {
    let poly = build_section_loft_poly(sections, sides, subdivisions);
    poly_to_raw(&poly, 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface_nets::signed_volume;

    #[test]
    fn asymmetric_sections_form_a_closed_outward_surface() {
        let section = BodySection {
            y: 0.0,
            half_width: 0.5,
            front: 0.25,
            back: 0.7,
            center_xz: [0.1, 0.0],
            exponent: 3.0,
        };
        let top = BodySection {
            y: 1.0,
            half_width: 0.3,
            ..section.clone()
        };
        for level in [0, 2] {
            let mesh = build_section_loft(&[section.clone(), top.clone()], 12, level);
            assert!(signed_volume(&mesh) > 0.1);
            assert_eq!(crate::boundary_edge_count(&mesh.indices), 0);
            assert!(mesh.positions.iter().any(|p| p[2] < -0.4));
            assert!(mesh.positions.iter().all(|p| p[2] <= 0.251));
        }
        assert!(
            build_section_loft(&[top, section], 12, 1)
                .indices
                .is_empty()
        );
    }
}
