use crate::types::srgb_to_linear;
use flopr_core::EngineWorld;
use std::collections::HashMap;

const HDRI_MIP_LEVELS: u32 = 5;

pub(crate) fn f32_to_f16(val: f32) -> u16 {
    let clamped = if val.is_nan() {
        0.0
    } else {
        val.clamp(-65504.0, 65504.0)
    };
    let bits = clamped.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let frac = bits & 0x007f_ffff;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let mant = (frac | 0x0080_0000) >> (1 - exp);
        return sign | ((mant + 0x1000) >> 13) as u16;
    }
    if exp >= 31 {
        return sign | 0x7bff;
    }
    sign | ((exp as u16) << 10) | ((frac + 0x1000) >> 13) as u16
}

fn rgbe_to_linear(r: u8, g: u8, b: u8, e: u8) -> [f32; 4] {
    if e == 0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let scale = 2.0_f32.powi(e as i32 - 136);
    [
        ((r as f32) + 0.5) * scale,
        ((g as f32) + 0.5) * scale,
        ((b as f32) + 0.5) * scale,
        1.0,
    ]
}

pub(crate) fn decode_radiance_hdr(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 4]>), String> {
    let mut pos = 0usize;
    let mut header_end = None;
    let mut resolution_line = None;
    let mut prev_nl = 0usize;
    while pos < bytes.len() {
        if bytes[pos] == b'\n' {
            let line = std::str::from_utf8(&bytes[prev_nl..pos])
                .unwrap_or("")
                .trim_end_matches('\r');
            if line.starts_with("-Y ") || line.starts_with("+Y ") {
                resolution_line = Some(line.to_string());
                header_end = Some(pos + 1);
                break;
            }
            prev_nl = pos + 1;
        }
        pos += 1;
    }
    let (res_line, data_start) = resolution_line
        .zip(header_end)
        .ok_or_else(|| String::from("Missing Radiance HDR resolution header"))?;

    let parts: Vec<&str> = res_line.split_whitespace().collect();
    if parts.len() != 4 {
        return Err(String::from("Invalid Radiance HDR dimensions line"));
    }
    let flip_y = parts[0] == "+Y";
    let h: usize = parts[1].parse().map_err(|_| String::from("Invalid HDR height"))?;
    let w: usize = parts[3].parse().map_err(|_| String::from("Invalid HDR width"))?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(format!("Unsupported HDR dimensions {w}x{h}"));
    }

    let mut cur = data_start;
    let mut pixels = vec![[0.0_f32; 4]; w * h];
    let mut scanline = vec![0u8; w * 4];

    for y in 0..h {
        let dst_y = if flip_y { h - 1 - y } else { y };
        if cur + 4 > bytes.len() {
            return Err(String::from("Unexpected EOF in Radiance HDR scanline"));
        }
        let b0 = bytes[cur];
        let b1 = bytes[cur + 1];
        let b2 = bytes[cur + 2];
        let b3 = bytes[cur + 3];
        if b0 == 2 && b1 == 2 && (b2 & 0x80) == 0 && (((b2 as usize) << 8) | b3 as usize) == w {
            cur += 4;
            for ch in 0..4 {
                let mut x = 0usize;
                while x < w {
                    if cur >= bytes.len() {
                        return Err(String::from("Unexpected EOF in HDR RLE"));
                    }
                    let count = bytes[cur];
                    cur += 1;
                    if count > 128 {
                        let run = (count - 128) as usize;
                        if cur >= bytes.len() || x + run > w {
                            return Err(String::from("Corrupt HDR RLE run"));
                        }
                        let val = bytes[cur];
                        cur += 1;
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = val;
                        }
                        x += run;
                    } else {
                        let run = count as usize;
                        if run == 0 || cur + run > bytes.len() || x + run > w {
                            return Err(String::from("Corrupt HDR RLE literal"));
                        }
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = bytes[cur + k];
                        }
                        cur += run;
                        x += run;
                    }
                }
            }
        } else {
            let needed = w * 4;
            if cur + needed > bytes.len() {
                return Err(String::from("Unexpected EOF in uncompressed HDR"));
            }
            scanline.copy_from_slice(&bytes[cur..cur + needed]);
            cur += needed;
        }
        let row_off = dst_y * w;
        for x in 0..w {
            let base = x * 4;
            pixels[row_off + x] = rgbe_to_linear(
                scanline[base],
                scanline[base + 1],
                scanline[base + 2],
                scanline[base + 3],
            );
        }
    }

    Ok((w as u32, h as u32, pixels))
}

fn decode_hdri_or_ldr(bytes: &[u8]) -> Result<(u32, u32, Vec<[f32; 4]>), String> {
    if bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE") {
        return decode_radiance_hdr(bytes);
    }
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Unsupported HDRI/panorama image: {e}"))?
        .into_rgba8();
    let (w, h) = img.dimensions();
    let pixels = img
        .pixels()
        .map(|px| {
            [
                srgb_to_linear(px[0] as f32 / 255.0),
                srgb_to_linear(px[1] as f32 / 255.0),
                srgb_to_linear(px[2] as f32 / 255.0),
                1.0,
            ]
        })
        .collect();
    Ok((w, h, pixels))
}

fn sample_equirect_spherical(src: &[[f32; 4]], sw: usize, sh: usize, x: isize, y: isize) -> [f32; 4] {
    let mut sy = y;
    let mut sx = x;
    if sy < 0 {
        sy = (-sy - 1).min(sh as isize - 1);
        sx += sw as isize / 2;
    } else if sy >= sh as isize {
        sy = (2 * sh as isize - 1 - sy).clamp(0, sh as isize - 1);
        sx += sw as isize / 2;
    }
    let wx = sx.rem_euclid(sw as isize) as usize;
    let wy = sy as usize;
    src[wy * sw + wx]
}

fn blur_downsample_mip(src: &[[f32; 4]], sw: usize, sh: usize) -> (usize, usize, Vec<[f32; 4]>) {
    let dw = (sw / 2).max(1);
    let dh = (sh / 2).max(1);
    let weights = [0.10_f32, 0.22, 0.36, 0.22, 0.10];
    let mut horiz = vec![[0.0_f32; 4]; sw * sh];
    for y in 0..sh {
        let theta = ((y as f32 + 0.5) / sh as f32) * std::f32::consts::PI;
        let lat_stretch = (1.0 / theta.sin().max(0.2)).min(4.0);
        let step_x = lat_stretch.round() as isize;
        for x in 0..sw {
            let mut acc = [0.0_f32; 4];
            for (k, &wt) in weights.iter().enumerate() {
                let offset = (k as isize - 2) * step_x;
                let p = sample_equirect_spherical(src, sw, sh, x as isize + offset, y as isize);
                acc[0] += p[0] * wt;
                acc[1] += p[1] * wt;
                acc[2] += p[2] * wt;
            }
            acc[3] = 1.0;
            horiz[y * sw + x] = acc;
        }
    }
    let mut out = vec![[0.0_f32; 4]; dw * dh];
    for y in 0..dh {
        let sy_base = (y * 2).min(sh - 1) as isize;
        for x in 0..dw {
            let sx = (x * 2).min(sw - 1) as isize;
            let mut acc = [0.0_f32; 4];
            for (k, &wt) in weights.iter().enumerate() {
                let p = sample_equirect_spherical(&horiz, sw, sh, sx, sy_base + k as isize - 2);
                acc[0] += p[0] * wt;
                acc[1] += p[1] * wt;
                acc[2] += p[2] * wt;
            }
            acc[3] = 1.0;
            out[y * dw + x] = acc;
        }
    }
    (dw, dh, out)
}

fn pack_rgba16f(pixels: &[[f32; 4]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(pixels.len() * 8);
    for px in pixels {
        for &c in px {
            bytes.extend_from_slice(&f32_to_f16(c).to_le_bytes());
        }
    }
    bytes
}

struct LoadedHdri {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

pub(crate) struct HdriIblCache {
    fallback_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    cache: HashMap<String, Option<LoadedHdri>>,
    active_path: Option<String>,
}

impl HdriIblCache {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let fallback_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_hdri_fallback"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let zero_bytes = pack_rgba16f(&[[0.0, 0.0, 0.0, 1.0]]);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &fallback_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &zero_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let fallback_view = fallback_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_hdri_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            fallback_view,
            sampler,
            cache: HashMap::new(),
            active_path: None,
        }
    }

    pub fn invalidate(&mut self, rel_path: &str) {
        self.cache.remove(rel_path);
        if self.active_path.as_deref() == Some(rel_path) {
            self.active_path = None;
        }
    }

    pub fn sync(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        hdri_path: Option<&str>,
    ) -> bool {
        let next = hdri_path.map(str::trim).filter(|s| !s.is_empty());
        if let Some(key) = next
            && !self.cache.contains_key(key)
        {
            let loaded = world
                .read_project_bytes(key)
                .ok()
                .and_then(|bytes| decode_hdri_or_ldr(&bytes).ok())
                .map(|(w, h, pixels)| upload_mipmapped_hdri(device, queue, w, h, pixels));
            self.cache.insert(key.to_string(), loaded);
            let changed = self.active_path.as_deref() != Some(key);
            self.active_path = Some(key.to_string());
            return changed;
        }
        let changed = self.active_path.as_deref() != next;
        self.active_path = next.map(str::to_string);
        changed
    }

    pub fn has_hdri(&self) -> bool {
        self.active_path
            .as_deref()
            .and_then(|k| self.cache.get(k))
            .is_some_and(Option::is_some)
    }

    pub fn view(&self) -> &wgpu::TextureView {
        self.active_path
            .as_deref()
            .and_then(|k| self.cache.get(k))
            .and_then(Option::as_ref)
            .map(|h| &h.view)
            .unwrap_or(&self.fallback_view)
    }
}

fn upload_mipmapped_hdri(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    mut level_pixels: Vec<[f32; 4]>,
) -> LoadedHdri {
    let max_mips = HDRI_MIP_LEVELS.min(w.max(h).ilog2() + 1).max(1);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("flopr_hdri_env_tex"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: max_mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut cw = w as usize;
    let mut ch = h as usize;
    for mip in 0..max_mips {
        let bytes = pack_rgba16f(&level_pixels);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((cw * 8) as u32),
                rows_per_image: Some(ch as u32),
            },
            wgpu::Extent3d {
                width: cw as u32,
                height: ch as u32,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 < max_mips {
            let (nw, nh, next) = blur_downsample_mip(&level_pixels, cw, ch);
            cw = nw;
            ch = nh;
            level_pixels = next;
        }
    }
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    LoadedHdri {
        _texture: tex,
        view,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_synthetic_radiance_hdr_and_f16_conversion() {
        let mut hdr = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 2\n".to_vec();
        hdr.extend_from_slice(&[128, 128, 128, 128]);
        hdr.extend_from_slice(&[255, 128, 64, 130]);
        let (w, h, px) = decode_radiance_hdr(&hdr).unwrap();
        assert_eq!((w, h), (2, 1));
        assert!((px[0][0] - 0.5).abs() < 0.05);
        assert!(px[1][0] > px[1][1] && px[1][1] > px[1][2]);
        assert_eq!(f32_to_f16(1.0), 0x3c00);
        assert_eq!(f32_to_f16(0.0), 0x0000);
    }

    #[test]
    fn equirect_downsample_wraps_seam_and_poles() {
        let sw = 8;
        let sh = 4;
        let mut img = vec![[0.0_f32, 0.0, 0.0, 1.0]; sw * sh];
        for y in 0..sh {
            img[y * sw] = [1.0, 0.0, 0.0, 1.0];
            img[y * sw + (sw - 1)] = [1.0, 0.0, 0.0, 1.0];
        }
        img[0 * sw + 4] = [0.0, 1.0, 0.0, 1.0];
        let (dw, dh, out) = blur_downsample_mip(&img, sw, sh);
        assert_eq!((dw, dh), (4, 2));
        assert!(out[0][0] > 0.25 && out[dw - 1][0] > 0.05);
        assert!(out[0][1] > 0.0, "pole wrap should share energy across +PI longitude");
    }
}
