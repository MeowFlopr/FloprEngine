use crate::render3d::procedural_materials::generate_pattern_textures;
use crate::render3d::types::Material3DUniform;
use crate::types::srgb_rgba_to_linear;
use flopr_core::{
    AlphaMode3D, AssetPack, GltfMaterialEntry, GltfTextureBytes, Material3D, MaterialPattern3D,
    generate_surface_preset_maps,
    resolve_asset_submesh_material_indexed as core_resolve_asset_submesh_material_indexed,
};
#[cfg(test)]
use flopr_core::merge_gltf_material as core_merge_gltf_material;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use wgpu::util::DeviceExt;

const EMBEDDED_TEXTURE_POOL_MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
struct EmbeddedTexturePool {
    variants: [HashMap<Box<[u8]>, wgpu::TextureView>; 4],
    bytes: usize,
}

impl EmbeddedTexturePool {
    fn get_or_upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        srgb: bool,
        is_normal: bool,
        label: &str,
    ) -> Option<wgpu::TextureView> {
        let variants = &mut self.variants[usize::from(srgb) | (usize::from(is_normal) << 1)];
        if let Some(view) = variants.get(bytes) {
            return Some(view.clone());
        }
        let view = upload_texture_bytes(device, queue, bytes, srgb, is_normal, label)?;
        if bytes.len() <= EMBEDDED_TEXTURE_POOL_MAX_BYTES - self.bytes {
            variants.insert(bytes.into(), view.clone());
            self.bytes += bytes.len();
        }
        Some(view)
    }
}

pub(crate) struct MaterialGpuCache {
    pub bind_group_layout: wgpu::BindGroupLayout,
    sampler_repeat: wgpu::Sampler,
    sampler_nearest: wgpu::Sampler,
    white_srgb_view: wgpu::TextureView,
    flat_normal_view: wgpu::TextureView,
    white_linear_view: wgpu::TextureView,
    black_srgb_view: wgpu::TextureView,
    loaded_textures: HashMap<(String, bool, bool), Option<wgpu::TextureView>>,
    embedded_texture_pool: EmbeddedTexturePool,
    bind_group_cache: HashMap<u64, wgpu::BindGroup>,
    default_bind_group: Option<wgpu::BindGroup>,
}

fn fnv1a_bytes(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

fn hash_material_key(
    mat: &Material3D,
    asset_key: Option<&str>,
    embedded_indices: [Option<usize>; 5],
) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325_u64;
    for f in mat.base_color {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    fnv1a_bytes(&mut h, &mat.metallic.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.roughness.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.normal_scale.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.ao_strength.to_bits().to_le_bytes());
    for f in mat.emissive {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    fnv1a_bytes(&mut h, &mat.emissive_strength.to_bits().to_le_bytes());
    for f in mat.uv_scale {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    for f in mat.uv_offset {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    fnv1a_bytes(
        &mut h,
        &[
            mat.double_sided as u8,
            mat.unlit as u8,
            mat.toon_steps,
            mat.pixel_art as u8,
        ],
    );
    fnv1a_bytes(&mut h, mat.pattern.as_str().as_bytes());
    fnv1a_bytes(&mut h, &mat.pattern_scale.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.pattern_strength.to_bits().to_le_bytes());
    if let Some([tw, th]) = mat.tile_size_m {
        fnv1a_bytes(&mut h, &[1]);
        fnv1a_bytes(&mut h, &tw.to_bits().to_le_bytes());
        fnv1a_bytes(&mut h, &th.to_bits().to_le_bytes());
    } else {
        fnv1a_bytes(&mut h, &[0]);
    }
    fnv1a_bytes(&mut h, &[mat.triplanar as u8]);
    if let Some(ref sp) = mat.surface_preset {
        fnv1a_bytes(&mut h, &[1]);
        fnv1a_bytes(&mut h, sp.trim().as_bytes());
    } else {
        fnv1a_bytes(&mut h, &[0]);
    }
    fnv1a_bytes(&mut h, &((mat.wetness.clamp(0.0, 1.0) * 100.0).round() as u32).to_le_bytes());
    fnv1a_bytes(&mut h, &mat.variation_seed.to_le_bytes());
    fnv1a_bytes(&mut h, &mat.diffuse_wrap.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.rim_strength.to_bits().to_le_bytes());
    for f in mat.rim_color {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    if let Some(sc) = mat.shadow_color {
        fnv1a_bytes(&mut h, &[1]);
        for f in sc {
            fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
        }
    } else {
        fnv1a_bytes(&mut h, &[0]);
    }
    fnv1a_bytes(&mut h, &mat.outline_width.to_bits().to_le_bytes());
    for f in mat.outline_color {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    fnv1a_bytes(&mut h, &mat.clearcoat.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.clearcoat_roughness.to_bits().to_le_bytes());
    fnv1a_bytes(&mut h, &mat.subsurface.to_bits().to_le_bytes());
    for f in mat.subsurface_color {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    fnv1a_bytes(&mut h, &mat.sheen.to_bits().to_le_bytes());
    match mat.alpha_mode {
        AlphaMode3D::Opaque => fnv1a_bytes(&mut h, &[0]),
        AlphaMode3D::Mask { cutoff } => {
            fnv1a_bytes(&mut h, &[1]);
            fnv1a_bytes(&mut h, &cutoff.to_bits().to_le_bytes());
        }
        AlphaMode3D::Blend => fnv1a_bytes(&mut h, &[2]),
    }
    for opt in [
        &mat.albedo_texture,
        &mat.normal_texture,
        &mat.metallic_roughness_texture,
        &mat.ao_texture,
        &mat.emissive_texture,
    ] {
        if let Some(s) = opt {
            fnv1a_bytes(&mut h, &[1]);
            fnv1a_bytes(&mut h, s.trim().as_bytes());
        } else {
            fnv1a_bytes(&mut h, &[0]);
        }
    }
    if let Some(ref s) = mat.shader {
        fnv1a_bytes(&mut h, &[1]);
        fnv1a_bytes(&mut h, s.trim().as_bytes());
    } else {
        fnv1a_bytes(&mut h, &[0]);
    }
    for f in mat.shader_params {
        fnv1a_bytes(&mut h, &f.to_bits().to_le_bytes());
    }
    if let Some(ak) = asset_key {
        fnv1a_bytes(&mut h, ak.as_bytes());
    }
    for emb in embedded_indices {
        match emb {
            Some(i) => fnv1a_bytes(&mut h, &(i as u64).to_le_bytes()),
            None => fnv1a_bytes(&mut h, &[0xFF]),
        }
    }
    h
}

fn create_solid_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    rgba: [u8; 4],
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn srgb_u8_to_lin(b: u8) -> f32 {
    let x = b as f32 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn lin_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn downsample_mip_2x2(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
    srgb: bool,
    is_normal: bool,
) -> Vec<u8> {
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        for x in 0..dw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (x * 2 + 1).min(sw - 1);
            let sy0 = (y * 2).min(sh - 1);
            let sy1 = (y * 2 + 1).min(sh - 1);
            let coords = [(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)];
            let di = ((y * dw + x) * 4) as usize;
            if is_normal {
                let mut nx = 0.0_f32;
                let mut ny = 0.0_f32;
                let mut nz = 0.0_f32;
                for (px, py) in coords {
                    let si = ((py * sw + px) * 4) as usize;
                    nx += src[si] as f32 * (2.0 / 255.0) - 1.0;
                    ny += src[si + 1] as f32 * (2.0 / 255.0) - 1.0;
                    nz += src[si + 2] as f32 * (2.0 / 255.0) - 1.0;
                }
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                if len > 1e-5 {
                    nx /= len;
                    ny /= len;
                    nz /= len;
                } else {
                    nx = 0.0;
                    ny = 0.0;
                    nz = 1.0;
                }
                dst[di] = ((nx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[di + 1] = ((ny * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[di + 2] = ((nz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                dst[di + 3] = 255;
            } else if srgb {
                let mut lin = [0.0_f32; 3];
                let mut alpha = 0u32;
                for (px, py) in coords {
                    let si = ((py * sw + px) * 4) as usize;
                    for c in 0..3 {
                        lin[c] += srgb_u8_to_lin(src[si + c]);
                    }
                    alpha += src[si + 3] as u32;
                }
                for c in 0..3 {
                    dst[di + c] = lin_to_srgb_u8(lin[c] * 0.25);
                }
                dst[di + 3] = ((alpha + 2) / 4) as u8;
            } else {
                for c in 0..4 {
                    let mut sum = 0u32;
                    for (px, py) in coords {
                        let si = ((py * sw + px) * 4) as usize;
                        sum += src[si + c] as u32;
                    }
                    dst[di + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
    }
    dst
}

fn upload_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    raw_rgba: &[u8],
    w: u32,
    h: u32,
    srgb: bool,
    is_normal: bool,
    label: &str,
) -> Option<wgpu::TextureView> {
    let w = w.max(1);
    let h = h.max(1);
    let expected = (w as usize) * (h as usize) * 4;
    if raw_rgba.len() != expected {
        return None;
    }
    let mip_level_count = w.max(h).ilog2() + 1;
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let mut cur_w = w;
    let mut cur_h = h;
    let mut cur_data = raw_rgba.to_vec();
    for mip in 0..mip_level_count {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cur_data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * cur_w),
                rows_per_image: Some(cur_h),
            },
            wgpu::Extent3d {
                width: cur_w,
                height: cur_h,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 < mip_level_count {
            let next_w = (cur_w / 2).max(1);
            let next_h = (cur_h / 2).max(1);
            cur_data = downsample_mip_2x2(&cur_data, cur_w, cur_h, next_w, next_h, srgb, is_normal);
            cur_w = next_w;
            cur_h = next_h;
        }
    }
    Some(tex.create_view(&wgpu::TextureViewDescriptor::default()))
}

fn upload_texture_bytes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bytes: &[u8],
    srgb: bool,
    is_normal: bool,
    label: &str,
) -> Option<wgpu::TextureView> {
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    upload_rgba_texture(device, queue, &img.into_raw(), w, h, srgb, is_normal, label)
}

impl MaterialGpuCache {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_mat3d_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(
                            std::mem::size_of::<Material3DUniform>() as u64,
                        ),
                    },
                    count: None,
                },
                tex_entry(1),
                tex_entry(2),
                tex_entry(3),
                tex_entry(4),
                tex_entry(5),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_mat3d_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_mat3d_sampler_nearest"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let white_srgb_view = create_solid_view(
            device,
            queue,
            [255, 255, 255, 255],
            wgpu::TextureFormat::Rgba8UnormSrgb,
            "mat3d_white_srgb",
        );
        let flat_normal_view = create_solid_view(
            device,
            queue,
            [128, 128, 255, 255],
            wgpu::TextureFormat::Rgba8Unorm,
            "mat3d_flat_normal",
        );
        let white_linear_view = create_solid_view(
            device,
            queue,
            [255, 255, 255, 255],
            wgpu::TextureFormat::Rgba8Unorm,
            "mat3d_white_linear",
        );
        let black_srgb_view = create_solid_view(
            device,
            queue,
            [255, 255, 255, 255],
            wgpu::TextureFormat::Rgba8UnormSrgb,
            "mat3d_emissive_white_srgb",
        );

        let mut cache = Self {
            bind_group_layout,
            sampler_repeat,
            sampler_nearest,
            white_srgb_view,
            flat_normal_view,
            white_linear_view,
            black_srgb_view,
            loaded_textures: HashMap::new(),
            embedded_texture_pool: EmbeddedTexturePool::default(),
            bind_group_cache: HashMap::new(),
            default_bind_group: None,
        };
        let default_bg = cache.build_bind_group(
            device,
            queue,
            &Material3D::default(),
            None,
            None,
            None,
            &[],
            [None; 5],
        );
        cache.default_bind_group = Some(default_bg);
        cache
    }

    pub fn clear(&mut self) {
        self.loaded_textures.clear();
        self.embedded_texture_pool = EmbeddedTexturePool::default();
        self.bind_group_cache.clear();
    }

    pub fn invalidate(&mut self, path: &str) {
        let trimmed = path.trim();
        let gltf_prefix = format!("__gltf__:{trimmed}:");
        self.loaded_textures
            .retain(|k, _| k.0 != trimmed && !k.0.starts_with(&gltf_prefix));
        self.embedded_texture_pool = EmbeddedTexturePool::default();
        self.bind_group_cache.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_or_build_key(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mat: &Material3D,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        asset_key: Option<&str>,
        embedded_textures: &[GltfTextureBytes],
        embedded_indices: [Option<usize>; 5],
    ) -> u64 {
        let key = hash_material_key(mat, asset_key, embedded_indices);
        if !self.bind_group_cache.contains_key(&key) {
            let bg = self.build_bind_group(
                device,
                queue,
                mat,
                project_root,
                pack,
                asset_key,
                embedded_textures,
                embedded_indices,
            );
            self.bind_group_cache.insert(key, bg);
        }
        key
    }

    pub fn get_cached(&self, key: u64) -> &wgpu::BindGroup {
        self.bind_group_cache
            .get(&key)
            .unwrap_or_else(|| self.default_bind_group.as_ref().unwrap())
    }

    pub fn register_virtual_texture(&mut self, key: &str, view: wgpu::TextureView, rebuilt: bool) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        let tex_key = (trimmed.to_string(), true, false);
        let existed = self
            .loaded_textures
            .get(&tex_key)
            .and_then(|o| o.as_ref())
            .is_some();
        if !existed || rebuilt {
            self.loaded_textures.insert(tex_key, Some(view));
            self.bind_group_cache.clear();
        }
    }

    fn resolve_project_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
        srgb: bool,
        is_normal: bool,
    ) -> Option<&wgpu::TextureView> {
        let trimmed = rel.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with("rt:") {
            let key = (trimmed.to_string(), true, false);
            return self.loaded_textures.get(&key).and_then(|o| o.as_ref());
        }
        let key = (trimmed.to_string(), srgb, is_normal);
        if !self.loaded_textures.contains_key(&key) {
            let bytes = if let Some(p) = pack
                && let Some(b) = p.read_bytes(trimmed)
            {
                Some(b.to_vec())
            } else {
                let p = PathBuf::from(trimmed);
                let full = if p.is_absolute() {
                    p
                } else if let Some(root) = project_root {
                    root.join(p)
                } else {
                    p
                };
                fs::read(full).ok()
            };
            let view =
                bytes.and_then(|b| upload_texture_bytes(device, queue, &b, srgb, is_normal, trimmed));
            self.loaded_textures.insert(key.clone(), view);
        }
        self.loaded_textures.get(&key).and_then(|o| o.as_ref())
    }

    fn resolve_embedded_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        asset_key: &str,
        tex_idx: usize,
        tex_bytes: &[GltfTextureBytes],
        srgb: bool,
        is_normal: bool,
    ) -> Option<&wgpu::TextureView> {
        let key_str = format!("__gltf__:{asset_key}:{tex_idx}");
        let key = (key_str.clone(), srgb, is_normal);
        if !self.loaded_textures.contains_key(&key) {
            let view = tex_bytes
                .get(tex_idx)
                .filter(|t| !t.bytes.is_empty())
                .and_then(|t| {
                    self.embedded_texture_pool.get_or_upload(
                        device, queue, &t.bytes, srgb, is_normal, &key_str,
                    )
                });
            self.loaded_textures.insert(key.clone(), view);
        }
        self.loaded_textures.get(&key).and_then(|o| o.as_ref())
    }

    fn ensure_procedural_pattern(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pattern: MaterialPattern3D,
    ) -> Option<[(String, bool, bool); 3]> {
        if pattern == MaterialPattern3D::None {
            return None;
        }
        let pname = pattern.as_str();
        let alb_k = (format!("__proc__:{pname}:albedo"), true, false);
        let nrm_k = (format!("__proc__:{pname}:normal"), false, true);
        let mr_k = (format!("__proc__:{pname}:mr"), false, false);
        if !self.loaded_textures.contains_key(&alb_k)
            || !self.loaded_textures.contains_key(&nrm_k)
            || !self.loaded_textures.contains_key(&mr_k)
        {
            let set = generate_pattern_textures(pattern, 256);
            let alb_v = upload_rgba_texture(
                device,
                queue,
                &set.albedo_rgba,
                set.size,
                set.size,
                true,
                false,
                &alb_k.0,
            );
            let nrm_v = upload_rgba_texture(
                device,
                queue,
                &set.normal_rgba,
                set.size,
                set.size,
                false,
                true,
                &nrm_k.0,
            );
            let mr_v = upload_rgba_texture(
                device,
                queue,
                &set.mr_rgba,
                set.size,
                set.size,
                false,
                false,
                &mr_k.0,
            );
            self.loaded_textures.insert(alb_k.clone(), alb_v);
            self.loaded_textures.insert(nrm_k.clone(), nrm_v);
            self.loaded_textures.insert(mr_k.clone(), mr_v);
        }
        Some([alb_k, nrm_k, mr_k])
    }

    fn ensure_surface_preset(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        preset_id: Option<&str>,
        wetness: f32,
        seed: u32,
    ) -> Option<[(String, bool, bool); 4]> {
        let id = preset_id.map(str::trim).filter(|s| !s.is_empty())?;
        let wq = (wetness.clamp(0.0, 1.0) * 100.0).round() as u32;
        let tag = format!("__preset__:{id}:w{wq}:s{seed}");
        let alb_k = (format!("{tag}:albedo"), true, false);
        let nrm_k = (format!("{tag}:normal"), false, true);
        let mr_k = (format!("{tag}:mr"), false, false);
        let ao_k = (format!("{tag}:ao"), false, false);
        if !self.loaded_textures.contains_key(&alb_k)
            || !self.loaded_textures.contains_key(&nrm_k)
            || !self.loaded_textures.contains_key(&mr_k)
            || !self.loaded_textures.contains_key(&ao_k)
        {
            let set = generate_surface_preset_maps(id, wetness, seed, 256)?;
            let alb_v = upload_rgba_texture(
                device,
                queue,
                &set.albedo_rgba,
                set.size,
                set.size,
                true,
                false,
                &alb_k.0,
            );
            let nrm_v = upload_rgba_texture(
                device,
                queue,
                &set.normal_rgba,
                set.size,
                set.size,
                false,
                true,
                &nrm_k.0,
            );
            let mr_v = upload_rgba_texture(
                device,
                queue,
                &set.mr_rgba,
                set.size,
                set.size,
                false,
                false,
                &mr_k.0,
            );
            let ao_v = upload_rgba_texture(
                device,
                queue,
                &set.ao_rgba,
                set.size,
                set.size,
                false,
                false,
                &ao_k.0,
            );
            self.loaded_textures.insert(alb_k.clone(), alb_v);
            self.loaded_textures.insert(nrm_k.clone(), nrm_v);
            self.loaded_textures.insert(mr_k.clone(), mr_v);
            self.loaded_textures.insert(ao_k.clone(), ao_v);
        }
        Some([alb_k, nrm_k, mr_k, ao_k])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_bind_group(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mat: &Material3D,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        asset_key: Option<&str>,
        embedded_textures: &[GltfTextureBytes],
        embedded_indices: [Option<usize>; 5],
    ) -> wgpu::BindGroup {
        let mut resolve = |rel: Option<&str>, emb: Option<usize>, srgb: bool, is_normal: bool| -> bool {
            if let Some(path) = rel.filter(|s| !s.trim().is_empty()) {
                return self
                    .resolve_project_texture(device, queue, project_root, pack, path, srgb, is_normal)
                    .is_some();
            }
            if let (Some(akey), Some(idx)) = (asset_key, emb) {
                return self
                    .resolve_embedded_texture(
                        device,
                        queue,
                        akey,
                        idx,
                        embedded_textures,
                        srgb,
                        is_normal,
                    )
                    .is_some();
            }
            false
        };

        let mut has_albedo = resolve(mat.albedo_texture.as_deref(), embedded_indices[0], true, false);
        let mut has_normal = resolve(mat.normal_texture.as_deref(), embedded_indices[1], false, true);
        let mut has_mr = resolve(
            mat.metallic_roughness_texture.as_deref(),
            embedded_indices[2],
            false,
            false,
        );
        let mut has_ao = resolve(mat.ao_texture.as_deref(), embedded_indices[3], false, false);
        let has_em = resolve(mat.emissive_texture.as_deref(), embedded_indices[4], true, false);

        let preset_keys = self.ensure_surface_preset(
            device,
            queue,
            mat.surface_preset.as_deref(),
            mat.wetness,
            mat.variation_seed,
        );
        let proc_keys = if preset_keys.is_none() {
            self.ensure_procedural_pattern(device, queue, mat.pattern)
        } else {
            None
        };

        let mut albedo_key = mat
            .albedo_texture
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| (s.trim().to_string(), true, false))
            .or_else(|| {
                asset_key
                    .zip(embedded_indices[0])
                    .map(|(a, i)| (format!("__gltf__:{a}:{i}"), true, false))
            });
        let mut normal_key = mat
            .normal_texture
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| (s.trim().to_string(), false, true))
            .or_else(|| {
                asset_key
                    .zip(embedded_indices[1])
                    .map(|(a, i)| (format!("__gltf__:{a}:{i}"), false, true))
            });
        let mut mr_key = mat
            .metallic_roughness_texture
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| (s.trim().to_string(), false, false))
            .or_else(|| {
                asset_key
                    .zip(embedded_indices[2])
                    .map(|(a, i)| (format!("__gltf__:{a}:{i}"), false, false))
            });

        let mut ao_key = mat
            .ao_texture
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| (s.trim().to_string(), false, false))
            .or_else(|| {
                asset_key
                    .zip(embedded_indices[3])
                    .map(|(a, i)| (format!("__gltf__:{a}:{i}"), false, false))
            });
        if let Some([p_alb, p_nrm, p_mr, p_ao]) = preset_keys {
            if !has_albedo {
                albedo_key = Some(p_alb);
                has_albedo = true;
            }
            if !has_normal {
                normal_key = Some(p_nrm);
                has_normal = true;
            }
            if !has_mr {
                mr_key = Some(p_mr);
                has_mr = true;
            }
            if !has_ao {
                ao_key = Some(p_ao);
                has_ao = true;
            }
        } else if let Some([p_alb, p_nrm, p_mr]) = proc_keys {
            if !has_albedo {
                albedo_key = Some(p_alb);
                has_albedo = true;
            }
            if !has_normal {
                normal_key = Some(p_nrm);
                has_normal = true;
            }
            if !has_mr {
                mr_key = Some(p_mr);
                has_mr = true;
            }
        }
        let em_key = mat
            .emissive_texture
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| (s.trim().to_string(), true, false))
            .or_else(|| {
                asset_key
                    .zip(embedded_indices[4])
                    .map(|(a, i)| (format!("__gltf__:{a}:{i}"), true, false))
            });

        let _ = (has_albedo, has_ao, has_em);
        let albedo_view = albedo_key
            .and_then(|k| self.loaded_textures.get(&k).and_then(|o| o.as_ref()))
            .unwrap_or(&self.white_srgb_view);
        let normal_view = normal_key
            .and_then(|k| self.loaded_textures.get(&k).and_then(|o| o.as_ref()))
            .unwrap_or(&self.flat_normal_view);
        let mr_view = mr_key
            .and_then(|k| self.loaded_textures.get(&k).and_then(|o| o.as_ref()))
            .unwrap_or(&self.white_linear_view);
        let ao_view = ao_key
            .and_then(|k| self.loaded_textures.get(&k).and_then(|o| o.as_ref()))
            .unwrap_or(&self.white_linear_view);
        let em_view = em_key
            .and_then(|k| self.loaded_textures.get(&k).and_then(|o| o.as_ref()))
            .unwrap_or(&self.black_srgb_view);

        let alpha_cutoff = match mat.alpha_mode {
            AlphaMode3D::Mask { cutoff } => cutoff,
            _ => -1.0,
        };
        let em_lin = srgb_rgba_to_linear([mat.emissive[0], mat.emissive[1], mat.emissive[2], 1.0]);
        let rim_lin = srgb_rgba_to_linear([mat.rim_color[0], mat.rim_color[1], mat.rim_color[2], 1.0]);
        let rim_str = mat.rim_strength.max(0.0);
        let (shadow_tint_params, outline_lin) = (
            if let Some(sc) = mat.shadow_color {
                let sl = srgb_rgba_to_linear([sc[0], sc[1], sc[2], 1.0]);
                [sl[0], sl[1], sl[2], 1.0]
            } else {
                [0.44, 0.46, 0.56, 0.0]
            },
            srgb_rgba_to_linear([
                mat.outline_color[0],
                mat.outline_color[1],
                mat.outline_color[2],
                1.0,
            ]),
        );
        let is_clay = mat.toon_steps <= 1
            && (mat.diffuse_wrap > 0.001 || mat.shadow_color.is_some() || mat.toon_steps == 1);
        let eff_wrap = if mat.diffuse_wrap > 0.001 {
            mat.diffuse_wrap.clamp(0.0, 1.0)
        } else if is_clay {
            0.50
        } else {
            0.0
        };
        let sss_lin = srgb_rgba_to_linear([
            mat.subsurface_color[0],
            mat.subsurface_color[1],
            mat.subsurface_color[2],
            1.0,
        ]);
        let eff_uv_scale = if mat.pattern != MaterialPattern3D::None {
            let ps = mat.pattern_scale.max(0.01);
            [mat.uv_scale[0] * ps, mat.uv_scale[1] * ps]
        } else {
            mat.uv_scale
        };
        let eff_normal_scale = if mat.pattern != MaterialPattern3D::None && mat.normal_texture.is_none() {
            mat.normal_scale * mat.pattern_strength.clamp(0.0, 2.0)
        } else {
            mat.normal_scale
        };
        let (tile_w, tile_h) = match mat.tile_size_m {
            Some([tw, th]) => (tw.max(0.01), th.max(0.01)),
            None => (0.0, 0.0),
        };
        let eff_clearcoat = if mat.surface_preset.is_some() {
            mat.clearcoat.max(mat.wetness.clamp(0.0, 1.0) * 0.42)
        } else {
            mat.clearcoat
        };
        let eff_cc_rough = if mat.surface_preset.is_some() && mat.wetness > 0.25 {
            mat.clearcoat_roughness.min(0.08)
        } else {
            mat.clearcoat_roughness
        };
        let uniform = Material3DUniform {
            base_color_linear: srgb_rgba_to_linear(mat.base_color),
            emissive_linear_strength: [em_lin[0], em_lin[1], em_lin[2], mat.emissive_strength],
            pbr_params: [mat.metallic, mat.roughness, mat.ao_strength, eff_normal_scale],
            uv_params: [
                eff_uv_scale[0],
                eff_uv_scale[1],
                mat.uv_offset[0],
                mat.uv_offset[1],
            ],
            flags: [
                alpha_cutoff,
                if mat.unlit { 1.0 } else { 0.0 },
                if has_normal { 1.0 } else { 0.0 },
                if has_mr { 1.0 } else { 0.0 },
            ],
            stylize_params: [
                rim_lin[0] * rim_str,
                rim_lin[1] * rim_str,
                rim_lin[2] * rim_str,
                mat.toon_steps as f32,
            ],
            shadow_tint_params,
            outline_params: [
                outline_lin[0],
                outline_lin[1],
                outline_lin[2],
                mat.outline_width.max(0.0),
            ],
            clay_params: [
                eff_wrap,
                if is_clay { 1.0 } else { 0.0 },
                mat.wetness.clamp(0.0, 1.0),
                0.0,
            ],
            surface_params: [
                eff_clearcoat.clamp(0.0, 1.0),
                eff_cc_rough.clamp(0.045, 1.0),
                mat.subsurface.clamp(0.0, 1.0),
                mat.sheen.clamp(0.0, 1.0),
            ],
            subsurface_color_linear: [sss_lin[0], sss_lin[1], sss_lin[2], 0.0],
            tile_params: [tile_w, tile_h, if mat.triplanar { 1.0 } else { 0.0 }, 4.0],
            shader_params: mat.shader_params,
        };
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_mat3d_u"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flopr_mat3d_bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(albedo_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(mr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(ao_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(em_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(if mat.pixel_art {
                        &self.sampler_nearest
                    } else {
                        &self.sampler_repeat
                    }),
                },
            ],
        })
    }
}

#[cfg(test)]
pub(crate) fn merge_gltf_material(
    embedded: &GltfMaterialEntry,
    override_mat: &Material3D,
) -> (Material3D, [Option<usize>; 5]) {
    core_merge_gltf_material(embedded, override_mat)
}

pub(crate) fn resolve_asset_submesh_material_indexed(
    override_mat: Option<&Material3D>,
    asset_materials: &[GltfMaterialEntry],
    material_index: Option<usize>,
    mesh_unlit: bool,
) -> (Material3D, [Option<usize>; 5]) {
    let (mat, emb, _) = core_resolve_asset_submesh_material_indexed(
        override_mat,
        asset_materials,
        material_index,
        mesh_unlit,
    );
    (mat, emb)
}

#[cfg(test)]
pub(crate) fn resolve_asset_submesh_material(
    override_mat: Option<&Material3D>,
    embedded: Option<&GltfMaterialEntry>,
    mesh_unlit: bool,
) -> (Material3D, [Option<usize>; 5]) {
    match embedded {
        Some(gm) => resolve_asset_submesh_material_indexed(
            override_mat,
            std::slice::from_ref(gm),
            Some(0),
            mesh_unlit,
        ),
        None => resolve_asset_submesh_material_indexed(override_mat, &[], None, mesh_unlit),
    }
}


#[cfg(test)]
mod embedded_texture_tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

    fn rgba_png(color: [u8; 4]) -> GltfTextureBytes {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(&color.repeat(4), 2, 2, ExtendedColorType::Rgba8)
            .expect("encode material test texture");
        GltfTextureBytes {
            mime_type: String::from("image/png"),
            bytes,
        }
    }

    #[test]
    fn embedded_textures_share_identical_bytes_across_assets_and_keep_color_roles() {
        let Ok((device, queue, _)) = crate::SceneRenderer::new_headless() else {
            return;
        };
        let mut cache = MaterialGpuCache::new(&device, &queue);
        let same_bytes = [rgba_png([64, 128, 192, 255])];
        let new_bytes = [rgba_png([192, 128, 64, 255])];
        let first = cache
            .resolve_embedded_texture(&device, &queue, "first.glb", 0, &same_bytes, true, false)
            .unwrap()
            .clone();
        assert_eq!(
            cache.resolve_embedded_texture(&device, &queue, "second.glb", 0, &same_bytes, true, false),
            Some(&first)
        );

        let linear = cache
            .resolve_embedded_texture(&device, &queue, "first.glb", 0, &same_bytes, false, false)
            .unwrap()
            .clone();
        assert_ne!(first, linear);
        assert_ne!(
            cache.resolve_embedded_texture(&device, &queue, "first.glb", 0, &same_bytes, false, true),
            Some(&linear)
        );
        assert_eq!(cache.embedded_texture_pool.bytes, 3 * same_bytes[0].bytes.len());

        cache.invalidate("first.glb");
        assert_ne!(
            cache.resolve_embedded_texture(&device, &queue, "first.glb", 0, &new_bytes, true, false),
            Some(&first)
        );
        assert_eq!(
            cache.resolve_embedded_texture(&device, &queue, "second.glb", 0, &same_bytes, true, false),
            Some(&first)
        );
    }
}
