use crate::rot_from_deg;
use crate::spec::{Model3DSpec, ModelPartSpec, RepeatSpec};
use crate::surface_nets::RawMesh3D;
use glam::{Mat4, Vec3};
use std::collections::HashMap;

struct PartBudget {
    source: usize,
    copies: usize,
    weight: f64,
}

impl PartBudget {
    fn triangles(&self, scale: f64) -> usize {
        ((self.weight * scale) as usize).clamp(self.source.min(24), self.source)
    }
}

fn part_copy_count(part: &ModelPartSpec) -> usize {
    let repeats = match &part.repeat {
        Some(RepeatSpec::Linear { count, .. } | RepeatSpec::Radial { count, .. }) => {
            (*count).clamp(1, 128) as usize
        }
        None => 1,
    };
    let mirrored = part
        .mirror_copy
        .as_ref()
        .is_some_and(|copy| copy.axes.contains(&true));
    repeats * (1 + usize::from(mirrored))
}

fn footprint(
    part: &ModelPartSpec,
    raw: &RawMesh3D,
    parents: &HashMap<&str, &ModelPartSpec>,
) -> f64 {
    let mut transform = Mat4::IDENTITY;
    let mut ancestor = Some(part);
    for _ in 0..64 {
        let Some(node) = ancestor else { break };
        transform = Mat4::from_scale_rotation_translation(
            Vec3::from_array(node.scale),
            rot_from_deg(node.rotation_deg),
            Vec3::ZERO,
        ) * transform;
        ancestor = node
            .parent
            .as_deref()
            .and_then(|name| parents.get(name).copied());
    }

    let (min, max) = raw.positions.iter().copied().map(Vec3::from_array).fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(min, max), point| (min.min(point), max.max(point)),
    );
    let extents = max - min;
    let mut lengths = [
        f64::from(extents.x) * f64::from(transform.x_axis.truncate().length()),
        f64::from(extents.y) * f64::from(transform.y_axis.truncate().length()),
        f64::from(extents.z) * f64::from(transform.z_axis.truncate().length()),
    ];
    lengths.sort_by(f64::total_cmp);
    let size = (lengths[1] * lengths[2]).sqrt();
    let size = if size.is_finite() { size } else { 0.0 };
    size * f64::from(part.detail_weight.max(1))
}

pub(crate) fn allocate(spec: &Model3DSpec, meshes: &[RawMesh3D], target: u32) -> Vec<u32> {
    let parents = if spec.world_coords {
        HashMap::new()
    } else {
        spec.parts.iter().map(|p| (p.name.as_str(), p)).collect()
    };
    let mut parts: Vec<_> = spec
        .parts
        .iter()
        .zip(meshes)
        .map(|(part, raw)| PartBudget {
            source: raw.indices.len() / 3,
            copies: part_copy_count(part),
            weight: footprint(part, raw, &parents),
        })
        .collect();
    let largest_weight = parts
        .iter()
        .map(|p| p.weight)
        .fold(f64::MIN_POSITIVE, f64::max);
    for part in &mut parts {
        part.weight = (part.weight / largest_weight).max(0.0001);
    }

    let cost = |scale| {
        parts
            .iter()
            .map(|p| p.triangles(scale) * p.copies)
            .sum::<usize>()
    };
    let mut low = 0.0;
    let mut high = parts
        .iter()
        .map(|p| p.source as f64 / p.weight)
        .fold(0.0, f64::max);
    let target = target as usize;
    if parts.iter().map(|p| p.source * p.copies).sum::<usize>() <= target {
        return parts.iter().map(|p| p.source as u32).collect();
    }
    for _ in 0..52 {
        let mid = (low + high) * 0.5;
        if cost(mid) <= target {
            low = mid;
        } else {
            high = mid;
        }
    }
    parts
        .iter()
        .map(|part| part.triangles(low) as u32)
        .collect()
}
