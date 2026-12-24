use crate::render3d::outline::MSAA_SAMPLE_COUNT;
use std::collections::HashMap;

pub(crate) struct RttTarget3D {
    pub width: u32,
    pub height: u32,
    pub _msaa_hdr_texture: wgpu::Texture,
    pub msaa_hdr_view: wgpu::TextureView,
    pub _hdr_texture: wgpu::Texture,
    pub hdr_view: wgpu::TextureView,
    pub _msaa_depth_texture: wgpu::Texture,
    pub msaa_depth_view: wgpu::TextureView,
    pub output_texture: wgpu::Texture,
    pub output_view: wgpu::TextureView,
}

impl RttTarget3D {
    fn new(
        device: &wgpu::Device,
        key: &str,
        width: u32,
        height: u32,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let w = width.clamp(32, 1024);
        let h = height.clamp(32, 1024);
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let msaa_hdr_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{key}_msaa_hdr")),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_hdr_view = msaa_hdr_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let hdr_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{key}_hdr")),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let hdr_view = hdr_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let msaa_depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{key}_msaa_depth")),
            size,
            mip_level_count: 1,
            sample_count: MSAA_SAMPLE_COUNT,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_depth_view = msaa_depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("{key}_out")),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            width: w,
            height: h,
            _msaa_hdr_texture: msaa_hdr_texture,
            msaa_hdr_view,
            _hdr_texture: hdr_texture,
            hdr_view,
            _msaa_depth_texture: msaa_depth_texture,
            msaa_depth_view,
            output_texture,
            output_view,
        }
    }
}

#[derive(Default)]
pub(crate) struct RttCache3D {
    targets: HashMap<String, RttTarget3D>,
}

impl RttCache3D {
    pub fn ensure_target(
        &mut self,
        device: &wgpu::Device,
        key: &str,
        width: u32,
        height: u32,
        target_format: wgpu::TextureFormat,
    ) -> (&RttTarget3D, bool) {
        let w = width.clamp(32, 1024);
        let h = height.clamp(32, 1024);
        let needs_rebuild = match self.targets.get(key) {
            Some(t) => t.width != w || t.height != h,
            None => true,
        };
        if needs_rebuild {
            let t = RttTarget3D::new(device, key, w, h, target_format);
            self.targets.insert(key.to_string(), t);
        }
        (self.targets.get(key).unwrap(), needs_rebuild)
    }

    pub fn clear(&mut self) {
        self.targets.clear();
    }
}
