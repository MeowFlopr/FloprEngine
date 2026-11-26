use crate::world::{CoreError, CoreResult};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

const MAGIC: &[u8; 4] = b"FPK1";

pub struct AssetPack {
    entries: HashMap<String, Arc<[u8]>>,
}

impl AssetPack {
    pub fn from_file(path: &Path) -> CoreResult<Self> {
        let bytes = fs::read(path)?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> CoreResult<Self> {
        if bytes.len() < 8 || &bytes[..4] != MAGIC {
            return Err(CoreError::Pack(String::from("Invalid FPK1 header")));
        }
        let count = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
        let mut cursor = 8usize;
        let mut entries = HashMap::with_capacity(count);
        for _ in 0..count {
            if cursor + 4 > bytes.len() {
                return Err(CoreError::Pack(String::from("Truncated FPK1 path length")));
            }
            let path_len = u32::from_le_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            cursor += 4;
            if cursor + path_len + 9 > bytes.len() {
                return Err(CoreError::Pack(String::from("Truncated FPK1 entry header")));
            }
            let raw_path = std::str::from_utf8(&bytes[cursor..cursor + path_len])
                .map_err(|_| CoreError::Pack(String::from("Invalid UTF-8 path in FPK1")))?;
            let norm = normalize_rel_path(raw_path);
            cursor += path_len;
            let comp = bytes[cursor];
            let uncomp_len = u32::from_le_bytes([
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
                bytes[cursor + 4],
            ]) as usize;
            let stored_len = u32::from_le_bytes([
                bytes[cursor + 5],
                bytes[cursor + 6],
                bytes[cursor + 7],
                bytes[cursor + 8],
            ]) as usize;
            cursor += 9;
            if cursor + stored_len > bytes.len() {
                return Err(CoreError::Pack(String::from("Truncated FPK1 payload")));
            }
            let payload = &bytes[cursor..cursor + stored_len];
            cursor += stored_len;

            let data: Vec<u8> = match comp {
                0 => payload.to_vec(),
                1 => {
                    let mut dec = ZlibDecoder::new(payload);
                    let mut out = Vec::with_capacity(uncomp_len);
                    dec.read_to_end(&mut out)
                        .map_err(|e| CoreError::Pack(format!("Zlib decode failed: {e}")))?;
                    out
                }
                other => {
                    return Err(CoreError::Pack(format!(
                        "Unsupported FPK1 compression flag: {other}"
                    )));
                }
            };
            entries.insert(norm, Arc::from(data));
        }
        Ok(Self { entries })
    }

    pub fn pack_project_dir(root: &Path, out_path: &Path) -> CoreResult<(usize, u64)> {
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let manifest = root.join("project.ron");
        if manifest.is_file() {
            files.push((String::from("project.ron"), fs::read(&manifest)?));
        }
        for sub in ["scenes", "scripts", "prefabs", "assets"] {
            let dir = root.join(sub);
            if dir.is_dir() {
                collect_files_recursive(&dir, root, &mut files)?;
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0));

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut out = Vec::with_capacity(64 * 1024);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(files.len() as u32).to_le_bytes());

        for (rel, raw) in &files {
            let norm = normalize_rel_path(rel);
            let path_bytes = norm.as_bytes();
            let compress = should_compress(&norm);
            let (flag, stored) = if compress {
                let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
                enc.write_all(raw)?;
                let comp_bytes = enc.finish()?;
                if comp_bytes.len() < raw.len() {
                    (1u8, comp_bytes)
                } else {
                    (0u8, raw.clone())
                }
            } else {
                (0u8, raw.clone())
            };

            out.extend_from_slice(&(path_bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(path_bytes);
            out.push(flag);
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(stored.len() as u32).to_le_bytes());
            out.extend_from_slice(&stored);
        }

        fs::write(out_path, &out)?;
        Ok((files.len(), out.len() as u64))
    }

    pub fn read_bytes(&self, rel: &str) -> Option<&[u8]> {
        self.entries.get(&normalize_rel_path(rel)).map(|v| v.as_ref())
    }

    pub fn read_string(&self, rel: &str) -> Option<String> {
        let bytes = self.read_bytes(rel)?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    pub fn list_paths(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = self.entries.keys().map(|s| s.as_str()).collect();
        paths.sort_unstable();
        paths
    }
}

pub fn normalize_rel_path(raw: &str) -> String {
    let s = raw.trim().replace('\\', "/");
    s.strip_prefix("./").unwrap_or(&s).to_string()
}

fn should_compress(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    !(lower.ends_with(".png") || lower.ends_with(".ogg") || lower.ends_with(".jpg"))
}

fn collect_files_recursive(
    dir: &Path,
    root: &Path,
    out: &mut Vec<(String, Vec<u8>)>,
) -> CoreResult<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, root, out)?;
        } else if p.is_file()
            && let Ok(rel) = p.strip_prefix(root)
        {
            let rel_str = normalize_rel_path(&rel.to_string_lossy());
            out.push((rel_str, fs::read(&p)?));
        }
    }
    Ok(())
}
