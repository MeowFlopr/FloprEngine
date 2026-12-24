use super::{GltfError, RawAccessor, RawGltf, component_size, element_count};
use serde::Deserialize;
use std::borrow::Cow;

#[derive(Deserialize)]
pub(super) struct Sparse {
    count: usize,
    indices: Indices,
    values: Values,
}

#[derive(Deserialize)]
struct Indices {
    #[serde(rename = "bufferView")]
    view: usize,
    #[serde(default, rename = "byteOffset")]
    offset: usize,
    #[serde(rename = "componentType")]
    kind: u32,
}

#[derive(Deserialize)]
struct Values {
    #[serde(rename = "bufferView")]
    view: usize,
    #[serde(default, rename = "byteOffset")]
    offset: usize,
}

pub(super) struct Patch<'a> {
    indices: &'a [u8],
    index_size: usize,
    values: &'a [u8],
    width: usize,
}

fn index(x: &[u8]) -> usize {
    match x {
        [a] => *a as usize,
        [a, b] => u16::from_le_bytes([*a, *b]) as usize,
        [a, b, c, d] => u32::from_le_bytes([*a, *b, *c, *d]) as usize,
        _ => unreachable!(),
    }
}

pub(super) fn view<'a>(
    doc: &RawGltf,
    buffers: &'a [Cow<'a, [u8]>],
    id: usize,
    offset: usize,
    count: usize,
    width: usize,
    packed: bool,
) -> Option<(&'a [u8], usize)> {
    let v = doc.buffer_views.get(id)?;
    let stride = v.byte_stride.unwrap_or(width);
    if width == 0 || count == 0 || stride < width || (packed && v.byte_stride.is_some()) {
        return None;
    }
    let size = (count - 1).checked_mul(stride)?.checked_add(width)?;
    if offset.checked_add(size)? > v.byte_length {
        return None;
    }
    let start = v.byte_offset.checked_add(offset)?;
    let buf = buffers.get(v.buffer)?;
    Some((buf.get(start..start.checked_add(size)?)?, stride))
}

impl<'a> Patch<'a> {
    pub(super) fn parse(
        doc: &RawGltf,
        buffers: &'a [Cow<'a, [u8]>],
        acc: &RawAccessor,
        id: usize,
    ) -> Result<Option<Self>, GltfError> {
        let Some(s) = &acc.sparse else {
            return Ok(None);
        };
        let invalid =
            |reason: &str| GltfError::InvalidFormat(format!("sparse accessor {id}: {reason}"));
        if s.count == 0 || s.count > acc.count || !matches!(s.indices.kind, 5121 | 5123 | 5125) {
            return Err(invalid("invalid count or index type"));
        }
        let bytes = component_size(acc.component_type);
        let width = match acc.kind.as_str() {
            "MAT2" if bytes == 1 => 8,
            "MAT3" if bytes == 1 => 12,
            "MAT3" if bytes == 2 => 24,
            _ => bytes * element_count(&acc.kind),
        };
        if width == 0 || acc.count > 16_777_216 || acc.count > (256 << 20) / width {
            return Err(invalid("invalid or oversized expanded stream"));
        }
        if let Some(base) = acc.buffer_view {
            view(doc, buffers, base, acc.byte_offset, acc.count, width, false)
                .ok_or_else(|| invalid("invalid base buffer view"))?;
        } else if acc.byte_offset != 0 {
            return Err(invalid("base offset without a buffer view"));
        }
        let index_size = component_size(s.indices.kind);
        let (indices, _) = view(
            doc,
            buffers,
            s.indices.view,
            s.indices.offset,
            s.count,
            index_size,
            true,
        )
        .ok_or_else(|| invalid("invalid indices buffer view"))?;
        let (values, _) = view(
            doc,
            buffers,
            s.values.view,
            s.values.offset,
            s.count,
            width,
            true,
        )
        .ok_or_else(|| invalid("invalid values buffer view"))?;
        let mut previous = None;
        for x in indices.chunks_exact(index_size).map(index) {
            if x >= acc.count || previous.is_some_and(|p| p >= x) {
                return Err(invalid(
                    "indices must increase and stay within the accessor",
                ));
            }
            previous = Some(x);
        }
        Ok(Some(Self {
            indices,
            index_size,
            values,
            width,
        }))
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = (usize, &'a [u8])> + '_ {
        self.indices
            .chunks_exact(self.index_size)
            .map(index)
            .zip(self.values.chunks_exact(self.width))
    }
}
