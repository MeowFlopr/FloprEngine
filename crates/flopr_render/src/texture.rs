use crate::font;
use flopr_core::AssetPack;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use std::time::{Duration, SystemTime};

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
struct Instant;

#[cfg(target_arch = "wasm32")]
impl Instant {
    fn now() -> Self {
        Self
    }

    fn duration_since(&self, _earlier: Self) -> Duration {
        Duration::ZERO
    }
}

struct CachedGpuTexture {
    view: wgpu::TextureView,
    size: [u32; 2],
    modified: Option<SystemTime>,
    last_checked: Instant,
}

pub struct TextureCache {
    pub bind_group_layout: wgpu::BindGroupLayout,
    sampler_nearest: wgpu::Sampler,
    sampler_linear: wgpu::Sampler,
    sampler_nearest_repeat: wgpu::Sampler,
    sampler_linear_repeat: wgpu::Sampler,
    white_bind_group: wgpu::BindGroup,
    font_bind_group: wgpu::BindGroup,
    brand_logo_bind_group: Option<wgpu::BindGroup>,
    gpu_textures: HashMap<PathBuf, CachedGpuTexture>,
    dimensions_cache: HashMap<PathBuf, ([u32; 2], Option<SystemTime>, Instant)>,
    bind_groups: HashMap<(PathBuf, bool, bool), wgpu::BindGroup>,
    virtual_bind_groups: HashMap<(String, bool, bool), wgpu::BindGroup>,
}

impl TextureCache {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("texture_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let sampler_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_sampler_nearest"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let sampler_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_sampler_linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let sampler_nearest_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_sampler_nearest_repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let sampler_linear_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_sampler_linear_repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let white_bind_group = create_bind_group_from_rgba(
            device,
            queue,
            &bind_group_layout,
            &sampler_nearest,
            1,
            1,
            &[255, 255, 255, 255],
            "flopr_white_tex",
        );

        let (fw, fh, font_rgba) = font::build_font_atlas_rgba();
        let font_bind_group = create_bind_group_from_rgba(
            device,
            queue,
            &bind_group_layout,
            &sampler_nearest,
            fw,
            fh,
            &font_rgba,
            "flopr_bitmap_font",
        );

        Self {
            bind_group_layout,
            sampler_nearest,
            sampler_linear,
            sampler_nearest_repeat,
            sampler_linear_repeat,
            white_bind_group,
            font_bind_group,
            brand_logo_bind_group: None,
            gpu_textures: HashMap::new(),
            dimensions_cache: HashMap::new(),
            bind_groups: HashMap::new(),
            virtual_bind_groups: HashMap::new(),
        }
    }

    pub fn white_bind_group(&self) -> &wgpu::BindGroup {
        &self.white_bind_group
    }

    pub fn font_bind_group(&self) -> &wgpu::BindGroup {
        &self.font_bind_group
    }

    pub fn ensure_brand_logo(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.brand_logo_bind_group.is_some() {
            return;
        }
        if let Ok(img) = image::load_from_memory(flopr_core::FLOPR_LOGO_256_PNG) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            self.brand_logo_bind_group = Some(create_bind_group_from_rgba(
                device,
                queue,
                &self.bind_group_layout,
                &self.sampler_linear,
                w,
                h,
                rgba.as_raw(),
                "flopr_brand_logo",
            ));
        }
    }

    pub fn brand_logo_bind_group(&self) -> &wgpu::BindGroup {
        self.brand_logo_bind_group
            .as_ref()
            .unwrap_or(&self.white_bind_group)
    }

    pub fn create_linear_texture_and_bind_group(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        rgba: &[u8],
        label: &str,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let w = width.max(1);
        let h = height.max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = create_bind_group_from_view(
            device,
            &self.bind_group_layout,
            &view,
            &self.sampler_linear,
            label,
        );
        (texture, bg)
    }

    pub fn update_texture_subrect(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        rgba: &[u8],
    ) {
        if w == 0 || h == 0 {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn clear_dynamic(&mut self) {
        self.gpu_textures.clear();
        self.dimensions_cache.clear();
        self.bind_groups.clear();
        self.virtual_bind_groups.clear();
    }

    pub fn register_virtual_texture(
        &mut self,
        device: &wgpu::Device,
        key: &str,
        view: &wgpu::TextureView,
        rebuilt: bool,
    ) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        if !rebuilt
            && self
                .virtual_bind_groups
                .contains_key(&(trimmed.to_string(), false, false))
        {
            return;
        }
        for pixel_art in [false, true] {
            for repeat in [false, true] {
                let sampler = match (pixel_art, repeat) {
                    (true, false) => &self.sampler_nearest,
                    (false, false) => &self.sampler_linear,
                    (true, true) => &self.sampler_nearest_repeat,
                    (false, true) => &self.sampler_linear_repeat,
                };
                let bg = create_bind_group_from_view(
                    device,
                    &self.bind_group_layout,
                    view,
                    sampler,
                    trimmed,
                );
                self.virtual_bind_groups
                    .insert((trimmed.to_string(), pixel_art, repeat), bg);
            }
        }
    }

    pub fn texture_dimensions(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel_path: &str,
    ) -> Option<[u32; 2]> {
        let trimmed = rel_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(p) = pack
            && let Some(bytes) = p.read_bytes(trimmed)
        {
            let key = PathBuf::from(trimmed);
            if let Some(cached) = self.gpu_textures.get(&key) {
                return Some(cached.size);
            }
            if let Some(&(size, _, _)) = self.dimensions_cache.get(&key) {
                return Some(size);
            }
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()?;
            let size = [w.max(1), h.max(1)];
            self.dimensions_cache
                .insert(key, (size, None, Instant::now()));
            return Some(size);
        }

        let full = resolve_texture_path(project_root, trimmed);
        let now = Instant::now();
        if let Some(cached) = self.gpu_textures.get_mut(&full) {
            if now.duration_since(cached.last_checked) < Duration::from_millis(500) {
                return Some(cached.size);
            }
            let modified = fs::metadata(&full).and_then(|m| m.modified()).ok();
            if cached.modified == modified {
                cached.last_checked = now;
                return Some(cached.size);
            }
        }
        if let Some(cached) = self.dimensions_cache.get_mut(&full) {
            if now.duration_since(cached.2) < Duration::from_millis(500) {
                return Some(cached.0);
            }
            let modified = fs::metadata(&full).and_then(|m| m.modified()).ok();
            if cached.1 == modified {
                cached.2 = now;
                return Some(cached.0);
            }
        }

        let modified = fs::metadata(&full).and_then(|m| m.modified()).ok();
        let (w, h) = image::image_dimensions(&full).ok()?;
        let size = [w.max(1), h.max(1)];
        self.dimensions_cache.insert(full, (size, modified, now));
        Some(size)
    }

    pub fn ensure_loaded_ex(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel_path: Option<&str>,
        pixel_art: bool,
        repeat: bool,
    ) {
        let Some(rel) = rel_path else {
            return;
        };
        let trimmed = rel.trim();
        if trimmed.is_empty() || trimmed.starts_with("rt:") {
            return;
        }
        let sampler = match (pixel_art, repeat) {
            (true, false) => &self.sampler_nearest,
            (false, false) => &self.sampler_linear,
            (true, true) => &self.sampler_nearest_repeat,
            (false, true) => &self.sampler_linear_repeat,
        };
        if let Some(p) = pack
            && let Some(bytes) = p.read_bytes(trimmed)
        {
            let tex_key = PathBuf::from(trimmed);
            let bg_key = (tex_key.clone(), pixel_art, repeat);
            if self.bind_groups.contains_key(&bg_key) {
                return;
            }
            if !self.gpu_textures.contains_key(&tex_key) {
                let Ok(img) = image::load_from_memory(bytes) else {
                    return;
                };
                let rgba = img.into_rgba8();
                let (w, h) = rgba.dimensions();
                let view = upload_rgba_texture_view(
                    device,
                    queue,
                    w.max(1),
                    h.max(1),
                    rgba.as_raw(),
                    trimmed,
                );
                self.gpu_textures.insert(
                    tex_key.clone(),
                    CachedGpuTexture {
                        view,
                        size: [w.max(1), h.max(1)],
                        modified: None,
                        last_checked: Instant::now(),
                    },
                );
            }
            if let Some(gpu) = self.gpu_textures.get(&tex_key) {
                let bind_group = create_bind_group_from_view(
                    device,
                    &self.bind_group_layout,
                    &gpu.view,
                    sampler,
                    trimmed,
                );
                self.bind_groups.insert(bg_key, bind_group);
            }
            return;
        }

        let full = resolve_texture_path(project_root, trimmed);
        let bg_key = (full.clone(), pixel_art, repeat);
        let now = Instant::now();
        let reuse_existing = if let Some(cached) = self.gpu_textures.get_mut(&full) {
            if now.duration_since(cached.last_checked) < Duration::from_millis(500) {
                true
            } else {
                let modified = fs::metadata(&full).and_then(|m| m.modified()).ok();
                cached.last_checked = now;
                cached.modified == modified
            }
        } else {
            false
        };

        if reuse_existing {
            if !self.bind_groups.contains_key(&bg_key)
                && let Some(gpu) = self.gpu_textures.get(&full)
            {
                let bind_group = create_bind_group_from_view(
                    device,
                    &self.bind_group_layout,
                    &gpu.view,
                    sampler,
                    trimmed,
                );
                self.bind_groups.insert(bg_key, bind_group);
            }
            return;
        }

        let modified = fs::metadata(&full).and_then(|m| m.modified()).ok();
        let Ok(img) = image::open(&full) else {
            return;
        };
        let rgba = img.into_rgba8();
        let (w, h) = rgba.dimensions();
        let view = upload_rgba_texture_view(
            device,
            queue,
            w.max(1),
            h.max(1),
            rgba.as_raw(),
            trimmed,
        );
        for pa in [false, true] {
            for rep in [false, true] {
                self.bind_groups.remove(&(full.clone(), pa, rep));
            }
        }
        let bind_group = create_bind_group_from_view(
            device,
            &self.bind_group_layout,
            &view,
            sampler,
            trimmed,
        );
        self.gpu_textures.insert(
            full.clone(),
            CachedGpuTexture {
                view,
                size: [w.max(1), h.max(1)],
                modified,
                last_checked: now,
            },
        );
        self.dimensions_cache
            .insert(full, ([w.max(1), h.max(1)], modified, now));
        self.bind_groups.insert(bg_key, bind_group);
    }

    pub fn get_bind_group_ex(
        &self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel_path: Option<&str>,
        pixel_art: bool,
        repeat: bool,
    ) -> &wgpu::BindGroup {
        let Some(rel) = rel_path else {
            return &self.white_bind_group;
        };
        let trimmed = rel.trim();
        if trimmed.is_empty() {
            return &self.white_bind_group;
        }
        if trimmed.starts_with("rt:") {
            return self
                .virtual_bind_groups
                .get(&(trimmed.to_string(), pixel_art, repeat))
                .unwrap_or(&self.white_bind_group);
        }
        if let Some(p) = pack
            && p.read_bytes(trimmed).is_some()
        {
            return self
                .bind_groups
                .get(&(PathBuf::from(trimmed), pixel_art, repeat))
                .unwrap_or(&self.white_bind_group);
        }
        let full = resolve_texture_path(project_root, trimmed);
        self.bind_groups
            .get(&(full, pixel_art, repeat))
            .unwrap_or(&self.white_bind_group)
    }

    pub fn invalidate(&mut self, project_root: Option<&Path>, rel_path: &str) {
        let trimmed = rel_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let full = resolve_texture_path(project_root, trimmed);
        let rel_buf = PathBuf::from(trimmed);
        self.gpu_textures.remove(&full);
        self.gpu_textures.remove(&rel_buf);
        self.dimensions_cache.remove(&full);
        self.dimensions_cache.remove(&rel_buf);
        for pixel_art in [false, true] {
            for repeat in [false, true] {
                self.bind_groups.remove(&(full.clone(), pixel_art, repeat));
                self.bind_groups
                    .remove(&(rel_buf.clone(), pixel_art, repeat));
            }
        }
    }
}

fn resolve_texture_path(project_root: Option<&Path>, rel: &str) -> PathBuf {
    let p = PathBuf::from(rel);
    if p.is_absolute() {
        p
    } else if let Some(root) = project_root {
        root.join(p)
    } else {
        p
    }
}

fn upload_rgba_texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_bind_group_from_view(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

#[allow(clippy::too_many_arguments)]
fn create_bind_group_from_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::BindGroup {
    let view = upload_rgba_texture_view(device, queue, width, height, rgba, label);
    create_bind_group_from_view(device, layout, &view, sampler, label)
}
