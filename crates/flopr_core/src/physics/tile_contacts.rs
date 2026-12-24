use super::TileMap2D;

pub(super) type Candidate = (f32, i32, i32, [f32; 2]);

/// Traverse occupied rows in the map's lexicographic (column, row) order.
/// Stable distance ties must resolve in that same order for consistent seams.
pub(super) fn candidates(
    map: &TileMap2D,
    origin: [f32; 2],
    [tw, th]: [f32; 2],
    center: [f32; 2],
    body_he: [f32; 2],
    out: &mut Vec<Candidate>,
) {
    out.clear();
    let bounds = |i: usize, size: f32| {
        let lo = ((center[i] - body_he[i] - origin[i]) / size).floor() as i32;
        let hi = ((center[i] + body_he[i] - origin[i]) / size).floor() as i32;
        (lo.saturating_sub(1), hi.saturating_add(1))
    };
    let (left, right) = bounds(0, tw);
    let (bottom, top) = bounds(1, th);
    if left > right || bottom > top {
        return;
    }
    let mut visit = |col: i32, row: i32, tile: u32| {
        if !map.is_tile_solid(tile) {
            return;
        }
        let tx = origin[0] + (col as f32 + 0.5) * tw;
        let ty = origin[1] + (row as f32 + 0.5) * th;
        let dx = center[0] - tx;
        let dy = center[1] - ty;
        if dx.abs() < body_he[0] + tw * 0.5 && dy.abs() < body_he[1] + th * 0.5 {
            out.push((dx * dx + dy * dy, col, row, [tx, ty]));
        }
    };
    let width = i64::from(right) - i64::from(left) + 1;
    if width > map.tiles.len() as i64 {
        // A very wide collider should never scan billions of empty columns.
        for (&(col, row), &tile) in map.tiles.range((left, bottom)..=(right, top)) {
            if (bottom..=top).contains(&row) {
                visit(col, row, tile);
            }
        }
    } else {
        for col in left..=right {
            for (&(_, row), &tile) in map.tiles.range((col, bottom)..=(col, top)) {
                visit(col, row, tile);
            }
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_maps_skip_empty_cells_and_keep_distance_ties_in_column_order() {
        let mut map = TileMap2D::default();
        map.solid_tiles.insert(3);
        map.tiles.insert((-1, 0), 3);
        map.tiles.insert((0, -1), 3);
        map.tiles.insert((0, 0), 0);
        map.tiles.insert((1, 1_000), 3);
        let mut out = Vec::new();
        for half in [[1.0; 2], [1e30, 1.0]] {
            candidates(&map, [0.0; 2], [10.0; 2], [0.0; 2], half, &mut out);
            assert_eq!(
                out,
                [(50.0, -1, 0, [-5.0, 5.0]), (50.0, 0, -1, [5.0, -5.0])]
            );
        }
    }
}
