use crate::batch2d::Frustum2D;
use crate::types::Vertex;
use flopr_core::TileMap2D;
use glam::{Mat4, Vec3};
use std::collections::{BTreeMap, HashMap};

const CHUNK_SIZE: i32 = 16;

struct TileChunk {
    local_min: [f32; 2],
    local_max: [f32; 2],
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

type Cell = ((i32, i32), u32);

#[derive(Clone, Copy, Default, PartialEq)]
struct TileLayout {
    size: [f32; 2],
    grid: [u32; 2],
    textured: bool,
}

#[derive(Default)]
struct CachedTileMap {
    layout: TileLayout,
    cells: Vec<Cell>,
    chunks: Vec<TileChunk>,
}

impl CachedTileMap {
    // TileMap2D permits direct edits, so a pointer, length or scene generation is not
    // a valid cache key. Keep the exact, ordered contents of the current window.
    fn sync<'a>(
        &mut self,
        layout: TileLayout,
        tiles: impl Iterator<Item = (&'a (i32, i32), &'a u32)> + Clone,
    ) {
        let cells = tiles.map(|(&coord, &id)| (coord, id));
        if self.layout == layout && self.cells.iter().copied().eq(cells.clone()) {
            return;
        }
        self.layout = layout;
        self.cells.clear();
        self.cells.extend(cells);
        self.chunks = build_chunks(layout, &self.cells);
    }

    fn refresh(&mut self, tm: &TileMap2D, model: Mat4, frustum: Option<Frustum2D>) {
        let layout = TileLayout {
            size: tm.tile_size,
            grid: tm.sheet_grid.map(|n| n.max(1)),
            textured: tm.tileset.as_ref().is_some_and(|t| !t.trim().is_empty()),
        };
        let Some([x0, x1, y0, y1]) = frustum.and_then(|fr| chunk_window(fr, model, tm.tile_size))
        else {
            self.sync(layout, tm.tiles.iter());
            return;
        };

        // BTreeMap keys are (column, row). Never walk a huge mostly empty column interval.
        if x1.abs_diff(x0) as usize >= tm.tiles.len() / 8 {
            let tiles = tm
                .tiles
                .range((x0, i32::MIN)..=(x1, i32::MAX))
                .filter(|&(&(_, y), _)| (y0..=y1).contains(&y));
            self.sync(layout, tiles);
        } else {
            let tiles = (x0..=x1).flat_map(|x| tm.tiles.range((x, y0)..=(x, y1)));
            self.sync(layout, tiles);
        }
    }
}

// Quantize the viewport to whole chunks to avoid rebuilding on sub-tile camera motion.
// Rotated, sheared or degenerate transforms keep the full-map + world AABB path.
fn chunk_window(fr: Frustum2D, model: Mat4, size: [f32; 2]) -> Option<[i32; 4]> {
    if model.x_axis.y != 0.0 || model.y_axis.x != 0.0 {
        return None;
    }
    let span = |axis: usize, scale: f32| -> Option<(i32, i32)> {
        let origin = f64::from(model.w_axis[axis]);
        let step = f64::from(scale) * f64::from(size[axis]);
        let a = (f64::from(fr.min[axis]) - origin) / step;
        let b = (f64::from(fr.max[axis]) - origin) / step;
        if !a.is_finite() || !b.is_finite() || !step.is_finite() {
            return None;
        }
        // Cover rounding in (cell * tile_size + tile_size) * scale + translation.
        let margin = (a.abs().max(b.abs()) + 1.0) * f64::from(f32::EPSILON) * 8.0;
        let first = (a.min(b) - margin).floor() as i32;
        let last = (a.max(b) + margin).floor() as i32;
        Some((
            first.div_euclid(CHUNK_SIZE) * CHUNK_SIZE,
            last.div_euclid(CHUNK_SIZE) * CHUNK_SIZE + (CHUNK_SIZE - 1),
        ))
    };
    let (x0, x1) = span(0, model.x_axis.x)?;
    let (y0, y1) = span(1, model.y_axis.y)?;
    Some([x0, x1, y0, y1])
}

#[derive(Default)]
pub(crate) struct TileMapChunkCache {
    entries: HashMap<u64, CachedTileMap>,
}

impl TileMapChunkCache {
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn push_tilemap_visible(
        &mut self,
        entity_id: u64,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        model: Mat4,
        tm: &TileMap2D,
        frustum: Option<Frustum2D>,
    ) {
        let cached = self.entries.entry(entity_id).or_default();
        cached.refresh(tm, model, frustum);
        for chunk in &cached.chunks {
            if let Some(fr) = frustum {
                let c0 =
                    model.transform_point3(Vec3::new(chunk.local_min[0], chunk.local_min[1], 0.0));
                let c1 =
                    model.transform_point3(Vec3::new(chunk.local_max[0], chunk.local_min[1], 0.0));
                let c2 =
                    model.transform_point3(Vec3::new(chunk.local_max[0], chunk.local_max[1], 0.0));
                let c3 =
                    model.transform_point3(Vec3::new(chunk.local_min[0], chunk.local_max[1], 0.0));
                let min_x = c0.x.min(c1.x).min(c2.x).min(c3.x);
                let max_x = c0.x.max(c1.x).max(c2.x).max(c3.x);
                let min_y = c0.y.min(c1.y).min(c2.y).min(c3.y);
                let max_y = c0.y.max(c1.y).max(c2.y).max(c3.y);
                if !fr.intersects_aabb([min_x, min_y], [max_x, max_y]) {
                    continue;
                }
            }
            let base = vertices.len() as u32;
            if model == Mat4::IDENTITY {
                vertices.extend_from_slice(&chunk.vertices);
            } else {
                vertices.extend(chunk.vertices.iter().map(|v| {
                    Vertex {
                        position: model
                            .transform_point3(Vec3::from_array(v.position))
                            .to_array(),
                        ..*v
                    }
                }));
            }
            indices.extend(chunk.indices.iter().map(|&idx| base + idx));
        }
    }
}

fn build_chunks(layout: TileLayout, cells: &[Cell]) -> Vec<TileChunk> {
    let [tw, th] = layout.size;
    let [cols, rows] = layout.grid;
    let du = 1.0 / cols as f32;
    let dv = 1.0 / rows as f32;

    let mut grouped: BTreeMap<(i32, i32), Vec<Cell>> = BTreeMap::new();
    for &((col, row), tile_id) in cells {
        let cx = col.div_euclid(CHUNK_SIZE);
        let cy = row.div_euclid(CHUNK_SIZE);
        grouped
            .entry((cx, cy))
            .or_default()
            .push(((col, row), tile_id));
    }

    let mut chunks = Vec::with_capacity(grouped.len());
    for (_, list) in grouped {
        let mut vertices = Vec::with_capacity(list.len() * 4);
        let mut indices = Vec::with_capacity(list.len() * 6);
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for ((col_idx, row_idx), tile_id) in list {
            let x0 = col_idx as f32 * tw;
            let y0 = row_idx as f32 * th;
            let x1 = x0 + tw;
            let y1 = y0 + th;
            min_x = min_x.min(x0).min(x1);
            max_x = max_x.max(x0).max(x1);
            min_y = min_y.min(y0).min(y1);
            max_y = max_y.max(y0).max(y1);

            let (uvs, color) = if layout.textured {
                let cx = tile_id % cols;
                let cy = (tile_id / cols) % rows;
                let u0 = cx as f32 * du;
                let u1 = u0 + du;
                let v0 = cy as f32 * dv;
                let v1 = v0 + dv;
                (
                    [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
                    [1.0, 1.0, 1.0, 1.0],
                )
            } else {
                let palette = [
                    [0.32, 0.48, 0.62, 1.0],
                    [0.44, 0.56, 0.36, 1.0],
                    [0.58, 0.42, 0.34, 1.0],
                    [0.50, 0.42, 0.62, 1.0],
                    [0.64, 0.56, 0.30, 1.0],
                    [0.36, 0.60, 0.56, 1.0],
                ];
                (
                    [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
                    crate::types::srgb_rgba_to_linear(palette[(tile_id as usize) % palette.len()]),
                )
            };

            let base = vertices.len() as u32;
            let pts = [[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]];
            for i in 0..4 {
                vertices.push(Vertex {
                    position: pts[i],
                    normal: [0.0, 0.0, 1.0],
                    color,
                    lit: 0.0,
                    uv: uvs[i],
                    shader_params: [0.0; 4],
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        chunks.push(TileChunk {
            local_min: [min_x, min_y],
            local_max: [max_x, max_y],
            vertices,
            indices,
        });
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(
        cache: &mut TileMapChunkCache,
        tm: &TileMap2D,
        model: Mat4,
        fr: Frustum2D,
    ) -> Vec<Vertex> {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        cache.push_tilemap_visible(1, &mut vertices, &mut indices, model, tm, Some(fr));
        assert_eq!(indices.len(), vertices.len() / 4 * 6);
        for (i, quad) in indices.chunks_exact(6).enumerate() {
            let b = i as u32 * 4;
            assert_eq!(quad, [b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        vertices
    }

    #[test]
    fn camera_cache_tracks_direct_edits_pan_and_eviction() {
        let mut tm = TileMap2D {
            tile_size: [1.0; 2],
            tileset: Some("atlas.png".into()),
            sheet_grid: [2, 1],
            ..Default::default()
        };
        tm.fill_rect((-128, -128), (127, 127), Some(0));
        let mut cache = TileMapChunkCache::default();
        let view = Frustum2D {
            min: [0.2; 2],
            max: [15.8; 2],
        };
        let first = draw(&mut cache, &tm, Mat4::IDENTITY, view);
        assert_eq!(cache.entries[&1].cells.len(), 256);
        assert_eq!(first.len(), 256 * 4);
        assert_eq!(first[0].uv, [0.0, 1.0]);
        tm.tiles.insert((0, 0), 1);
        tm.tiles.insert((-16, -16), 1);
        let edited = draw(&mut cache, &tm, Mat4::IDENTITY, view);
        assert_eq!(edited[0].uv, [0.5, 1.0]);
        let pan = Frustum2D {
            min: [-15.8; 2],
            max: [-0.2; 2],
        };
        let panned = draw(&mut cache, &tm, Mat4::IDENTITY, pan);
        assert_eq!(panned[0].position, [-16.0, -16.0, 0.0]);
        assert_eq!(panned[0].uv, [0.5, 1.0]);
        tm.tiles.clear();
        assert!(draw(&mut cache, &tm, Mat4::IDENTITY, view).is_empty());
        assert!(cache.entries[&1].chunks.is_empty());
    }

    #[test]
    fn transformed_edges_and_sparse_extreme_ranges_keep_tiles() {
        let mut tm = TileMap2D {
            tile_size: [1.0; 2],
            ..Default::default()
        };
        tm.tiles.insert((15, -1), 0);
        tm.tiles.insert((16, -1), 1);
        tm.tiles.insert((i32::MIN, 0), 0);
        tm.tiles.insert((i32::MAX, 0), 0);
        let mut cache = TileMapChunkCache::default();
        let mirrored = Mat4::from_translation(Vec3::new(32.0, 2.0, 0.0))
            * Mat4::from_scale(Vec3::new(-2.0, 2.0, 1.0));
        let edge = Frustum2D {
            min: [0.0, 0.0],
            max: [0.2, 0.2],
        };
        let verts = draw(&mut cache, &tm, mirrored, edge);
        assert_eq!(verts.len(), 8);
        assert_eq!(verts[0].position, [2.0, 0.0, 0.0]);
        let wide = Frustum2D {
            min: [-1e20; 2],
            max: [1e20; 2],
        };
        assert_eq!(draw(&mut cache, &tm, Mat4::IDENTITY, wide).len(), 16);
        let rotated = Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let view = Frustum2D {
            min: [-0.1, 15.0],
            max: [1.1, 17.0],
        };
        assert_eq!(draw(&mut cache, &tm, rotated, view).len(), 8);
    }

    #[test]
    fn tile_layout_updates_and_oversized_sheet_does_not_overflow() {
        let mut tm = TileMap2D {
            tile_size: [1.0; 2],
            sheet_grid: [65536, 65536],
            tileset: Some("atlas.png".into()),
            ..Default::default()
        };
        tm.tiles.insert((0, 0), 65537);
        let mut cache = TileMapChunkCache::default();
        let view = Frustum2D {
            min: [-1.0; 2],
            max: [1.0; 2],
        };
        let v = draw(&mut cache, &tm, Mat4::IDENTITY, view);
        assert_eq!(v[0].uv, [1.0 / 65536.0, 2.0 / 65536.0]);
        tm.sheet_grid = [2, 1];
        tm.tile_size = [3.0; 2];
        let v = draw(&mut cache, &tm, Mat4::IDENTITY, view);
        assert_eq!(v[0].uv, [0.5, 1.0]);
        assert_eq!(v[2].position, [3.0, 3.0, 0.0]);
        tm.tileset = None;
        let v = draw(&mut cache, &tm, Mat4::IDENTITY, view);
        assert_eq!(v[0].uv, [0.0, 1.0]);
        assert_eq!(
            v[0].color,
            crate::types::srgb_rgba_to_linear([0.36, 0.60, 0.56, 1.0])
        );
    }

    #[test]
    #[ignore = "CPU microbenchmark; run with --ignored --nocapture"]
    fn tilemap_static_camera_workload() {
        let mut tm = TileMap2D {
            tile_size: [32.0; 2],
            ..Default::default()
        };
        tm.fill_rect((-128, -128), (127, 127), Some(1));
        let frustum = Some(Frustum2D {
            min: [-320.0, -180.0],
            max: [320.0, 180.0],
        });
        let mut cache = TileMapChunkCache::default();
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut frame = || {
            vertices.clear();
            indices.clear();
            cache.push_tilemap_visible(
                1,
                &mut vertices,
                &mut indices,
                Mat4::IDENTITY,
                std::hint::black_box(&tm),
                frustum,
            );
            std::hint::black_box((&vertices, &indices));
            assert_eq!(indices.len(), 4 * 16 * 16 * 6);
        };
        frame();
        let start = std::time::Instant::now();
        for _ in 0..100 {
            frame();
        }
        eprintln!(
            "100 warm 640x360 frames on 65,536 tiles: {:?}",
            start.elapsed()
        );
    }
}
