//! Deterministic broad phase for the ordered, single-pass 2D contact solver.

use super::ColliderBody;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
struct Cells {
    min: (i32, i32),
    max: (i32, i32),
}

impl Cells {
    fn new(body: &ColliderBody, inv_cell: f32) -> Self {
        let [x, y] = body.center();
        let [hx, hy] = body.aabb_half_extents();
        let cell = |p: f32| (p * inv_cell).floor() as i32;
        Self {
            min: (cell(x - hx), cell(y - hy)),
            max: (cell(x + hx), cell(y + hy)),
        }
    }

    fn large(self) -> bool {
        let width = i64::from(self.max.0) - i64::from(self.min.0) + 1;
        let height = i64::from(self.max.1) - i64::from(self.min.1) + 1;
        width.saturating_mul(height) > 64
    }

    fn first_shared(self, other: Self) -> (i32, i32) {
        (self.min.0.max(other.min.0), self.min.1.max(other.min.1))
    }
}

pub(super) fn contact_pairs(
    bodies: &[ColliderBody],
    fast_filter: Option<(&HashSet<u64>, bool)>,
) -> Vec<(usize, usize)> {
    let mut order = Vec::with_capacity(bodies.len());
    let mut drivers = Vec::new();
    let mut sum_ext = 0.0;
    for (i, body) in bodies.iter().enumerate() {
        let he = body.aabb_half_extents();
        sum_ext += he[0].max(he[1]);
        if body.layer == 0 || body.mask == 0 {
            continue;
        }
        // Every eligible pair has at least one driver: a dynamic body or
        // trigger normally, and a fast body during a CCD substep.
        let driver = match fast_filter {
            Some((fast, true)) => fast.contains(&body.id),
            Some((fast, false)) if fast.contains(&body.id) => continue,
            _ => !body.is_static || body.is_trigger,
        };
        if driver {
            drivers.push(i);
        } else {
            order.push(i);
        }
    }
    if drivers.is_empty() {
        return Vec::new();
    }
    let first_driver = order.len();
    order.extend(drivers);

    let cell_size = ((sum_ext / bodies.len() as f32) * 2.5).clamp(32.0, 256.0);
    let inv_cell = 1.0 / cell_size;
    let spans: Vec<_> = bodies.iter().map(|b| Cells::new(b, inv_cell)).collect();
    let mut grid: HashMap<_, Vec<usize>> = HashMap::with_capacity(order.len());
    let mut large = Vec::new();
    let mut pairs = Vec::new();
    for (rank, &i) in order.iter().enumerate() {
        let driver = rank >= first_driver;
        let mut emit = |j: usize| {
            let (a, b) = (&bodies[i], &bodies[j]);
            if (a.layer & b.mask) != 0
                && (b.layer & a.mask) != 0
                && (!a.is_static || !b.is_static || a.is_trigger || b.is_trigger)
            {
                pairs.push((i.min(j), i.max(j)));
            }
        };
        let span = spans[i];
        if span.large() {
            if driver {
                for &j in &order[..rank] {
                    emit(j);
                }
            }
            large.push(i);
            continue;
        }
        if driver {
            for &j in &large {
                emit(j);
            }
        }
        for x in span.min.0..=span.max.0 {
            for y in span.min.1..=span.max.1 {
                let bucket = grid.entry((x, y)).or_default();
                if driver {
                    for &j in bucket.iter() {
                        // Only the first shared cell owns this pair, even for
                        // overlapping OBBs that span many cells.
                        if span.first_shared(spans[j]) == (x, y) {
                            emit(j);
                        }
                    }
                }
                bucket.push(i);
            }
        }
    }

    // Earlier corrections can move a body into a later contact. Preserve
    // the existing entity-ID order and defer precise AABB tests to the solver.
    pairs.sort_unstable();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColliderShape2D;

    fn body(id: u64) -> ColliderBody {
        let n = id as f32;
        let (sin, cos) = n.sin_cos();
        ColliderBody {
            id,
            pos: [(n * 237.0) % 700.0 - 350.0, (n * 137.0) % 600.0 - 300.0],
            offset: [2.0, -3.0],
            shape: ColliderShape2D::Box,
            half_extents: if id % 29 == 0 {
                [6000.0, 130.0]
            } else {
                [n % 70.0 + 1.0, 100.0]
            },
            radius: 0.0,
            cos,
            sin,
            is_rotated: id % 5 == 0,
            is_static: id % 3 != 0,
            is_trigger: id % 4 == 0,
            is_one_way: false,
            restitution: 0.0,
            mass: 1.0,
            friction: 0.0,
            layer: 1 << (id % 3),
            mask: (id % 8) as u32,
        }
    }

    #[test]
    fn pairs_match_brute_force_for_mixed_layers_triggers_and_ccd() {
        let bodies: Vec<_> = (1..=140).map(body).collect();
        let sum: f32 = bodies
            .iter()
            .map(|b| {
                let [x, y] = b.aabb_half_extents();
                x.max(y)
            })
            .sum();
        let inv = 1.0 / ((sum / bodies.len() as f32) * 2.5).clamp(32.0, 256.0);
        let fast: HashSet<_> = (1..=140).filter(|id| id % 6 == 0).collect();
        for filter in [None, Some((&fast, false)), Some((&fast, true))] {
            let mut reference = Vec::new();
            for (i, a) in bodies.iter().enumerate() {
                for (j, b) in bodies.iter().enumerate().skip(i + 1) {
                    if (a.mask & b.layer) == 0
                        || (b.mask & a.layer) == 0
                        || (a.is_static && b.is_static && !a.is_trigger && !b.is_trigger)
                    {
                        continue;
                    }
                    if let Some((ids, include)) = filter
                        && (ids.contains(&a.id) || ids.contains(&b.id)) != include
                    {
                        continue;
                    }
                    let (u, v) = (Cells::new(a, inv), Cells::new(b, inv));
                    if u.large()
                        || v.large()
                        || (u.min.0 <= v.max.0
                            && u.max.0 >= v.min.0
                            && u.min.1 <= v.max.1
                            && u.max.1 >= v.min.1)
                    {
                        reference.push((i, j));
                    }
                }
            }
            assert!(!reference.is_empty());
            assert_eq!(contact_pairs(&bodies, filter), reference);
        }
    }

    #[test]
    fn huge_spans_use_one_pair_instead_of_overflowing_the_grid() {
        let mut a = body(3);
        a.mask = u32::MAX;
        a.half_extents = [1.0e20; 2];
        let mut b = body(4);
        b.mask = u32::MAX;
        b.half_extents = [1.0e20; 2];
        assert_eq!(contact_pairs(&[a, b], None), [(0, 1)]);
    }
}
