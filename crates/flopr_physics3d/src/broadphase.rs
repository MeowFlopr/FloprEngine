use crate::shapes::Aabb3D;
use std::collections::{HashMap, HashSet};

pub fn broadphase_pairs(aabbs: &[Aabb3D]) -> Vec<(usize, usize)> {
    let cell = 4.0_f32;
    let inv = 1.0 / cell;
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();

    for (idx, box3) in aabbs.iter().enumerate() {
        let min_x = (box3.min.x * inv).floor() as i32;
        let max_x = (box3.max.x * inv).floor() as i32;
        let min_y = (box3.min.y * inv).floor() as i32;
        let max_y = (box3.max.y * inv).floor() as i32;
        let min_z = (box3.min.z * inv).floor() as i32;
        let max_z = (box3.max.z * inv).floor() as i32;
        if (max_x - min_x) * (max_y - min_y) * (max_z - min_z) > 64 {
            for other in 0..aabbs.len() {
                if other != idx && aabbs[idx].intersects(&aabbs[other]) {
                    grid.entry((i32::MAX, i32::MAX, i32::MAX)).or_default().push(idx);
                    break;
                }
            }
            continue;
        }
        for x in min_x..=max_x {
            for y in min_y..=max_y {
                for z in min_z..=max_z {
                    grid.entry((x, y, z)).or_default().push(idx);
                }
            }
        }
    }

    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let big_list = grid.remove(&(i32::MAX, i32::MAX, i32::MAX)).unwrap_or_default();
    for big in big_list {
        for other in 0..aabbs.len() {
            if big == other {
                continue;
            }
            let pair = if big < other { (big, other) } else { (other, big) };
            if seen.insert(pair) && aabbs[pair.0].intersects(&aabbs[pair.1]) {
                pairs.push(pair);
            }
        }
    }
    for bucket in grid.values() {
        if bucket.len() < 2 {
            continue;
        }
        for i in 0..bucket.len() {
            for j in (i + 1)..bucket.len() {
                let a = bucket[i];
                let b = bucket[j];
                let pair = if a < b { (a, b) } else { (b, a) };
                if seen.insert(pair) && aabbs[pair.0].intersects(&aabbs[pair.1]) {
                    pairs.push(pair);
                }
            }
        }
    }
    pairs
}
