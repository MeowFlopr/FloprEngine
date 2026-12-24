use crate::render3d::types::Vertex3DGpu;
use flopr_core::{
    AnimClip3D, EngineWorld, GltfMaterialEntry, GltfSceneAsset, GltfTextureBytes, MeshData3D,
    MeshKind, NodePoseRest3D, Skeleton3D, Terrain3D, build_primitive, build_terrain_mesh,
    parse_gltf_bytes,
};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;
use wgpu::util::DeviceExt;

pub(crate) struct GpuSubmesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub material_index: Option<usize>,
}

pub(crate) struct GpuGltfNodeDraw {
    pub mesh_index: usize,
    pub node_index: Option<usize>,
    pub local_matrix: Mat4,
    pub skin_index: Option<usize>,
}

pub(crate) struct GpuGltfAsset {
    pub submeshes: Vec<Vec<GpuSubmesh>>,
    pub materials: Vec<GltfMaterialEntry>,
    pub textures: Vec<GltfTextureBytes>,
    pub skeletons: Vec<Skeleton3D>,
    pub animations: Vec<AnimClip3D>,
    pub node_draws: Vec<GpuGltfNodeDraw>,
    pub node_rest_poses: Vec<NodePoseRest3D>,
    pub node_names: Vec<String>,
    pub rest_node_globals: Vec<Mat4>,
    pub has_node_animations: bool,
}

type DiskAssetStamp = (Option<SystemTime>, u64);

struct CachedGltfAsset {
    asset: Option<GpuGltfAsset>,
    stamp: Option<DiskAssetStamp>,
    proc_version: Option<u64>,
}

fn disk_asset_stamp(world: &EngineWorld, key: &str) -> Option<DiskAssetStamp> {
    if world.asset_pack.is_some() {
        return None;
    }
    let p = Path::new(key);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        world.project_root.as_ref()?.join(p)
    };
    let meta = std::fs::metadata(target).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

pub(crate) struct Mesh3DCache {
    primitives: HashMap<u8, GpuSubmesh>,
    assets: HashMap<String, CachedGltfAsset>,
    terrains: HashMap<u64, GpuSubmesh>,
    billboard_quad: Option<GpuSubmesh>,
}

impl Default for Mesh3DCache {
    fn default() -> Self {
        Self {
            primitives: HashMap::new(),
            assets: HashMap::new(),
            terrains: HashMap::new(),
            billboard_quad: None,
        }
    }
}

pub(crate) fn kind_key(kind: MeshKind) -> u8 {
    match kind {
        MeshKind::Cube => 0,
        MeshKind::Plane => 1,
        MeshKind::Pyramid => 2,
        MeshKind::Sphere => 3,
        MeshKind::Capsule => 4,
        MeshKind::Cylinder => 5,
        MeshKind::Cone => 6,
        MeshKind::Torus => 7,
        MeshKind::Asset => 8,
    }
}

/// Computes welded, corner-angle-weighted vertex normals for the inverted-hull outline pass.
///
/// WHY: Flat-shaded or UV-seam vertices share positions with split normals; extruding along raw
/// per-vertex normals tears gaps along hard edges.
fn compute_smooth_outline_normals(data: &MeshData3D) -> Vec<[f32; 3]> {
    let vcount = data.vertices.len();
    let mut keys = Vec::with_capacity(vcount);
    let mut accum: HashMap<(i64, i64, i64), Vec3> = HashMap::with_capacity(vcount);
    for v in &data.vertices {
        let key = (
            (v.position[0] * 10000.0).round() as i64,
            (v.position[1] * 10000.0).round() as i64,
            (v.position[2] * 10000.0).round() as i64,
        );
        keys.push(key);
        accum.entry(key).or_insert(Vec3::ZERO);
    }
    for tri in data.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= vcount || ib >= vcount || ic >= vcount {
            continue;
        }
        let pa = Vec3::from_array(data.vertices[ia].position);
        let pb = Vec3::from_array(data.vertices[ib].position);
        let pc = Vec3::from_array(data.vertices[ic].position);
        let ab = pb - pa;
        let bc = pc - pb;
        let ca = pa - pc;
        let fnrm = ab.cross(pc - pa);
        if fnrm.length_squared() <= 1e-12 {
            continue;
        }
        let angle_a = ab.normalize_or_zero().dot((-ca).normalize_or_zero()).clamp(-1.0, 1.0).acos();
        let angle_b = bc.normalize_or_zero().dot((-ab).normalize_or_zero()).clamp(-1.0, 1.0).acos();
        let angle_c = ca.normalize_or_zero().dot((-bc).normalize_or_zero()).clamp(-1.0, 1.0).acos();
        let unit_n = fnrm.normalize();
        if let Some(s) = accum.get_mut(&keys[ia]) {
            *s += unit_n * angle_a;
        }
        if let Some(s) = accum.get_mut(&keys[ib]) {
            *s += unit_n * angle_b;
        }
        if let Some(s) = accum.get_mut(&keys[ic]) {
            *s += unit_n * angle_c;
        }
    }
    data.vertices
        .iter()
        .zip(keys)
        .map(|(v, key)| {
            let s = accum.get(&key).copied().unwrap_or(Vec3::ZERO);
            if s.length_squared() > 1e-8 {
                s.normalize().to_array()
            } else {
                let vn = Vec3::from_array(v.normal).normalize_or_zero();
                if vn.length_squared() > 1e-8 {
                    vn.to_array()
                } else {
                    [0.0, 1.0, 0.0]
                }
            }
        })
        .collect()
}

fn upload_mesh_data(device: &wgpu::Device, data: &MeshData3D, material_index: Option<usize>, label: &str) -> GpuSubmesh {
    let outline_normals = compute_smooth_outline_normals(data);
    let gpu_verts: Vec<Vertex3DGpu> = data
        .vertices
        .iter()
        .zip(outline_normals)
        .map(|(v, outline_normal)| Vertex3DGpu {
            position: v.position,
            normal: v.normal,
            tangent: v.tangent,
            uv: v.uv,
            // `v.color` (`COLOR_0`) is already linear from `gltf_io` / mesh builders; do not convert again.
            color: v.color,
            joints: [
                v.joints[0] as u32,
                v.joints[1] as u32,
                v.joints[2] as u32,
                v.joints[3] as u32,
            ],
            weights: v.weights,
            outline_normal,
        })
        .collect();
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_vb")),
        contents: bytemuck::cast_slice(&gpu_verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_ib")),
        contents: bytemuck::cast_slice(&data.indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    GpuSubmesh {
        vertex_buffer,
        index_buffer,
        index_count: data.indices.len() as u32,
        aabb_min: data.aabb_min,
        aabb_max: data.aabb_max,
        material_index,
    }
}

impl Mesh3DCache {
    pub fn clear(&mut self) {
        self.assets.clear();
        self.terrains.clear();
    }

    pub fn get_or_build_terrain(&mut self, device: &wgpu::Device, terrain: &Terrain3D) -> u64 {
        let key = terrain.cache_key();
        self.terrains.entry(key).or_insert_with(|| {
            let data = build_terrain_mesh(terrain);
            upload_mesh_data(device, &data, None, &format!("terrain_{key:016x}"))
        });
        key
    }

    pub fn get_terrain(&self, key: u64) -> Option<&GpuSubmesh> {
        self.terrains.get(&key)
    }

    pub fn invalidate(&mut self, path: &str) {
        self.assets.remove(path.trim());
    }

    pub fn get_or_build_primitive(&mut self, device: &wgpu::Device, kind: MeshKind) -> &GpuSubmesh {
        let key = kind_key(kind);
        self.primitives.entry(key).or_insert_with(|| {
            let data = build_primitive(kind);
            upload_mesh_data(device, &data, None, &format!("prim_{key}"))
        })
    }

    pub fn get_primitive_by_key(&self, key: u8) -> Option<&GpuSubmesh> {
        self.primitives.get(&key)
    }

    pub fn get_or_build_billboard_quad(&mut self, device: &wgpu::Device) -> &GpuSubmesh {
        self.billboard_quad.get_or_insert_with(|| {
            let v = |position: [f32; 3], uv: [f32; 2]| Vertex3DGpu {
                position,
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0, 1.0],
                uv,
                color: [1.0, 1.0, 1.0, 1.0],
                joints: [0; 4],
                weights: [0.0; 4],
                outline_normal: [0.0, 0.0, 1.0],
            };
            let verts = [
                v([-0.5, -0.5, 0.0], [0.0, 1.0]),
                v([0.5, -0.5, 0.0], [1.0, 1.0]),
                v([0.5, 0.5, 0.0], [1.0, 0.0]),
                v([-0.5, 0.5, 0.0], [0.0, 0.0]),
            ];
            let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("billboard_quad_vb"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("billboard_quad_ib"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            GpuSubmesh {
                vertex_buffer,
                index_buffer,
                index_count: 6,
                aabb_min: [-0.5, -0.5, -0.01],
                aabb_max: [0.5, 0.5, 0.01],
                material_index: None,
            }
        })
    }

    pub fn get_billboard_quad(&self) -> Option<&GpuSubmesh> {
        self.billboard_quad.as_ref()
    }

    /// Loads or reloads a `.glb`/`.gltf` asset from `world` when missing or changed on disk.
    ///
    /// Returns `true` when an existing cached entry was replaced or invalidated so callers
    /// can drop dependent embedded textures and bind groups.
    pub fn ensure_asset_loaded(
        &mut self,
        device: &wgpu::Device,
        world: &EngineWorld,
        asset_path: &str,
    ) -> bool {
        let key = asset_path.trim().to_string();
        if key.is_empty() {
            return false;
        }
        if let Some(proc_key) = key.strip_prefix("proc:") {
            let proc_version = world.proc_mesh_version_for(proc_key);
            if let Some(cached) = self.assets.get(&key)
                && cached.proc_version == proc_version
            {
                return false;
            }
            let was_present = self.assets.contains_key(&key);
            let asset = world
                .get_proc_mesh_3d(proc_key)
                .filter(|data| !data.vertices.is_empty() && !data.indices.is_empty())
                .map(|data| upload_proc_mesh_asset(device, data, &key));
            self.assets.insert(
                key,
                CachedGltfAsset {
                    asset,
                    stamp: None,
                    proc_version,
                },
            );
            return was_present;
        }
        let stamp = disk_asset_stamp(world, &key);
        let was_present = if let Some(cached) = self.assets.get(&key) {
            if world.asset_pack.is_some() || cached.stamp == stamp {
                return false;
            }
            true
        } else {
            false
        };
        let Ok(bytes) = world.read_project_bytes(&key) else {
            self.assets.insert(
                key,
                CachedGltfAsset {
                    asset: None,
                    stamp,
                    proc_version: None,
                },
            );
            return was_present;
        };
        let parent_rel = Path::new(&key)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let resolver = |uri: &str| -> Option<Vec<u8>> {
            let rel = if parent_rel.is_empty() {
                uri.to_string()
            } else {
                format!("{parent_rel}/{uri}")
            };
            world.read_project_bytes(&rel).ok()
        };
        let Ok(parsed) = parse_gltf_bytes(&bytes, Some(&resolver)) else {
            self.assets.insert(
                key,
                CachedGltfAsset {
                    asset: None,
                    stamp,
                    proc_version: None,
                },
            );
            return was_present;
        };
        let gpu_asset = upload_gltf_asset(device, parsed, &key);
        self.assets.insert(
            key,
            CachedGltfAsset {
                asset: Some(gpu_asset),
                stamp,
                proc_version: None,
            },
        );
        was_present
    }

    pub fn get_asset(&self, asset_path: &str) -> Option<&GpuGltfAsset> {
        self.assets.get(asset_path.trim()).and_then(|o| o.asset.as_ref())
    }
}

fn upload_proc_mesh_asset(device: &wgpu::Device, data: &MeshData3D, label: &str) -> GpuGltfAsset {
    let sub = upload_mesh_data(device, data, None, label);
    GpuGltfAsset {
        submeshes: vec![vec![sub]],
        materials: Vec::new(),
        textures: Vec::new(),
        skeletons: Vec::new(),
        animations: Vec::new(),
        node_draws: vec![GpuGltfNodeDraw {
            mesh_index: 0,
            node_index: None,
            local_matrix: Mat4::IDENTITY,
            skin_index: None,
        }],
        node_rest_poses: Vec::new(),
        node_names: Vec::new(),
        rest_node_globals: Vec::new(),
        has_node_animations: false,
    }
}

fn upload_gltf_asset(device: &wgpu::Device, parsed: GltfSceneAsset, label: &str) -> GpuGltfAsset {
    let mut submeshes = Vec::with_capacity(parsed.meshes.len());
    for (mi, mesh_entry) in parsed.meshes.iter().enumerate() {
        let mut prims = Vec::with_capacity(mesh_entry.primitives.len());
        for (pi, prim) in mesh_entry.primitives.iter().enumerate() {
            prims.push(upload_mesh_data(
                device,
                &prim.mesh,
                prim.material_index,
                &format!("{label}_m{mi}_p{pi}"),
            ));
        }
        submeshes.push(prims);
    }
    let n_count = parsed.nodes.len();
    let mut world_mats = vec![Mat4::IDENTITY; n_count];
    for i in 0..n_count {
        let mut chain = Vec::new();
        let mut cur = Some(i);
        let mut depth = 0usize;
        while let Some(idx) = cur
            && idx < n_count
            && depth < 64
        {
            chain.push(idx);
            cur = parsed.nodes[idx].parent;
            depth += 1;
        }
        let mut mat = Mat4::IDENTITY;
        for &idx in chain.iter().rev() {
            let nd = &parsed.nodes[idx];
            let raw_q = Quat::from_xyzw(nd.rotation[0], nd.rotation[1], nd.rotation[2], nd.rotation[3]);
            let rot = if raw_q.length_squared() > 1e-8 {
                raw_q.normalize()
            } else {
                Quat::IDENTITY
            };
            let local = Mat4::from_scale_rotation_translation(
                Vec3::from_array(nd.scale),
                rot,
                Vec3::from_array(nd.translation),
            );
            mat *= local;
        }
        world_mats[i] = mat;
    }

    let mut node_draws = Vec::new();
    for (i, node) in parsed.nodes.iter().enumerate() {
        if let Some(mi) = node.mesh_index
            && mi < submeshes.len()
        {
            node_draws.push(GpuGltfNodeDraw {
                mesh_index: mi,
                node_index: Some(i),
                local_matrix: world_mats[i],
                skin_index: node.skin_index,
            });
        }
    }
    if node_draws.is_empty() {
        for mi in 0..submeshes.len() {
            node_draws.push(GpuGltfNodeDraw {
                mesh_index: mi,
                node_index: None,
                local_matrix: Mat4::IDENTITY,
                skin_index: None,
            });
        }
    }

    let node_rest_poses: Vec<NodePoseRest3D> = parsed
        .nodes
        .iter()
        .map(|n| NodePoseRest3D {
            parent: n.parent,
            translation: n.translation,
            rotation: n.rotation,
            scale: n.scale,
        })
        .collect();
    let node_names: Vec<String> = parsed.nodes.iter().map(|n| n.name.clone()).collect();
    let has_node_animations = parsed
        .animations
        .iter()
        .any(|c| !c.node_channels.is_empty() || !c.channels.is_empty());

    GpuGltfAsset {
        submeshes,
        materials: parsed.materials,
        textures: parsed.textures,
        skeletons: parsed.skeletons,
        animations: parsed.animations,
        node_draws,
        node_rest_poses,
        node_names,
        rest_node_globals: world_mats,
        has_node_animations,
    }
}
