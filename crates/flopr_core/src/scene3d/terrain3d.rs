use crate::scene3d::mesh_data::{MeshData3D, MeshVertex3D, compute_aabb};
use glam::Vec3;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_width() -> f32 {
    80.0
}

fn default_height_scale() -> f32 {
    10.0
}

fn default_res() -> u32 {
    64
}

fn default_seed() -> u32 {
    42
}

fn default_noise_freq() -> f32 {
    0.035
}

fn default_octaves() -> u8 {
    4
}

fn default_uv_tile() -> f32 {
    16.0
}

fn default_blend() -> f32 {
    4.0
}

fn default_low_color() -> [f32; 3] {
    [0.28, 0.44, 0.22]
}

fn default_mid_color() -> [f32; 3] {
    [0.38, 0.50, 0.26]
}

fn default_slope_color() -> [f32; 3] {
    [0.44, 0.41, 0.37]
}

fn default_high_color() -> [f32; 3] {
    [0.84, 0.87, 0.90]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TerrainPreset3D {
    Flat,
    #[default]
    RollingHills,
    AlpineValley,
    Island,
    Canyon,
    Mesa,
}

impl TerrainPreset3D {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "flat" => Some(Self::Flat),
            "rolling_hills" | "rollinghills" | "hills" => Some(Self::RollingHills),
            "alpine_valley" | "alpinevalley" | "valley" | "alpine" => Some(Self::AlpineValley),
            "island" => Some(Self::Island),
            "canyon" | "gorge" => Some(Self::Canyon),
            "mesa" | "plateau" => Some(Self::Mesa),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::RollingHills => "rolling_hills",
            Self::AlpineValley => "alpine_valley",
            Self::Island => "island",
            Self::Canyon => "canyon",
            Self::Mesa => "mesa",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TerrainFlattenZone {
    #[serde(default)]
    pub center: [f32; 2],
    #[serde(default = "default_blend")]
    pub radius: f32,
    #[serde(default)]
    pub height: f32,
    #[serde(default = "default_blend")]
    pub blend: f32,
}

impl Default for TerrainFlattenZone {
    fn default() -> Self {
        Self {
            center: [0.0, 0.0],
            radius: 6.0,
            height: 0.0,
            blend: 4.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Terrain3D {
    #[serde(default = "default_width")]
    pub width: f32,
    #[serde(default = "default_width")]
    pub depth: f32,
    #[serde(default = "default_height_scale")]
    pub height_scale: f32,
    #[serde(default = "default_res")]
    pub resolution_x: u32,
    #[serde(default = "default_res")]
    pub resolution_z: u32,
    #[serde(default = "default_seed")]
    pub seed: u32,
    #[serde(default)]
    pub preset: TerrainPreset3D,
    #[serde(default = "default_noise_freq")]
    pub noise_frequency: f32,
    #[serde(default = "default_octaves")]
    pub octaves: u8,
    #[serde(default = "default_uv_tile")]
    pub uv_tile: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flatten_zones: Vec<TerrainFlattenZone>,
    #[serde(default = "default_low_color")]
    pub low_color: [f32; 3],
    #[serde(default = "default_mid_color")]
    pub mid_color: [f32; 3],
    #[serde(default = "default_slope_color")]
    pub slope_color: [f32; 3],
    #[serde(default = "default_high_color")]
    pub high_color: [f32; 3],
    #[serde(default = "default_true")]
    pub cast_shadows: bool,
    #[serde(default = "default_true")]
    pub receive_shadows: bool,
    #[serde(default = "default_true")]
    pub collider: bool,
}

impl Default for Terrain3D {
    fn default() -> Self {
        Self {
            width: default_width(),
            depth: default_width(),
            height_scale: default_height_scale(),
            resolution_x: default_res(),
            resolution_z: default_res(),
            seed: default_seed(),
            preset: TerrainPreset3D::RollingHills,
            noise_frequency: default_noise_freq(),
            octaves: default_octaves(),
            uv_tile: default_uv_tile(),
            flatten_zones: Vec::new(),
            low_color: default_low_color(),
            mid_color: default_mid_color(),
            slope_color: default_slope_color(),
            high_color: default_high_color(),
            cast_shadows: true,
            receive_shadows: true,
            collider: true,
        }
    }
}

#[inline]
fn fnv1a_bytes(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

#[inline]
fn hash_2d(ix: i32, iz: i32, seed: u32) -> f32 {
    let mut x = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iz as u32).wrapping_mul(668_265_263))
        ^ seed.wrapping_mul(1_442_695_041);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn srgb_to_linear_c(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn value_noise_2d(x: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep01(x - ix as f32);
    let fz = smoothstep01(z - iz as f32);
    let a = hash_2d(ix, iz, seed);
    let b = hash_2d(ix + 1, iz, seed);
    let c = hash_2d(ix, iz + 1, seed);
    let d = hash_2d(ix + 1, iz + 1, seed);
    lerp(lerp(a, b, fx), lerp(c, d, fx), fz)
}

fn fbm_2d(x: f32, z: f32, octaves: u8, seed: u32) -> f32 {
    let count = octaves.clamp(1, 8);
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut fx = x;
    let mut fz = z;
    for i in 0..count {
        sum += amp * value_noise_2d(fx, fz, seed.wrapping_add(i as u32 * 7919));
        norm += amp;
        amp *= 0.5;
        let nx = fx * 2.02 - fz * 0.41 + 11.3;
        let nz = fx * 0.41 + fz * 2.02 - 7.9;
        fx = nx;
        fz = nz;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

fn ridged_fbm(x: f32, z: f32, octaves: u8, seed: u32) -> f32 {
    let count = octaves.clamp(1, 8);
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut fx = x;
    let mut fz = z;
    for i in 0..count {
        let n = value_noise_2d(fx, fz, seed.wrapping_add(i as u32 * 5381));
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        sum += amp * (ridge * ridge);
        norm += amp;
        amp *= 0.5;
        fx *= 2.07;
        fz *= 2.07;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

impl Terrain3D {
    pub fn cache_key(&self) -> u64 {
        let mut h = 0xCBF2_9CE4_8422_2325_u64;
        for f in [
            self.width,
            self.depth,
            self.height_scale,
            self.noise_frequency,
            self.uv_tile,
        ] {
            fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
        }
        fnv1a_bytes(&mut h, &self.resolution_x.to_le_bytes());
        fnv1a_bytes(&mut h, &self.resolution_z.to_le_bytes());
        fnv1a_bytes(&mut h, &self.seed.to_le_bytes());
        fnv1a_bytes(&mut h, &[self.octaves, self.preset as u8]);
        fnv1a_bytes(&mut h, &(self.flatten_zones.len() as u64).to_le_bytes());
        for z in &self.flatten_zones {
            for f in [z.center[0], z.center[1], z.radius, z.height, z.blend] {
                fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
            }
        }
        for c in [
            self.low_color,
            self.mid_color,
            self.slope_color,
            self.high_color,
        ] {
            for f in c {
                fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
            }
        }
        h
    }

    pub fn sample_height_local(&self, x: f32, z: f32) -> f32 {
        let half_w = (self.width * 0.5).max(0.5);
        let half_d = (self.depth * 0.5).max(0.5);
        let freq = self.noise_frequency.max(0.001);
        let n = fbm_2d(x * freq, z * freq, self.octaves, self.seed);
        let rx = x / half_w;
        let rz = z / half_d;
        let rad = (rx * rx + rz * rz).sqrt();

        let mut h = match self.preset {
            TerrainPreset3D::Flat => 0.0,
            TerrainPreset3D::RollingHills => (n - 0.38) * self.height_scale,
            TerrainPreset3D::AlpineValley => {
                let rim = smoothstep01((rad - 0.34) / 0.62);
                let ridge = ridged_fbm(x * freq * 1.15, z * freq * 1.15, self.octaves, self.seed ^ 0xA511);
                let foothills = (n - 0.45).max(0.0) * 0.22;
                let mountain = rim.powf(1.35) * (0.42 + ridge * 0.78);
                (foothills + mountain) * self.height_scale
            }
            TerrainPreset3D::Island => {
                let falloff = 1.0 - smoothstep01((rad - 0.35) / 0.65);
                let shore = (falloff * (0.5 + n * 0.75) - 0.18) * self.height_scale;
                shore
            }
            TerrainPreset3D::Canyon => {
                let channel = (rx + (n - 0.5) * 0.35).abs();
                let walls = smoothstep01((channel - 0.14) / 0.45);
                let steps = ((walls * 4.0).floor() + smoothstep01((walls * 4.0).fract())) / 4.0;
                (steps * (0.75 + n * 0.35) - 0.35) * self.height_scale
            }
            TerrainPreset3D::Mesa => {
                let raw = n.clamp(0.0, 1.0);
                let tiers = 3.0;
                let stepped = ((raw * tiers).floor() + smoothstep01(((raw * tiers).fract() - 0.25) / 0.5)) / tiers;
                (stepped - 0.2) * self.height_scale
            }
        };

        for zone in &self.flatten_zones {
            let dx = x - zone.center[0];
            let dz = z - zone.center[1];
            let d = (dx * dx + dz * dz).sqrt();
            let r = zone.radius.max(0.01);
            let b = zone.blend.max(0.01);
            if d <= r {
                h = zone.height;
            } else if d < r + b {
                let t = 1.0 - smoothstep01((d - r) / b);
                h = lerp(h, zone.height, t);
            }
        }
        h
    }

    pub fn local_aabb(&self) -> ([f32; 3], [f32; 3]) {
        let half_w = (self.width * 0.5).max(0.5);
        let half_d = (self.depth * 0.5).max(0.5);
        let rx = self.resolution_x.clamp(4, 192);
        let rz = self.resolution_z.clamp(4, 192);
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for iz in 0..=rz {
            let v = iz as f32 / rz as f32;
            let z = lerp(-half_d, half_d, v);
            for ix in 0..=rx {
                let u = ix as f32 / rx as f32;
                let x = lerp(-half_w, half_w, u);
                let y = self.sample_height_local(x, z);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        if !min_y.is_finite() || !max_y.is_finite() {
            min_y = 0.0;
            max_y = 0.0;
        }
        ([-half_w, min_y, -half_d], [half_w, max_y, half_d])
    }
}

pub fn build_terrain_mesh(t: &Terrain3D) -> MeshData3D {
    let w = t.width.max(1.0);
    let d = t.depth.max(1.0);
    let half_w = w * 0.5;
    let half_d = d * 0.5;
    let rx = t.resolution_x.clamp(4, 192);
    let rz = t.resolution_z.clamp(4, 192);
    let stride = (rx + 1) as usize;
    let cols = stride;
    let rows = (rz + 1) as usize;

    let mut heights = Vec::with_capacity(cols * rows);
    for iz in 0..rows {
        let v = iz as f32 / rz as f32;
        let z = lerp(-half_d, half_d, v);
        for ix in 0..cols {
            let u = ix as f32 / rx as f32;
            let x = lerp(-half_w, half_w, u);
            heights.push(t.sample_height_local(x, z));
        }
    }

    let mut min_h = f32::INFINITY;
    let mut max_h = f32::NEG_INFINITY;
    for &h in &heights {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
    }
    let h_span = (max_h - min_h).max(0.01);
    let dx_step = w / rx as f32;
    let dz_step = d / rz as f32;

    let mut vertices = Vec::with_capacity(cols * rows);
    for iz in 0..rows {
        let v = iz as f32 / rz as f32;
        let z = lerp(-half_d, half_d, v);
        let izm = iz.saturating_sub(1);
        let izp = (iz + 1).min(rows - 1);
        let dz_span = ((izp - izm) as f32 * dz_step).max(0.001);

        for ix in 0..cols {
            let u = ix as f32 / rx as f32;
            let x = lerp(-half_w, half_w, u);
            let ixm = ix.saturating_sub(1);
            let ixp = (ix + 1).min(cols - 1);
            let dx_span = ((ixp - ixm) as f32 * dx_step).max(0.001);

            let y = heights[iz * stride + ix];
            let hl = heights[iz * stride + ixm];
            let hr = heights[iz * stride + ixp];
            let hb = heights[izm * stride + ix];
            let hf = heights[izp * stride + ix];
            let n = Vec3::new((hl - hr) / dx_span, 1.0, (hb - hf) / dz_span).normalize_or_zero();
            let n = if n.length_squared() < 1e-6 { Vec3::Y } else { n };

            let raw_t = Vec3::X - n * n.x;
            let tan = if raw_t.length_squared() > 1e-6 {
                raw_t.normalize()
            } else {
                Vec3::X
            };

            let h_norm = ((y - min_h) / h_span).clamp(0.0, 1.0);
            let base_col = if h_norm < 0.45 {
                lerp3(t.low_color, t.mid_color, h_norm / 0.45)
            } else if h_norm < 0.78 {
                lerp3(t.mid_color, t.high_color, ((h_norm - 0.45) / 0.33) * 0.65)
            } else {
                lerp3(t.mid_color, t.high_color, 0.65 + ((h_norm - 0.78) / 0.22) * 0.35)
            };
            let slope = 1.0 - n.y.clamp(0.0, 1.0);
            let slope_blend = smoothstep01((slope - 0.08) / 0.26);
            let srgb = lerp3(base_col, t.slope_color, slope_blend);
            let lin_color = [
                srgb_to_linear_c(srgb[0]),
                srgb_to_linear_c(srgb[1]),
                srgb_to_linear_c(srgb[2]),
                1.0,
            ];

            vertices.push(MeshVertex3D {
                position: [x, y, z],
                normal: n.to_array(),
                tangent: [tan.x, tan.y, tan.z, 1.0],
                uv: [u * t.uv_tile, v * t.uv_tile],
                color: lin_color,
                joints: [0; 4],
                weights: [1.0, 0.0, 0.0, 0.0],
            });
        }
    }

    let mut indices = Vec::with_capacity((rx * rz * 6) as usize);
    for iz in 0..rz {
        for ix in 0..rx {
            let i00 = iz * (rx + 1) + ix;
            let i10 = i00 + 1;
            let i01 = i00 + (rx + 1);
            let i11 = i01 + 1;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }

    let (aabb_min, aabb_max) = compute_aabb(&vertices);
    MeshData3D {
        vertices,
        indices,
        aabb_min,
        aabb_max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::EntityData;
    use crate::world::EngineWorld;

    #[test]
    fn terrain_flatten_zone_flattens_center_and_preserves_outer_hills() {
        let terrain = Terrain3D {
            width: 80.0,
            depth: 80.0,
            height_scale: 12.0,
            resolution_x: 32,
            resolution_z: 32,
            preset: TerrainPreset3D::AlpineValley,
            flatten_zones: vec![TerrainFlattenZone {
                center: [0.0, 0.0],
                radius: 10.0,
                height: 0.25,
                blend: 6.0,
            }],
            ..Default::default()
        };

        assert!((terrain.sample_height_local(0.0, 0.0) - 0.25).abs() < 1e-4);
        assert!((terrain.sample_height_local(5.0, -5.0) - 0.25).abs() < 1e-4);
        let outer = terrain.sample_height_local(35.0, 35.0);
        assert!(outer > 2.0, "expected rising mountain rim outside valley, got {outer}");
    }

    #[test]
    fn terrain_mesh_has_upward_ccw_normals_and_valid_bounds() {
        let terrain = Terrain3D {
            width: 40.0,
            depth: 40.0,
            height_scale: 8.0,
            resolution_x: 16,
            resolution_z: 16,
            preset: TerrainPreset3D::RollingHills,
            ..Default::default()
        };
        let md = build_terrain_mesh(&terrain);
        assert_eq!(md.vertices.len(), 17 * 17);
        assert_eq!(md.indices.len(), 16 * 16 * 6);
        assert!((md.aabb_min[0] + 20.0).abs() < 1e-4);
        assert!((md.aabb_max[2] - 20.0).abs() < 1e-4);

        for tri in md.indices.chunks_exact(3) {
            let p0 = Vec3::from_array(md.vertices[tri[0] as usize].position);
            let p1 = Vec3::from_array(md.vertices[tri[1] as usize].position);
            let p2 = Vec3::from_array(md.vertices[tri[2] as usize].position);
            let cross = (p1 - p0).cross(p2 - p0);
            assert!(cross.y > 0.0, "expected CCW +Y triangle normal, got {cross:?}");
        }
    }

    #[test]
    fn terrain_physics_raycast_and_snap_work() {
        let mut world = EngineWorld::new();
        let terrain = Terrain3D {
            width: 60.0,
            depth: 60.0,
            height_scale: 10.0,
            resolution_x: 32,
            resolution_z: 32,
            preset: TerrainPreset3D::AlpineValley,
            ..Default::default()
        };
        let expected_y = terrain.sample_height_local(22.0, 15.0);

        let mut ter_ent = EntityData::new_empty(0, "HillTerrain");
        ter_ent.terrain3d = Some(terrain);
        world.spawn_from_data(ter_ent);

        let ignore = std::collections::HashSet::new();
        let hit_y = world
            .raycast_static_surface_3d(22.0, 40.0, 15.0, &ignore)
            .expect("terrain raycast hit");
        assert!(
            (hit_y - expected_y).abs() < 0.25,
            "hit_y={hit_y}, expected_y={expected_y}"
        );

        let mut crate_ent = EntityData::new_empty(0, "Crate");
        crate_ent.transform.position = [22.0, 30.0, 15.0];
        crate_ent.mesh = Some(crate::components::Mesh3D::default());
        let cid = world.spawn_from_data(crate_ent);
        world.snap_entity_to_surface_3d(cid, 0.0).unwrap();
        let (wmin, _) = world.entity_world_aabb_3d(cid).unwrap();
        assert!(
            (wmin[1] - hit_y).abs() < 0.05,
            "snapped bottom {} vs hit_y {hit_y}",
            wmin[1]
        );
    }
}
