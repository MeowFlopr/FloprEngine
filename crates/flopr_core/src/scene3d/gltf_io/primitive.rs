use super::{AccessorReader, GltfError, RawMaterial, RawPrimitive, clean_weight, default_one};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct RawTexInfo {
    pub(super) index: usize,
    #[serde(default = "default_one")]
    pub(super) scale: f32,
    #[serde(default = "default_one")]
    pub(super) strength: f32,
    #[serde(default, rename = "texCoord")]
    tex_coord: usize,
    extensions: Option<Extensions>,
}

#[derive(Deserialize)]
struct Extensions {
    #[serde(rename = "KHR_texture_transform")]
    transform: Option<TextureTransform>,
}

#[derive(Deserialize)]
struct TextureTransform {
    offset: Option<[f32; 2]>,
    rotation: Option<f32>,
    scale: Option<[f32; 2]>,
    #[serde(rename = "texCoord")]
    tex_coord: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
struct UvMap {
    set: usize,
    offset: [f32; 2],
    rotation: f32,
    scale: [f32; 2],
}

impl UvMap {
    fn new(info: &RawTexInfo, extensions: bool) -> Self {
        let transform = info
            .extensions
            .as_ref()
            .and_then(|e| e.transform.as_ref())
            .filter(|_| extensions);
        Self {
            set: transform
                .and_then(|t| t.tex_coord)
                .unwrap_or(info.tex_coord),
            offset: transform.and_then(|t| t.offset).unwrap_or([0.0; 2]),
            rotation: transform.and_then(|t| t.rotation).unwrap_or(0.0),
            scale: transform.and_then(|t| t.scale).unwrap_or([1.0; 2]),
        }
    }

    fn shared(material: &RawMaterial, extensions: bool) -> Option<Self> {
        let pbr = &material.pbr_metallic_roughness;
        let mut maps = [
            pbr.base_color_texture.as_ref(),
            material.normal_texture.as_ref(),
            pbr.metallic_roughness_texture.as_ref(),
            material.occlusion_texture.as_ref(),
            material.emissive_texture.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|t| Self::new(t, extensions));
        let first = maps.next()?;
        maps.all(|m| m == first).then_some(first)
    }

    fn apply(self, uvs: &mut [[f32; 2]]) {
        if self.rotation == 0.0 && self.offset == [0.0; 2] && self.scale == [1.0; 2] {
            return;
        }
        let (sin, cos) = self.rotation.sin_cos();
        for uv in uvs {
            let u = uv[0] * self.scale[0];
            let v = uv[1] * self.scale[1];
            *uv = [
                self.offset[0] + cos * u - sin * v,
                self.offset[1] + sin * u + cos * v,
            ];
        }
    }
}

pub(super) fn uvs(
    reader: &AccessorReader,
    prim: &RawPrimitive,
    materials: &[RawMaterial],
) -> Vec<[f32; 2]> {
    if let Some(material) = prim.material.and_then(|i| materials.get(i)) {
        for extended in [true, false] {
            if let Some(mapping) = UvMap::shared(material, extended)
                && let Some(&id) = prim.attributes.get(&format!("TEXCOORD_{}", mapping.set))
            {
                let mut coords = reader.read_vec2(id);
                mapping.apply(&mut coords);
                return coords;
            }
        }
    }
    prim.attributes
        .get("TEXCOORD_0")
        .map(|&id| reader.read_vec2(id))
        .unwrap_or_default()
}

pub(super) fn strongest_weights(
    prim: &RawPrimitive,
    reader: &AccessorReader,
    joints: &mut [[u16; 4]],
    weights: &mut [[f32; 4]],
) {
    if !prim.attributes.contains_key("WEIGHTS_1") {
        return;
    }
    for set in 1..=prim.attributes.len() / 2 {
        let (Some(&ji), Some(&wi)) = (
            prim.attributes.get(&format!("JOINTS_{set}")),
            prim.attributes.get(&format!("WEIGHTS_{set}")),
        ) else {
            break;
        };
        let next_joints = reader.read_joints(ji);
        let next_weights = reader.read_vec4(wi);
        if next_joints.len() != joints.len() || next_weights.len() != weights.len() {
            break;
        }
        for ((js, ws), (new_js, new_ws)) in joints
            .iter_mut()
            .zip(weights.iter_mut())
            .zip(next_joints.iter().zip(next_weights.iter()))
        {
            for (&joint, &raw) in new_js.iter().zip(new_ws) {
                let weight = clean_weight(raw);
                if weight == 0.0 {
                    continue;
                }
                let mut weakest = 0;
                for k in 1..4 {
                    if clean_weight(ws[k]) <= clean_weight(ws[weakest]) {
                        weakest = k;
                    }
                }
                if weight > clean_weight(ws[weakest]) {
                    js[weakest] = joint;
                    ws[weakest] = weight;
                }
            }
        }
    }
}

pub(super) fn triangles(
    mode: u32,
    indices: Vec<u32>,
    vertex_count: usize,
) -> Result<Vec<u32>, GltfError> {
    if indices.iter().any(|&i| i as usize >= vertex_count) {
        return Err(GltfError::InvalidFormat(
            "Primitive index outside POSITION stream".into(),
        ));
    }
    if mode == 4 {
        return Ok(indices);
    }
    let mut list = Vec::with_capacity(indices.len().saturating_sub(2) * 3);
    for (i, face) in indices.windows(3).enumerate() {
        let [a, b, c] = if mode == 6 {
            [indices[0], face[1], face[2]]
        } else if i % 2 == 0 {
            [face[0], face[1], face[2]]
        } else {
            [face[1], face[0], face[2]]
        };
        if a != b && b != c && c != a {
            list.extend_from_slice(&[a, b, c]);
        }
    }
    Ok(list)
}
