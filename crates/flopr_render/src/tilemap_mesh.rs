use crate::batch2d::Frustum2D;
use crate::types::Vertex;
use flopr_core::TileMap2D;
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

const CHUNK_SIZE: i32 = 16;

struct TileChunk {
    local_min: [f32; 2],
    local_max: [f32; 2],
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

struct CachedTileMap {
    fingerprint: u64,
    chunks: Vec<TileChunk>,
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
        let fp = tilemap_fingerprint(tm);
        let needs_rebuild = self
            .entries
            .get(&entity_id)
            .is_none_or(|c| c.fingerprint != fp);
        if needs_rebuild {
            let chunks = build_chunks(tm);
            self.entries.insert(
                entity_id,
                CachedTileMap {
                    fingerprint: fp,
                    chunks,
                },
            );
        }
        let Some(cached) = self.entries.get(&entity_id) else {
            return;
        };
        for chunk in &cached.chunks {
            if let Some(fr) = frustum {
                let c0 = model.transform_point3(Vec3::new(chunk.local_min[0], chunk.local_min[1], 0.0));
                let c1 = model.transform_point3(Vec3::new(chunk.local_max[0], chunk.local_min[1], 0.0));
                let c2 = model.transform_point3(Vec3::new(chunk.local_max[0], chunk.local_max[1], 0.0));
                let c3 = model.transform_point3(Vec3::new(chunk.local_min[0], chunk.local_max[1], 0.0));
                let min_x = c0.x.min(c1.x).min(c2.x).min(c3.x);
                let max_x = c0.x.max(c1.x).max(c2.x).max(c3.x);
                let min_y = c0.y.min(c1.y).min(c2.y).min(c3.y);
                let max_y = c0.y.max(c1.y).max(c2.y).max(c3.y);
                if !fr.intersects_aabb([min_x, min_y], [max_x, max_y]) {
                    continue;
                }
            }
            let base = vertices.len() as u32;
            for v in &chunk.vertices {
                let wp = model.transform_point3(Vec3::from_array(v.position));
                vertices.push(Vertex {
                    position: wp.to_array(),
                    normal: v.normal,
                    color: v.color,
                    lit: v.lit,
                    uv: v.uv,
                    shader_params: [0.0; 4],
                });
            }
            for &idx in &chunk.indices {
                indices.push(base + idx);
            }
        }
    }
}

fn tilemap_fingerprint(tm: &TileMap2D) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    tm.tile_size[0].to_bits().hash(&mut hasher);
    tm.tile_size[1].to_bits().hash(&mut hasher);
    tm.tileset.hash(&mut hasher);
    tm.sheet_grid.hash(&mut hasher);
    tm.tiles.len().hash(&mut hasher);
    for (coord, tid) in &tm.tiles {
        coord.hash(&mut hasher);
        tid.hash(&mut hasher);
    }
    hasher.finish()
}

fn build_chunks(tm: &TileMap2D) -> Vec<TileChunk> {
    let tw = tm.tile_size[0];
    let th = tm.tile_size[1];
    let has_tex = tm.tileset.as_ref().is_some_and(|t| !t.trim().is_empty());
    let cols = tm.sheet_grid[0].max(1);
    let rows = tm.sheet_grid[1].max(1);
    let total = cols * rows;
    let du = 1.0 / cols as f32;
    let dv = 1.0 / rows as f32;

    let mut grouped: HashMap<(i32, i32), Vec<((i32, i32), u32)>> = HashMap::new();
    for (&(col, row), &tile_id) in &tm.tiles {
        let cx = col.div_euclid(CHUNK_SIZE);
        let cy = row.div_euclid(CHUNK_SIZE);
        grouped.entry((cx, cy)).or_default().push(((col, row), tile_id));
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

            let (uvs, color) = if has_tex {
                let f = tile_id % total;
                let cx = f % cols;
                let cy = f / cols;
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
                    palette[(tile_id as usize) % palette.len()],
                )
            };

            let base = vertices.len() as u32;
            let pts = [
                [x0, y0, 0.0],
                [x1, y0, 0.0],
                [x1, y1, 0.0],
                [x0, y1, 0.0],
            ];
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
