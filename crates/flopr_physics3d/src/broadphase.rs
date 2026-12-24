use crate::shapes::Aabb3D;

const LARGE_EXTENT_THRESHOLD: f32 = 32.0;

#[derive(Default)]
pub struct BroadphaseScratch {
    order: Vec<usize>,
    large: Vec<usize>,
    small_prefix_max: Vec<f32>,
}

fn is_large(aabb: &Aabb3D) -> bool {
    let size = aabb.max - aabb.min;
    size.x > LARGE_EXTENT_THRESHOLD
        || size.y > LARGE_EXTENT_THRESHOLD
        || size.z > LARGE_EXTENT_THRESHOLD
}

pub fn broadphase_pairs_with_scratch(
    aabbs: &[Aabb3D],
    scratch: &mut BroadphaseScratch,
    out_pairs: &mut Vec<(usize, usize)>,
) {
    broadphase_pairs_inner(aabbs, None, scratch, out_pairs);
}

pub fn broadphase_pairs_for_dynamic(
    aabbs: &[Aabb3D],
    is_dynamic: &[bool],
    scratch: &mut BroadphaseScratch,
    out_pairs: &mut Vec<(usize, usize)>,
) {
    broadphase_pairs_inner(aabbs, Some(is_dynamic), scratch, out_pairs);
}

fn broadphase_pairs_inner(
    aabbs: &[Aabb3D],
    is_dynamic: Option<&[bool]>,
    scratch: &mut BroadphaseScratch,
    out_pairs: &mut Vec<(usize, usize)>,
) {
    out_pairs.clear();
    let n = aabbs.len();
    if n < 2 {
        return;
    }

    scratch.order.clear();
    scratch.large.clear();
    scratch.small_prefix_max.clear();

    for (i, aabb) in aabbs.iter().enumerate() {
        if is_large(aabb) {
            scratch.large.push(i);
        } else {
            scratch.order.push(i);
        }
    }

    let order = &mut scratch.order;
    order.sort_unstable_by(|&a, &b| aabbs[a].min.x.total_cmp(&aabbs[b].min.x));

    let prefix = &mut scratch.small_prefix_max;
    prefix.reserve(order.len());
    let mut running_max = f32::NEG_INFINITY;
    for &idx in order.iter() {
        running_max = running_max.max(aabbs[idx].max.x);
        prefix.push(running_max);
    }

    let pair_allowed = |a: usize, b: usize| -> bool {
        match is_dynamic {
            Some(dyn_flags) => dyn_flags[a] || dyn_flags[b],
            None => true,
        }
    };

    for i in 0..order.len() {
        let a = order[i];
        let a_box = &aabbs[a];
        let a_max_x = a_box.max.x;
        for j in (i + 1)..order.len() {
            let b = order[j];
            let b_box = &aabbs[b];
            if b_box.min.x > a_max_x {
                break;
            }
            if pair_allowed(a, b) && a_box.intersects(b_box) {
                let pair = if a < b { (a, b) } else { (b, a) };
                out_pairs.push(pair);
            }
        }
    }

    for li in 0..scratch.large.len() {
        let big = scratch.large[li];
        let big_box = &aabbs[big];
        let big_dyn = is_dynamic.is_none_or(|d| d[big]);

        for &other in &scratch.large[(li + 1)..] {
            if pair_allowed(big, other) && big_box.intersects(&aabbs[other]) {
                let pair = if big < other { (big, other) } else { (other, big) };
                out_pairs.push(pair);
            }
        }

        // Skip large static bodies against static small bodies entirely.
        if !big_dyn && is_dynamic.is_some() {
            let start = prefix.partition_point(|&mx| mx < big_box.min.x);
            for &other in &order[start..] {
                let o_box = &aabbs[other];
                if o_box.min.x > big_box.max.x {
                    break;
                }
                if is_dynamic.is_some_and(|d| d[other]) && big_box.intersects(o_box) {
                    let pair = if big < other { (big, other) } else { (other, big) };
                    out_pairs.push(pair);
                }
            }
        } else {
            let start = prefix.partition_point(|&mx| mx < big_box.min.x);
            for &other in &order[start..] {
                let o_box = &aabbs[other];
                if o_box.min.x > big_box.max.x {
                    break;
                }
                if big_box.intersects(o_box) {
                    let pair = if big < other { (big, other) } else { (other, big) };
                    out_pairs.push(pair);
                }
            }
        }
    }
}

pub fn broadphase_pairs(aabbs: &[Aabb3D]) -> Vec<(usize, usize)> {
    let mut scratch = BroadphaseScratch::default();
    let mut out = Vec::new();
    broadphase_pairs_with_scratch(aabbs, &mut scratch, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn brute_force_pairs(aabbs: &[Aabb3D]) -> Vec<(usize, usize)> {
        let mut pairs = Vec::new();
        for i in 0..aabbs.len() {
            for j in (i + 1)..aabbs.len() {
                if aabbs[i].intersects(&aabbs[j]) {
                    pairs.push((i, j));
                }
            }
        }
        pairs
    }

    #[test]
    fn sap_matches_brute_force_and_handles_large_static_bodies() {
        let mut aabbs = vec![
            Aabb3D::from_center_half(Vec3::new(0.0, -0.5, 0.0), Vec3::new(200.0, 0.5, 200.0)),
            Aabb3D::from_center_half(Vec3::new(0.0, -0.5, 0.0), Vec3::new(150.0, 0.5, 150.0)),
            Aabb3D::from_center_half(Vec3::new(0.0, 0.2, 0.0), Vec3::splat(0.5)),
            Aabb3D::from_center_half(Vec3::new(0.6, 0.2, 0.0), Vec3::splat(0.5)),
            Aabb3D::from_center_half(Vec3::new(40.0, 5.0, 0.0), Vec3::splat(0.5)),
            Aabb3D::from_center_half(Vec3::new(40.0, 0.2, 0.0), Vec3::splat(0.5)),
            Aabb3D::from_center_half(Vec3::new(-300.0, 0.2, 0.0), Vec3::splat(0.5)),
        ];
        let mut expected = brute_force_pairs(&aabbs);
        expected.sort_unstable();
        let mut actual = broadphase_pairs(&aabbs);
        actual.sort_unstable();
        assert_eq!(actual, expected);

        let is_dynamic = [false, false, true, false, true, false, false];
        let mut scratch = BroadphaseScratch::default();
        let mut dyn_pairs = Vec::new();
        broadphase_pairs_for_dynamic(&aabbs, &is_dynamic, &mut scratch, &mut dyn_pairs);
        dyn_pairs.sort_unstable();
        let expected_dyn: Vec<(usize, usize)> = expected
            .into_iter()
            .filter(|&(a, b)| is_dynamic[a] || is_dynamic[b])
            .collect();
        assert_eq!(dyn_pairs, expected_dyn);

        // Reuse scratch across frames with zero new pairs for disjoint boxes.
        aabbs.clear();
        aabbs.push(Aabb3D::from_center_half(Vec3::new(0.0, 0.0, 0.0), Vec3::splat(0.5)));
        aabbs.push(Aabb3D::from_center_half(Vec3::new(10.0, 0.0, 0.0), Vec3::splat(0.5)));
        broadphase_pairs_with_scratch(&aabbs, &mut scratch, &mut dyn_pairs);
        assert!(dyn_pairs.is_empty());
    }
}
