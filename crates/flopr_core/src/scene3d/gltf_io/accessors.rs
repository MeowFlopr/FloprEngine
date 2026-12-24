use super::sparse::{Patch, view};
use super::{GltfError, RawAccessor, RawGltf, component_size, element_count};
use std::borrow::Cow;

pub(super) struct AccessorReader<'a> {
    doc: &'a RawGltf,
    buffers: &'a [Cow<'a, [u8]>],
    patches: Vec<Option<Patch<'a>>>,
}

fn read_component(data: &[u8], ty: u32, normalized: bool) -> f32 {
    match ty {
        5126 => f32::from_le_bytes(data.try_into().unwrap()),
        5121 => {
            if normalized {
                data[0] as f32 / 255.0
            } else {
                data[0] as f32
            }
        }
        5120 => {
            let v = data[0] as i8 as f32;
            if normalized { (v / 127.0).max(-1.0) } else { v }
        }
        5123 => {
            let v = u16::from_le_bytes(data.try_into().unwrap()) as f32;
            if normalized { v / 65535.0 } else { v }
        }
        5122 => {
            let v = i16::from_le_bytes(data.try_into().unwrap()) as f32;
            if normalized {
                (v / 32767.0).max(-1.0)
            } else {
                v
            }
        }
        5125 => u32::from_le_bytes(data.try_into().unwrap()) as f32,
        _ => 0.0,
    }
}

fn read_uint(data: &[u8], ty: u32) -> u32 {
    match ty {
        5121 => data[0] as u32,
        5123 => u16::from_le_bytes(data.try_into().unwrap()) as u32,
        5125 => u32::from_le_bytes(data.try_into().unwrap()),
        _ => 0,
    }
}

impl<'a> AccessorReader<'a> {
    pub(super) fn new(doc: &'a RawGltf, buffers: &'a [Cow<'a, [u8]>]) -> Result<Self, GltfError> {
        let patches = if doc.accessors.iter().any(|a| a.sparse.is_some()) {
            doc.accessors
                .iter()
                .enumerate()
                .map(|(id, a)| Patch::parse(doc, buffers, a, id))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        Ok(Self {
            doc,
            buffers,
            patches,
        })
    }

    fn decode<T: Default + Clone>(
        &self,
        id: usize,
        kind: &str,
        row: impl Fn(&RawAccessor, &[u8], usize) -> T,
    ) -> Vec<T> {
        let Some(acc) = self.doc.accessors.get(id).filter(|a| a.kind == kind) else {
            return Vec::new();
        };
        let size = component_size(acc.component_type);
        let width = element_count(kind) * size;
        let patch = self.patches.get(id).and_then(Option::as_ref);
        let mut out = if let Some(bv) = acc.buffer_view {
            let Some((bytes, stride)) = view(
                self.doc,
                self.buffers,
                bv,
                acc.byte_offset,
                acc.count,
                width,
                false,
            ) else {
                return Vec::new();
            };
            bytes
                .chunks(stride)
                .map(|d| row(acc, &d[..width], size))
                .collect::<Vec<_>>()
        } else if patch.is_some() {
            vec![T::default(); acc.count]
        } else {
            return Vec::new();
        };
        if let Some(patch) = patch {
            for (idx, bytes) in patch.rows() {
                out[idx] = row(acc, bytes, size);
            }
        }
        out
    }

    fn array<const N: usize>(&self, id: usize, kind: &str) -> Vec<[f32; N]>
    where
        [f32; N]: Default,
    {
        self.decode(id, kind, |a, bytes, sz| {
            std::array::from_fn(|i| {
                read_component(&bytes[i * sz..(i + 1) * sz], a.component_type, a.normalized)
            })
        })
    }

    pub(super) fn read_f32_vec(&self, id: usize) -> Vec<f32> {
        match self.doc.accessors.get(id).map(|a| a.kind.as_str()) {
            Some("SCALAR") => self.array::<1>(id, "SCALAR").into_flattened(),
            Some("VEC3") => self.read_vec3(id).into_flattened(),
            Some("VEC4") => self.read_vec4(id).into_flattened(),
            _ => Vec::new(),
        }
    }

    pub(super) fn read_vec2(&self, id: usize) -> Vec<[f32; 2]> {
        self.array(id, "VEC2")
    }
    pub(super) fn read_vec3(&self, id: usize) -> Vec<[f32; 3]> {
        self.array(id, "VEC3")
    }
    pub(super) fn read_vec4(&self, id: usize) -> Vec<[f32; 4]> {
        self.array(id, "VEC4")
    }

    pub(super) fn read_mat4(&self, id: usize) -> Vec<[[f32; 4]; 4]> {
        self.decode(id, "MAT4", |a, bytes, sz| {
            std::array::from_fn(|c| {
                std::array::from_fn(|r| {
                    let i = 4 * c + r;
                    read_component(&bytes[i * sz..(i + 1) * sz], a.component_type, a.normalized)
                })
            })
        })
    }

    pub(super) fn read_joints(&self, id: usize) -> Vec<[u16; 4]> {
        self.decode(id, "VEC4", |a, bytes, sz| {
            std::array::from_fn(|i| {
                read_uint(&bytes[i * sz..(i + 1) * sz], a.component_type) as u16
            })
        })
    }

    pub(super) fn read_indices(&self, id: usize) -> Vec<u32> {
        self.decode(id, "SCALAR", |a, bytes, _| {
            read_uint(bytes, a.component_type)
        })
    }
}
