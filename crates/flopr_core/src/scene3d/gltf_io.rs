use crate::scene3d::components3d::{AlphaMode3D, Material3D};
use crate::scene3d::mesh_data::{MeshData3D, MeshVertex3D};
use crate::scene3d::skeleton::{
    AnimChannel3D, AnimClip3D, AnimInterpolation3D, AnimPath3D, Animator3D, Joint3D,
    NodePoseRest3D, Skeleton3D, evaluate_node_matrices_named,
    evaluate_skinning_matrices_with_nodes,
};
use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

fn clean_weight(w: f32) -> f32 {
    if w.is_finite() && w > 0.0 { w } else { 0.0 }
}

fn normalize_skin_weights(w: [f32; 4]) -> [f32; 4] {
    let w0 = clean_weight(w[0]);
    let w1 = clean_weight(w[1]);
    let w2 = clean_weight(w[2]);
    let w3 = clean_weight(w[3]);
    let sum = w0 + w1 + w2 + w3;
    if sum > 1e-6 {
        [w0 / sum, w1 / sum, w2 / sum, w3 / sum]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    }
}

#[derive(Debug, Error)]
pub enum GltfError {
    #[error("Invalid GLB or glTF header: {0}")]
    InvalidFormat(String),
    #[error("Unsupported glTF feature: {0}")]
    Unsupported(String),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct GltfTextureBytes {
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct GltfMaterialEntry {
    pub material: Material3D,
    pub albedo_tex_index: Option<usize>,
    pub mr_tex_index: Option<usize>,
    pub normal_tex_index: Option<usize>,
    pub ao_tex_index: Option<usize>,
    pub emissive_tex_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GltfPrimitive {
    pub mesh: MeshData3D,
    pub material_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GltfMeshEntry {
    pub name: String,
    pub primitives: Vec<GltfPrimitive>,
}

#[derive(Debug, Clone)]
pub struct GltfNode {
    pub name: String,
    pub parent: Option<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh_index: Option<usize>,
    pub skin_index: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct GltfSceneAsset {
    pub character: bool,
    pub single_primitive: bool,
    pub meshes: Vec<GltfMeshEntry>,
    pub materials: Vec<GltfMaterialEntry>,
    pub textures: Vec<GltfTextureBytes>,
    pub nodes: Vec<GltfNode>,
    pub skeletons: Vec<Skeleton3D>,
    pub animations: Vec<AnimClip3D>,
}

impl GltfSceneAsset {
    pub fn evaluate_nodes(&self, animator: Option<&Animator3D>) -> Vec<Mat4> {
        let rest: Vec<NodePoseRest3D> = self
            .nodes
            .iter()
            .map(|n| NodePoseRest3D {
                parent: n.parent,
                translation: n.translation,
                rotation: n.rotation,
                scale: n.scale,
            })
            .collect();
        let names: Vec<String> = self.nodes.iter().map(|n| n.name.clone()).collect();
        evaluate_node_matrices_named(&rest, &names, &self.animations, animator)
    }

    pub fn evaluate_skin(
        &self,
        skin_index: usize,
        mesh_node_index: Option<usize>,
        node_globals: &[Mat4],
    ) -> Vec<Mat4> {
        let Some(skel) = self.skeletons.get(skin_index) else {
            return Vec::new();
        };
        evaluate_skinning_matrices_with_nodes(skel, node_globals, mesh_node_index)
    }
}

#[derive(Deserialize)]
struct RawGltf {
    #[serde(default)]
    buffers: Vec<RawBuffer>,
    #[serde(default, rename = "bufferViews")]
    buffer_views: Vec<RawBufferView>,
    #[serde(default)]
    accessors: Vec<RawAccessor>,
    #[serde(default)]
    images: Vec<RawImage>,
    #[serde(default)]
    textures: Vec<RawTexture>,
    #[serde(default)]
    samplers: Vec<RawSampler>,
    #[serde(default)]
    materials: Vec<RawMaterial>,
    #[serde(default)]
    meshes: Vec<RawMesh>,
    #[serde(default)]
    nodes: Vec<RawNode>,
    #[serde(default)]
    skins: Vec<RawSkin>,
    #[serde(default)]
    animations: Vec<RawAnimation>,
}

#[derive(Deserialize)]
struct RawBuffer {
    uri: Option<String>,
}

#[derive(Deserialize)]
struct RawBufferView {
    buffer: usize,
    #[serde(default)]
    byte_offset: usize,
    #[serde(rename = "byteLength")]
    byte_length: usize,
    #[serde(rename = "byteStride")]
    byte_stride: Option<usize>,
}

#[derive(Deserialize)]
struct RawBufferViewSerde {
    buffer: usize,
    #[serde(default, rename = "byteOffset")]
    byte_offset: usize,
    #[serde(rename = "byteLength")]
    byte_length: usize,
    #[serde(rename = "byteStride")]
    byte_stride: Option<usize>,
}

#[derive(Deserialize)]
struct RawAccessor {
    #[serde(rename = "bufferView")]
    buffer_view: Option<usize>,
    #[serde(default, rename = "byteOffset")]
    byte_offset: usize,
    #[serde(rename = "componentType")]
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    normalized: bool,
}

#[derive(Deserialize)]
struct RawImage {
    uri: Option<String>,
    #[serde(rename = "bufferView")]
    buffer_view: Option<usize>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
}

#[derive(Deserialize)]
struct RawTexture {
    source: Option<usize>,
    sampler: Option<usize>,
}

#[derive(Deserialize)]
struct RawSampler {
    #[serde(rename = "magFilter")]
    mag_filter: Option<u32>,
    #[serde(rename = "minFilter")]
    min_filter: Option<u32>,
}

#[derive(Deserialize)]
struct RawTexInfo {
    index: usize,
}

#[derive(Deserialize)]
struct RawNormalTexInfo {
    index: usize,
    #[serde(default = "default_one")]
    scale: f32,
}

#[derive(Deserialize)]
struct RawOcclusionTexInfo {
    index: usize,
    #[serde(default = "default_one")]
    strength: f32,
}

fn default_one() -> f32 {
    1.0
}

fn read_rgb_extra(extras: &serde_json::Value, key: &str) -> Option<[f32; 3]> {
    let arr = extras.get(key)?.as_array()?;
    if arr.len() < 3 {
        return None;
    }
    Some([
        (arr[0].as_f64()? as f32).clamp(0.0, 1.0),
        (arr[1].as_f64()? as f32).clamp(0.0, 1.0),
        (arr[2].as_f64()? as f32).clamp(0.0, 1.0),
    ])
}

#[derive(Deserialize, Default)]
struct RawPbr {
    #[serde(rename = "baseColorFactor")]
    base_color_factor: Option<[f32; 4]>,
    #[serde(rename = "baseColorTexture")]
    base_color_texture: Option<RawTexInfo>,
    #[serde(rename = "metallicFactor")]
    metallic_factor: Option<f32>,
    #[serde(rename = "roughnessFactor")]
    roughness_factor: Option<f32>,
    #[serde(rename = "metallicRoughnessTexture")]
    metallic_roughness_texture: Option<RawTexInfo>,
}

#[derive(Deserialize)]
struct RawMaterial {
    #[serde(default, rename = "pbrMetallicRoughness")]
    pbr_metallic_roughness: RawPbr,
    #[serde(rename = "normalTexture")]
    normal_texture: Option<RawNormalTexInfo>,
    #[serde(rename = "occlusionTexture")]
    occlusion_texture: Option<RawOcclusionTexInfo>,
    #[serde(rename = "emissiveTexture")]
    emissive_texture: Option<RawTexInfo>,
    #[serde(rename = "emissiveFactor")]
    emissive_factor: Option<[f32; 3]>,
    #[serde(rename = "alphaMode")]
    alpha_mode: Option<String>,
    #[serde(rename = "alphaCutoff")]
    alpha_cutoff: Option<f32>,
    #[serde(default, rename = "doubleSided")]
    double_sided: bool,
    #[serde(default)]
    extras: Option<serde_json::Value>,
    #[serde(default)]
    extensions: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawMesh {
    name: Option<String>,
    primitives: Vec<RawPrimitive>,
}

#[derive(Deserialize)]
struct RawPrimitive {
    attributes: HashMap<String, usize>,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
}

#[derive(Deserialize)]
struct RawNode {
    name: Option<String>,
    #[serde(default)]
    children: Vec<usize>,
    translation: Option<[f32; 3]>,
    rotation: Option<[f32; 4]>,
    scale: Option<[f32; 3]>,
    matrix: Option<[f32; 16]>,
    mesh: Option<usize>,
    skin: Option<usize>,
}

#[derive(Deserialize)]
struct RawSkin {
    #[serde(rename = "inverseBindMatrices")]
    inverse_bind_matrices: Option<usize>,
    joints: Vec<usize>,
}

#[derive(Deserialize)]
struct RawAnimation {
    name: Option<String>,
    channels: Vec<RawAnimChannel>,
    samplers: Vec<RawAnimSampler>,
    #[serde(default)]
    extras: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawAnimChannel {
    sampler: usize,
    target: RawAnimTarget,
}

#[derive(Deserialize)]
struct RawAnimTarget {
    node: Option<usize>,
    path: String,
}

#[derive(Deserialize)]
struct RawAnimSampler {
    input: usize,
    interpolation: Option<String>,
    output: usize,
}

#[derive(Deserialize)]
struct RawGltfDoc {
    extras: Option<serde_json::Value>,
    #[serde(default)]
    buffers: Vec<RawBuffer>,
    #[serde(default, rename = "bufferViews")]
    buffer_views: Vec<RawBufferViewSerde>,
    #[serde(default)]
    accessors: Vec<RawAccessor>,
    #[serde(default)]
    images: Vec<RawImage>,
    #[serde(default)]
    textures: Vec<RawTexture>,
    #[serde(default)]
    samplers: Vec<RawSampler>,
    #[serde(default)]
    materials: Vec<RawMaterial>,
    #[serde(default)]
    meshes: Vec<RawMesh>,
    #[serde(default)]
    nodes: Vec<RawNode>,
    #[serde(default)]
    skins: Vec<RawSkin>,
    #[serde(default)]
    animations: Vec<RawAnimation>,
}

fn decode_base64(input: &str) -> Result<Vec<u8>, GltfError> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() % 4 != 0 {
        return Err(GltfError::InvalidFormat(String::from("Invalid base64 length")));
    }
    let val = |c: u8| -> Result<u8, GltfError> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(GltfError::InvalidFormat(String::from("Invalid base64 byte"))),
        }
    };
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c_pad = chunk[2] == b'=';
        let d_pad = chunk[3] == b'=';
        let c = if c_pad { 0 } else { val(chunk[2])? };
        let d = if d_pad { 0 } else { val(chunk[3])? };
        out.push((a << 2) | (b >> 4));
        if !c_pad {
            out.push((b << 4) | (c >> 2));
        }
        if !d_pad {
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

fn parse_data_uri(uri: &str) -> Result<Option<(String, Vec<u8>)>, GltfError> {
    if let Some(rest) = uri.strip_prefix("data:") {
        let Some((meta, payload)) = rest.split_once(',') else {
            return Err(GltfError::InvalidFormat(String::from("Malformed data URI")));
        };
        let mime = meta.split(';').next().unwrap_or("application/octet-stream").to_string();
        if meta.ends_with(";base64") {
            Ok(Some((mime, decode_base64(payload)?)))
        } else {
            Ok(Some((mime, payload.as_bytes().to_vec())))
        }
    } else {
        Ok(None)
    }
}

fn component_size(component_type: u32) -> usize {
    match component_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => 0,
    }
}

fn element_count(kind: &str) -> usize {
    match kind {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => 0,
    }
}

struct AccessorReader<'a> {
    doc: &'a RawGltf,
    buffers: &'a [Vec<u8>],
}

impl<'a> AccessorReader<'a> {
    fn slice_for(&self, acc_idx: usize) -> Option<(&'a [u8], &RawAccessor, usize)> {
        let acc = self.doc.accessors.get(acc_idx)?;
        let bv_idx = acc.buffer_view?;
        let bv = self.doc.buffer_views.get(bv_idx)?;
        let buf = self.buffers.get(bv.buffer)?;
        let start = bv.byte_offset + acc.byte_offset;
        let end = (bv.byte_offset + bv.byte_length).min(buf.len());
        if start > end {
            return None;
        }
        let comps = element_count(&acc.kind);
        let csize = component_size(acc.component_type);
        let stride = bv.byte_stride.unwrap_or(comps * csize);
        Some((&buf[start..end], acc, stride))
    }

    fn read_scalar_f32(&self, slice: &[u8], comp_type: u32, normalized: bool) -> f32 {
        match comp_type {
            5126 if slice.len() >= 4 => f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]),
            5121 if !slice.is_empty() => {
                let v = slice[0] as f32;
                if normalized { v / 255.0 } else { v }
            }
            5120 if !slice.is_empty() => {
                let v = slice[0] as i8 as f32;
                if normalized { (v / 127.0).max(-1.0) } else { v }
            }
            5123 if slice.len() >= 2 => {
                let v = u16::from_le_bytes([slice[0], slice[1]]) as f32;
                if normalized { v / 65535.0 } else { v }
            }
            5122 if slice.len() >= 2 => {
                let v = i16::from_le_bytes([slice[0], slice[1]]) as f32;
                if normalized { (v / 32767.0).max(-1.0) } else { v }
            }
            5125 if slice.len() >= 4 => u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f32,
            _ => 0.0,
        }
    }

    fn read_f32_vec(&self, acc_idx: usize) -> Vec<f32> {
        let Some((data, acc, stride)) = self.slice_for(acc_idx) else {
            return Vec::new();
        };
        let comps = element_count(&acc.kind);
        let csize = component_size(acc.component_type);
        let mut out = Vec::with_capacity(acc.count * comps);
        for i in 0..acc.count {
            let base = i * stride;
            for c in 0..comps {
                let off = base + c * csize;
                if off + csize <= data.len() {
                    out.push(self.read_scalar_f32(&data[off..], acc.component_type, acc.normalized));
                } else {
                    out.push(0.0);
                }
            }
        }
        out
    }

    fn read_vec2(&self, acc_idx: usize) -> Vec<[f32; 2]> {
        self.read_f32_vec(acc_idx)
            .chunks_exact(2)
            .map(|c| [c[0], c[1]])
            .collect()
    }

    fn read_vec3(&self, acc_idx: usize) -> Vec<[f32; 3]> {
        self.read_f32_vec(acc_idx)
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2]])
            .collect()
    }

    fn read_vec4(&self, acc_idx: usize) -> Vec<[f32; 4]> {
        self.read_f32_vec(acc_idx)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect()
    }

    fn read_mat4(&self, acc_idx: usize) -> Vec<[[f32; 4]; 4]> {
        self.read_f32_vec(acc_idx)
            .chunks_exact(16)
            .map(|c| {
                [
                    [c[0], c[1], c[2], c[3]],
                    [c[4], c[5], c[6], c[7]],
                    [c[8], c[9], c[10], c[11]],
                    [c[12], c[13], c[14], c[15]],
                ]
            })
            .collect()
    }

    fn read_joints(&self, acc_idx: usize) -> Vec<[u16; 4]> {
        let Some((data, acc, stride)) = self.slice_for(acc_idx) else {
            return Vec::new();
        };
        let csize = component_size(acc.component_type);
        let mut out = Vec::with_capacity(acc.count);
        for i in 0..acc.count {
            let base = i * stride;
            let mut j = [0u16; 4];
            for c in 0..4 {
                let off = base + c * csize;
                if off + csize <= data.len() {
                    j[c] = match acc.component_type {
                        5121 => data[off] as u16,
                        5123 => u16::from_le_bytes([data[off], data[off + 1]]),
                        5125 => u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]) as u16,
                        _ => 0,
                    };
                }
            }
            out.push(j);
        }
        out
    }

    fn read_indices(&self, acc_idx: usize) -> Vec<u32> {
        let Some((data, acc, stride)) = self.slice_for(acc_idx) else {
            return Vec::new();
        };
        let csize = component_size(acc.component_type);
        let mut out = Vec::with_capacity(acc.count);
        for i in 0..acc.count {
            let off = i * stride;
            if off + csize > data.len() {
                break;
            }
            let val = match acc.component_type {
                5121 => data[off] as u32,
                5123 => u16::from_le_bytes([data[off], data[off + 1]]) as u32,
                5125 => u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]),
                _ => 0,
            };
            out.push(val);
        }
        out
    }
}

pub fn parse_gltf_bytes(
    bytes: &[u8],
    external_resolver: Option<&dyn Fn(&str) -> Option<Vec<u8>>>,
) -> Result<GltfSceneAsset, GltfError> {
    let (json_bytes, bin_chunk): (&[u8], Option<&[u8]>) = if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if version != 2 {
            return Err(GltfError::Unsupported(format!("GLB version {version}")));
        }
        let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
        let bound = total_len.min(bytes.len());
        let mut cursor = 12usize;
        let mut json_slice: Option<&[u8]> = None;
        let mut bin_slice: Option<&[u8]> = None;
        while cursor + 8 <= bound {
            let chunk_len = u32::from_le_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            let chunk_type = &bytes[cursor + 4..cursor + 8];
            cursor += 8;
            let end = (cursor + chunk_len).min(bound);
            if chunk_type == b"JSON" && json_slice.is_none() {
                json_slice = Some(&bytes[cursor..end]);
            } else if chunk_type == b"BIN\0" && bin_slice.is_none() {
                bin_slice = Some(&bytes[cursor..end]);
            }
            cursor = end;
        }
        let js = json_slice.ok_or_else(|| GltfError::InvalidFormat(String::from("Missing GLB JSON chunk")))?;
        (js, bin_slice)
    } else {
        (bytes, None)
    };

    let raw_doc: RawGltfDoc = serde_json::from_slice(json_bytes)?;
    let doc = RawGltf {
        buffers: raw_doc.buffers,
        buffer_views: raw_doc
            .buffer_views
            .into_iter()
            .map(|bv| RawBufferView {
                buffer: bv.buffer,
                byte_offset: bv.byte_offset,
                byte_length: bv.byte_length,
                byte_stride: bv.byte_stride,
            })
            .collect(),
        accessors: raw_doc.accessors,
        images: raw_doc.images,
        textures: raw_doc.textures,
        samplers: raw_doc.samplers,
        materials: raw_doc.materials,
        meshes: raw_doc.meshes,
        nodes: raw_doc.nodes,
        skins: raw_doc.skins,
        animations: raw_doc.animations,
    };

    let mut buffers: Vec<Vec<u8>> = Vec::with_capacity(doc.buffers.len());
    for (idx, buf) in doc.buffers.iter().enumerate() {
        if idx == 0 && buf.uri.is_none() {
            buffers.push(bin_chunk.map(|s| s.to_vec()).unwrap_or_default());
        } else if let Some(uri) = &buf.uri {
            if let Some((_, decoded)) = parse_data_uri(uri)? {
                buffers.push(decoded);
            } else if let Some(resolver) = external_resolver
                && let Some(ext) = resolver(uri)
            {
                buffers.push(ext);
            } else {
                buffers.push(Vec::new());
            }
        } else {
            buffers.push(Vec::new());
        }
    }

    let mut image_bytes: Vec<GltfTextureBytes> = Vec::with_capacity(doc.images.len());
    for img in &doc.images {
        let mut mime = img.mime_type.clone().unwrap_or_else(|| String::from("image/png"));
        let data = if let Some(bv_idx) = img.buffer_view
            && let Some(bv) = doc.buffer_views.get(bv_idx)
            && let Some(buf) = buffers.get(bv.buffer)
        {
            let start = bv.byte_offset.min(buf.len());
            let end = (bv.byte_offset + bv.byte_length).min(buf.len());
            buf[start..end].to_vec()
        } else if let Some(uri) = &img.uri {
            if let Some((m, decoded)) = parse_data_uri(uri)? {
                mime = m;
                decoded
            } else if let Some(resolver) = external_resolver
                && let Some(ext) = resolver(uri)
            {
                if uri.to_ascii_lowercase().ends_with(".jpg") || uri.to_ascii_lowercase().ends_with(".jpeg") {
                    mime = String::from("image/jpeg");
                }
                ext
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        image_bytes.push(GltfTextureBytes { mime_type: mime, bytes: data });
    }

    let resolve_tex_source = |tex_idx: usize| -> Option<usize> {
        let tex = doc.textures.get(tex_idx)?;
        tex.source.filter(|&s| s < image_bytes.len() && !image_bytes[s].bytes.is_empty())
    };

    let mut materials = Vec::with_capacity(doc.materials.len());
    for m in &doc.materials {
        let pbr = &m.pbr_metallic_roughness;
        let alpha_mode = match m.alpha_mode.as_deref() {
            Some("MASK") => AlphaMode3D::Mask {
                cutoff: m.alpha_cutoff.unwrap_or(0.5),
            },
            Some("BLEND") => AlphaMode3D::Blend,
            _ => AlphaMode3D::Opaque,
        };
        // INVARIANT: glTF `baseColorFactor` and `emissiveFactor` are linear; convert to sRGB for `Material3D`.
        // When unextended emissive exceeds 1.0, normalize channels and fold peak into `emissive_strength`.
        let bc = pbr.base_color_factor.unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let base_color = [
            linear_to_srgb(bc[0]),
            linear_to_srgb(bc[1]),
            linear_to_srgb(bc[2]),
            bc[3].clamp(0.0, 1.0),
        ];
        let ef = m.emissive_factor.unwrap_or([0.0, 0.0, 0.0]);
        let peak = ef[0].max(ef[1]).max(ef[2]).max(0.0);
        let ext_em_strength = m
            .extensions
            .as_ref()
            .and_then(|e| e.get("KHR_materials_emissive_strength"))
            .and_then(|k| k.get("emissiveStrength"))
            .and_then(|v| v.as_f64())
            .map(|f| (f as f32).max(0.0));
        let extra_em_strength = m
            .extras
            .as_ref()
            .and_then(|ex| ex.get("flopr_emissive_strength"))
            .and_then(|v| v.as_f64())
            .map(|f| (f as f32).max(0.0));
        let (emissive, emissive_strength) = if peak > 1.0 {
            (
                [
                    linear_to_srgb(ef[0] / peak),
                    linear_to_srgb(ef[1] / peak),
                    linear_to_srgb(ef[2] / peak),
                ],
                ext_em_strength.or(extra_em_strength).unwrap_or(1.0) * peak,
            )
        } else {
            (
                [
                    linear_to_srgb(ef[0]),
                    linear_to_srgb(ef[1]),
                    linear_to_srgb(ef[2]),
                ],
                ext_em_strength.or(extra_em_strength).unwrap_or(1.0),
            )
        };
        let mut mat = Material3D {
            base_color,
            metallic: pbr.metallic_factor.unwrap_or(1.0),
            roughness: pbr.roughness_factor.unwrap_or(1.0),
            normal_scale: m.normal_texture.as_ref().map(|n| n.scale).unwrap_or(1.0),
            ao_strength: m.occlusion_texture.as_ref().map(|o| o.strength).unwrap_or(1.0),
            emissive,
            emissive_strength,
            alpha_mode,
            double_sided: m.double_sided,
            ..Default::default()
        };
        if let Some(ext) = &m.extensions {
            if ext.get("KHR_materials_unlit").is_some() {
                mat.unlit = true;
            }
            if let Some(cc) = ext.get("KHR_materials_clearcoat") {
                if let Some(cf) = cc.get("clearcoatFactor").and_then(|v| v.as_f64()) {
                    mat.clearcoat = (cf as f32).clamp(0.0, 1.0);
                }
                if let Some(cr) = cc.get("clearcoatRoughnessFactor").and_then(|v| v.as_f64()) {
                    mat.clearcoat_roughness = (cr as f32).clamp(0.04, 1.0);
                }
            }
        }
        let is_nearest_sampler = pbr
            .base_color_texture
            .as_ref()
            .and_then(|t| doc.textures.get(t.index))
            .and_then(|tex| tex.sampler)
            .and_then(|si| doc.samplers.get(si))
            .is_some_and(|s| s.mag_filter == Some(9728) || s.min_filter == Some(9728));
        if is_nearest_sampler {
            mat.pixel_art = true;
        }
        if let Some(extras) = &m.extras {
            if let Some(steps) = extras.get("flopr_toon_steps") {
                if let Some(u) = steps.as_u64() {
                    mat.toon_steps = u.min(255) as u8;
                } else if let Some(f) = steps.as_f64() {
                    mat.toon_steps = f.round().clamp(0.0, 255.0) as u8;
                }
            }
            if let Some(dw) = extras.get("flopr_diffuse_wrap").and_then(|v| v.as_f64()) {
                mat.diffuse_wrap = (dw as f32).clamp(0.0, 1.0);
            }
            if let Some(rim_s) = extras.get("flopr_rim_strength").and_then(|v| v.as_f64()) {
                mat.rim_strength = (rim_s as f32).max(0.0);
            }
            // Custom `flopr_*` color extras are stored in sRGB (unlike standard glTF linear factors).
            if let Some(rgb) = read_rgb_extra(extras, "flopr_rim_color") {
                mat.rim_color = rgb;
            }
            if let Some(rgb) = read_rgb_extra(extras, "flopr_shadow_color") {
                mat.shadow_color = Some(rgb);
            }
            if let Some(ow) = extras.get("flopr_outline_width").and_then(|v| v.as_f64()) {
                mat.outline_width = (ow as f32).max(0.0);
            }
            if let Some(rgb) = read_rgb_extra(extras, "flopr_outline_color") {
                mat.outline_color = rgb;
            }
            if let Some(unlit) = extras.get("flopr_unlit").and_then(|v| v.as_bool()) {
                mat.unlit = unlit;
            }
            if let Some(cc) = extras.get("flopr_clearcoat").and_then(|v| v.as_f64()) {
                mat.clearcoat = (cc as f32).clamp(0.0, 1.0);
            }
            if let Some(cr) = extras.get("flopr_clearcoat_roughness").and_then(|v| v.as_f64()) {
                mat.clearcoat_roughness = (cr as f32).clamp(0.04, 1.0);
            }
            if let Some(sss) = extras.get("flopr_subsurface").and_then(|v| v.as_f64()) {
                mat.subsurface = (sss as f32).clamp(0.0, 1.0);
            }
            if let Some(rgb) = read_rgb_extra(extras, "flopr_subsurface_color") {
                mat.subsurface_color = rgb;
            }
            if let Some(sh) = extras.get("flopr_sheen").and_then(|v| v.as_f64()) {
                mat.sheen = (sh as f32).clamp(0.0, 1.0);
            }
            if let Some(pa) = extras.get("flopr_pixel_art").and_then(|v| v.as_bool()) {
                mat.pixel_art = mat.pixel_art || pa;
            }
        }
        materials.push(GltfMaterialEntry {
            material: mat,
            albedo_tex_index: pbr.base_color_texture.as_ref().and_then(|t| resolve_tex_source(t.index)),
            mr_tex_index: pbr
                .metallic_roughness_texture
                .as_ref()
                .and_then(|t| resolve_tex_source(t.index)),
            normal_tex_index: m.normal_texture.as_ref().and_then(|t| resolve_tex_source(t.index)),
            ao_tex_index: m.occlusion_texture.as_ref().and_then(|t| resolve_tex_source(t.index)),
            emissive_tex_index: m.emissive_texture.as_ref().and_then(|t| resolve_tex_source(t.index)),
        });
    }

    let reader = AccessorReader {
        doc: &doc,
        buffers: &buffers,
    };

    let mut meshes = Vec::with_capacity(doc.meshes.len());
    for (m_idx, raw_mesh) in doc.meshes.iter().enumerate() {
        let mut primitives = Vec::new();
        for prim in &raw_mesh.primitives {
            if prim.mode.unwrap_or(4) != 4 {
                continue;
            }
            let Some(&pos_acc) = prim.attributes.get("POSITION") else {
                continue;
            };
            let positions = reader.read_vec3(pos_acc);
            if positions.is_empty() {
                continue;
            }
            let vcount = positions.len();
            let normals = prim
                .attributes
                .get("NORMAL")
                .map(|&a| reader.read_vec3(a))
                .unwrap_or_default();
            let tangents = prim
                .attributes
                .get("TANGENT")
                .map(|&a| reader.read_vec4(a))
                .unwrap_or_default();
            let uvs = prim
                .attributes
                .get("TEXCOORD_0")
                .map(|&a| reader.read_vec2(a))
                .unwrap_or_default();
            // INVARIANT: Keep `COLOR_0` in linear space (glTF 2.0 spec) so GPU upload avoids double-gamma.
            let colors_v4 = prim
                .attributes
                .get("COLOR_0")
                .map(|&a| {
                    let kind = doc.accessors.get(a).map(|ac| ac.kind.as_str()).unwrap_or("");
                    if kind == "VEC3" {
                        reader
                            .read_vec3(a)
                            .into_iter()
                            .map(|c| [c[0], c[1], c[2], 1.0])
                            .collect::<Vec<_>>()
                    } else {
                        reader.read_vec4(a)
                    }
                })
                .unwrap_or_default();
            let joints = prim
                .attributes
                .get("JOINTS_0")
                .map(|&a| reader.read_joints(a))
                .unwrap_or_default();
            let weights = prim
                .attributes
                .get("WEIGHTS_0")
                .map(|&a| reader.read_vec4(a))
                .unwrap_or_default();

            let mut vertices = Vec::with_capacity(vcount);
            for i in 0..vcount {
                let w_norm = weights
                    .get(i)
                    .copied()
                    .map(normalize_skin_weights)
                    .unwrap_or([1.0, 0.0, 0.0, 0.0]);
                vertices.push(MeshVertex3D {
                    position: positions[i],
                    normal: normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
                    tangent: tangents.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]),
                    uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                    color: colors_v4.get(i).copied().unwrap_or([1.0, 1.0, 1.0, 1.0]),
                    joints: joints.get(i).copied().unwrap_or([0; 4]),
                    weights: w_norm,
                });
            }

            let indices = if let Some(idx_acc) = prim.indices {
                reader.read_indices(idx_acc)
            } else {
                (0..vcount as u32).collect()
            };

            let mut mesh_data = MeshData3D {
                vertices,
                indices,
                ..Default::default()
            };
            if normals.is_empty() {
                recompute_flat_or_smooth_normals(&mut mesh_data);
            }
            if tangents.is_empty() {
                mesh_data.recompute_tangents();
            }
            mesh_data.recompute_bounds();
            primitives.push(GltfPrimitive {
                mesh: mesh_data,
                material_index: prim.material,
            });
        }
        meshes.push(GltfMeshEntry {
            name: raw_mesh.name.clone().unwrap_or_else(|| format!("Mesh_{m_idx}")),
            primitives,
        });
    }

    let mut parent_map = vec![None; doc.nodes.len()];
    for (idx, n) in doc.nodes.iter().enumerate() {
        for &c in &n.children {
            if c < parent_map.len() {
                parent_map[c] = Some(idx);
            }
        }
    }

    let mut nodes = Vec::with_capacity(doc.nodes.len());
    for (idx, n) in doc.nodes.iter().enumerate() {
        let (translation, rotation, scale) = if let Some(m) = n.matrix {
            let mat = Mat4::from_cols_array(&m);
            if mat.determinant().abs() > 1e-10 {
                let (s, r, t) = mat.to_scale_rotation_translation();
                (t.to_array(), r.normalize().to_array(), s.to_array())
            } else {
                ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0])
            }
        } else {
            let rot_raw = n.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let rq = Quat::from_array(rot_raw);
            let rot = if rq.length_squared() > 1e-8 {
                rq.normalize().to_array()
            } else {
                [0.0, 0.0, 0.0, 1.0]
            };
            (
                n.translation.unwrap_or([0.0, 0.0, 0.0]),
                rot,
                n.scale.unwrap_or([1.0, 1.0, 1.0]),
            )
        };
        nodes.push(GltfNode {
            name: n.name.clone().unwrap_or_else(|| format!("Node_{idx}")),
            parent: parent_map[idx],
            translation,
            rotation,
            scale,
            mesh_index: n.mesh,
            skin_index: n.skin,
        });
    }

    let mut skeletons = Vec::with_capacity(doc.skins.len());
    let mut node_to_joint: HashMap<usize, usize> = HashMap::new();
    for skin in &doc.skins {
        let ibms = skin
            .inverse_bind_matrices
            .map(|a| reader.read_mat4(a))
            .unwrap_or_default();
        let mut node_lookup = HashMap::new();
        for (ji, &node_idx) in skin.joints.iter().enumerate() {
            node_lookup.insert(node_idx, ji);
            node_to_joint.insert(node_idx, ji);
        }
        let mut joints = Vec::with_capacity(skin.joints.len());
        for (ji, &node_idx) in skin.joints.iter().enumerate() {
            let node = nodes.get(node_idx);
            let parent_joint = node
                .and_then(|nd| nd.parent)
                .and_then(|pnode| node_lookup.get(&pnode).copied());
            joints.push(Joint3D {
                name: node.map(|nd| nd.name.clone()).unwrap_or_else(|| format!("Joint_{ji}")),
                parent: parent_joint,
                node_index: Some(node_idx),
                rest_translation: node.map(|nd| nd.translation).unwrap_or([0.0; 3]),
                rest_rotation: node.map(|nd| nd.rotation).unwrap_or([0.0, 0.0, 0.0, 1.0]),
                rest_scale: node.map(|nd| nd.scale).unwrap_or([1.0; 3]),
                inverse_bind_matrix: ibms.get(ji).copied().unwrap_or_else(|| Mat4::IDENTITY.to_cols_array_2d()),
            });
        }
        skeletons.push(Skeleton3D { joints });
    }

    let mut animations = Vec::with_capacity(doc.animations.len());
    for (ai, raw_anim) in doc.animations.iter().enumerate() {
        let mut channels = Vec::new();
        let mut node_channels = Vec::new();
        let mut max_time = 0.0_f32;
        for ch in &raw_anim.channels {
            let Some(target_node) = ch.target.node else {
                continue;
            };
            if target_node >= nodes.len() {
                continue;
            }
            let Some(sampler) = raw_anim.samplers.get(ch.sampler) else {
                continue;
            };
            let path = match ch.target.path.as_str() {
                "translation" => AnimPath3D::Translation,
                "rotation" => AnimPath3D::Rotation,
                "scale" => AnimPath3D::Scale,
                _ => continue,
            };
            let interpolation = match sampler.interpolation.as_deref() {
                Some("STEP") => AnimInterpolation3D::Step,
                Some("CUBICSPLINE") => AnimInterpolation3D::CubicSpline,
                _ => AnimInterpolation3D::Linear,
            };
            let times = reader.read_f32_vec(sampler.input);
            let values = reader.read_f32_vec(sampler.output);
            if let Some(&last_t) = times.last() {
                max_time = max_time.max(last_t);
            }
            node_channels.push(AnimChannel3D {
                joint_index: target_node,
                path,
                interpolation,
                times: times.clone(),
                values: values.clone(),
            });
            if let Some(&joint_index) = node_to_joint.get(&target_node) {
                channels.push(AnimChannel3D {
                    joint_index,
                    path,
                    interpolation,
                    times,
                    values,
                });
            }
        }
        let looping = raw_anim
            .extras
            .as_ref()
            .and_then(|e| e.get("flopr_looping"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        animations.push(AnimClip3D {
            name: raw_anim.name.clone().unwrap_or_else(|| format!("Clip_{ai}")),
            duration: max_time,
            looping,
            channels,
            node_channels,
        });
    }

    Ok(GltfSceneAsset {
        single_primitive: raw_doc.extras.as_ref().and_then(|e| e.get("flopr_single_primitive")).and_then(|v| v.as_bool()).unwrap_or(false),
        character: raw_doc.extras.as_ref().and_then(|e| e.get("flopr_character")).and_then(|v| v.as_bool()).unwrap_or(false),
        meshes,
        materials,
        textures: image_bytes,
        nodes,
        skeletons,
        animations,
    })
}

fn recompute_flat_or_smooth_normals(mesh: &mut MeshData3D) {
    let n = mesh.vertices.len();
    let mut acc = vec![Vec3::ZERO; n];
    for tri in mesh.indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let p0 = Vec3::from_array(mesh.vertices[i0].position);
        let p1 = Vec3::from_array(mesh.vertices[i1].position);
        let p2 = Vec3::from_array(mesh.vertices[i2].position);
        let fnrm = (p1 - p0).cross(p2 - p0);
        acc[i0] += fnrm;
        acc[i1] += fnrm;
        acc[i2] += fnrm;
    }
    for (i, v) in mesh.vertices.iter_mut().enumerate() {
        let nr = acc[i].normalize_or_zero();
        v.normal = if nr.length_squared() > 1e-6 {
            nr.to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }
}

pub fn load_gltf_from_file(path: &Path) -> Result<GltfSceneAsset, GltfError> {
    let bytes = std::fs::read(path).map_err(|e| GltfError::InvalidFormat(e.to_string()))?;
    let base_dir = path.parent();
    let resolver = |uri: &str| -> Option<Vec<u8>> {
        let dir = base_dir?;
        std::fs::read(dir.join(uri)).ok()
    };
    parse_gltf_bytes(&bytes, Some(&resolver))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_glb(json: &str, bin: &[u8]) -> Vec<u8> {
        let mut json_bytes = json.as_bytes().to_vec();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let mut bin_bytes = bin.to_vec();
        while bin_bytes.len() % 4 != 0 {
            bin_bytes.push(0);
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin_bytes.len();
        let mut glb = Vec::with_capacity(total);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin_bytes);
        glb
    }

    #[test]
    fn gltf_linear_color_extras_and_weight_normalization_work() {
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let weights: [[f32; 4]; 3] = [
            [0.25, 0.25, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [0.6, 0.2, 0.2, 1.0],
        ];
        let joints: [[u16; 4]; 3] = [[0, 1, 0, 0], [0, 0, 0, 0], [1, 0, 0, 0]];
        let ibm_a = Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)).to_cols_array();
        let ibm_b = Mat4::IDENTITY.to_cols_array();

        let mut bin = Vec::new();
        let pos_off = 0usize;
        for p in &positions {
            for &f in p {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let w_off = bin.len();
        for w in &weights {
            for &f in w {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let j_off = bin.len();
        for j in &joints {
            for &u in j {
                bin.extend_from_slice(&u.to_le_bytes());
            }
        }
        let ibm_off = bin.len();
        for &f in ibm_a.iter().chain(ibm_b.iter()) {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let pos_len = w_off - pos_off;
        let w_len = j_off - w_off;
        let j_len = ibm_off - j_off;
        let ibm_len = bin.len() - ibm_off;

        let json = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
                { "buffer": 0, "byteOffset": w_off, "byteLength": w_len },
                { "buffer": 0, "byteOffset": j_off, "byteLength": j_len },
                { "buffer": 0, "byteOffset": ibm_off, "byteLength": ibm_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5123, "count": 3, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": 2, "type": "MAT4" }
            ],
            "materials": [{
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.21404114, 0.21404114, 0.21404114, 0.5],
                    "metallicFactor": 0.2,
                    "roughnessFactor": 0.6
                },
                "emissiveFactor": [0.21404114, 0.0, 0.0],
                "extensions": {
                    "KHR_materials_emissive_strength": { "emissiveStrength": 2.5 }
                },
                "extras": {
                    "flopr_toon_steps": 4,
                    "flopr_diffuse_wrap": 0.55,
                    "flopr_rim_strength": 0.65,
                    "flopr_rim_color": [0.9, 0.8, 1.0],
                    "flopr_shadow_color": [0.82, 0.68, 0.62],
                    "flopr_outline_width": 0.008,
                    "flopr_outline_color": [0.15, 0.10, 0.12]
                }
            }],
            "meshes": [{
                "name": "Body",
                "primitives": [{
                    "attributes": { "POSITION": 0, "WEIGHTS_0": 1, "JOINTS_0": 2 },
                    "material": 0
                }]
            }],
            "nodes": [
                { "name": "Armature", "translation": [0.0, 1.0, 0.0], "children": [1, 3] },
                { "name": "MeshNode", "mesh": 0, "skin": 0 },
                { "name": "ChildJoint", "translation": [0.0, 1.0, 0.0] },
                { "name": "RootJoint", "children": [2] }
            ],
            "skins": [{
                "inverseBindMatrices": 3,
                "joints": [2, 3]
            }],
            "animations": [{
                "name": "oneshot",
                "channels": [],
                "samplers": [],
                "extras": { "flopr_looping": false }
            }]
        })
        .to_string();

        let glb = pack_glb(&json, &bin);
        let asset = parse_gltf_bytes(&glb, None).unwrap();

        let mat = &asset.materials[0].material;
        assert!((mat.base_color[0] - 0.5).abs() < 1e-3);
        assert!((mat.base_color[3] - 0.5).abs() < 1e-5);
        assert!((mat.emissive[0] - 0.5).abs() < 1e-3);
        assert!((mat.emissive_strength - 2.5).abs() < 1e-4);
        assert_eq!(mat.toon_steps, 4);
        assert!((mat.diffuse_wrap - 0.55).abs() < 1e-4);
        assert!((mat.rim_strength - 0.65).abs() < 1e-4);
        assert!((mat.rim_color[0] - 0.9).abs() < 1e-4);
        assert!((mat.shadow_color.unwrap()[0] - 0.82).abs() < 1e-4);
        assert!((mat.outline_width - 0.008).abs() < 1e-5);
        assert!((mat.outline_color[0] - 0.15).abs() < 1e-4);

        let verts = &asset.meshes[0].primitives[0].mesh.vertices;
        assert!((verts[0].weights[0] - 0.5).abs() < 1e-5);
        assert!((verts[0].weights[1] - 0.5).abs() < 1e-5);
        assert_eq!(verts[1].weights, [0.0, 0.0, 0.0, 0.0]);
        let sum2: f32 = verts[2].weights.iter().sum();
        assert!((sum2 - 1.0).abs() < 1e-5);

        assert!(!asset.animations[0].looping);
        assert_eq!(asset.skeletons[0].joints[0].parent, Some(1));
        assert_eq!(asset.skeletons[0].joints[0].node_index, Some(2));
        let globals = asset.evaluate_nodes(None);
        let skin = asset.evaluate_skin(0, Some(1), &globals);
        let p = (globals[1] * skin[0]).transform_point3(Vec3::ZERO);
        assert!((p - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-4);

        let nearest_json = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": 36 }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": 36 }],
            "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
            "samplers": [{ "magFilter": 9728, "minFilter": 9728 }],
            "images": [{ "uri": "missing.png" }],
            "textures": [{ "source": 0, "sampler": 0 }],
            "materials": [{
                "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } }
            }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "material": 0 }] }],
            "nodes": [{ "mesh": 0 }]
        })
        .to_string();
        let nearest_glb = pack_glb(&nearest_json, &[0u8; 36]);
        let nearest_asset = parse_gltf_bytes(&nearest_glb, None).unwrap();
        assert!(nearest_asset.materials[0].material.pixel_art);
    }
}
