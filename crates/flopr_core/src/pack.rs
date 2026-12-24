use crate::world::{CoreError, CoreResult};
use flate2::Compression;
use flate2::bufread::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod export_tests;
mod manifest;
pub(crate) use manifest::linked;
pub use manifest::{gltf_project_dependencies, project_asset_key, project_export_files};

const MAGIC: &[u8; 4] = b"FPK1";
const MAX_PATH_LEN: u32 = 128 * 1024;

pub struct AssetPack {
    entries: HashMap<String, Box<[u8]>>,
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::Pack(message.into())
}

fn u32_field(value: u64, field: &str) -> CoreResult<u32> {
    u32::try_from(value).map_err(|_| invalid(format!("FPK1 {field} exceeds 32 bits")))
}

fn read_u32(reader: &mut impl Read) -> CoreResult<u32> {
    let mut field = [0; 4];
    reader.read_exact(&mut field)?;
    Ok(u32::from_le_bytes(field))
}

impl AssetPack {
    pub fn from_file(path: &Path) -> CoreResult<Self> {
        Self::from_reader(BufReader::with_capacity(128 * 1024, File::open(path)?))
    }

    pub fn from_bytes(bytes: &[u8]) -> CoreResult<Self> {
        Self::from_reader(Cursor::new(bytes))
    }

    fn from_reader(mut reader: impl BufRead) -> CoreResult<Self> {
        let mut header = [0; 4];
        if reader.read_exact(&mut header).is_err() || &header != MAGIC {
            return Err(invalid("Invalid FPK1 header"));
        }
        let count = read_u32(&mut reader)?;
        let mut entries = HashMap::with_capacity(count.min(4096) as usize);
        for _ in 0..count {
            let path_len = read_u32(&mut reader)?;
            if !(1..=MAX_PATH_LEN).contains(&path_len) {
                return Err(invalid("Invalid FPK1 path length"));
            }
            let mut raw = vec![0; path_len as usize];
            reader.read_exact(&mut raw)?;
            let raw =
                std::str::from_utf8(&raw).map_err(|_| invalid("Invalid UTF-8 path in FPK1"))?;
            let norm = project_asset_key(raw).ok_or_else(|| invalid("Invalid FPK1 asset path"))?;
            let mut flag = [0];
            reader.read_exact(&mut flag)?;
            let len = read_u32(&mut reader)? as u64;
            let stored = read_u32(&mut reader)? as u64;
            let mut payload = (&mut reader).take(stored);
            let mut data = Vec::with_capacity(len.min(1024 * 1024) as usize);
            match flag[0] {
                0 if len == stored => {
                    payload.read_to_end(&mut data)?;
                }
                0 => return Err(invalid(format!("FPK1 invalid raw length: {norm}"))),
                1 => {
                    let mut zlib = ZlibDecoder::new(&mut payload);
                    (&mut zlib)
                        .take(len + 1)
                        .read_to_end(&mut data)
                        .map_err(|e| invalid(format!("FPK1 decode failed for {norm}: {e}")))?;
                    if zlib.total_in() != stored {
                        return Err(invalid(format!("FPK1 compressed length mismatch: {norm}")));
                    }
                }
                other => {
                    return Err(invalid(format!(
                        "Unsupported FPK1 compression flag: {other}"
                    )));
                }
            };
            if payload.limit() != 0 || data.len() as u64 != len {
                return Err(invalid(format!("FPK1 decoded length mismatch: {norm}")));
            }
            if entries
                .insert(norm.clone(), data.into_boxed_slice())
                .is_some()
            {
                return Err(invalid(format!("Duplicate FPK1 entry: {norm}")));
            }
        }
        Ok(Self { entries })
    }

    pub fn pack_project_dir(root: &Path, out_path: &Path) -> CoreResult<(usize, u64)> {
        let files = project_export_files(root)?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = out_path.with_file_name(format!(
            ".flopr-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let file = File::create_new(&temp)?;
        let result = write_archive(root, file, &files).and_then(|bytes| {
            fs::rename(&temp, out_path)?;
            Ok((files.len(), bytes))
        });
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    pub fn read_bytes(&self, rel: &str) -> Option<&[u8]> {
        self.entries
            .get(&project_asset_key(rel)?)
            .map(|v| v.as_ref())
    }

    pub fn read_string(&self, rel: &str) -> Option<String> {
        String::from_utf8(self.read_bytes(rel)?.to_vec()).ok()
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.read_bytes(rel).is_some()
    }

    pub fn list_paths(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = self.entries.keys().map(|s| s.as_str()).collect();
        paths.sort_unstable();
        paths
    }
}

fn write_archive(root: &Path, file: File, files: &BTreeSet<String>) -> CoreResult<u64> {
    let mut out = BufWriter::with_capacity(128 * 1024, file);
    out.write_all(MAGIC)?;
    out.write_all(&u32_field(files.len() as u64, "entry count")?.to_le_bytes())?;
    for name in files {
        let mut src = File::open(root.join(name))?;
        let size = u32_field(src.metadata()?.len(), name)?;
        let path_len = u32_field(name.len() as u64, "path length")?;
        if path_len > MAX_PATH_LEN {
            return Err(invalid("FPK1 asset path too long"));
        }
        out.write_all(&path_len.to_le_bytes())?;
        out.write_all(name.as_bytes())?;
        out.write_all(&[0])?;
        out.write_all(&size.to_le_bytes())?;
        out.write_all(&size.to_le_bytes())?;
        if size > 0 && should_compress(name) {
            let start = out.stream_position()?;
            let mut enc = ZlibEncoder::new(&mut out, Compression::default());
            let actual = io::copy(&mut src, &mut enc)?;
            enc.finish()?;
            if actual != size as u64 {
                return Err(invalid(format!("File changed while packing: {name}")));
            }
            let end = out.stream_position()?;
            if end - start < size as u64 {
                out.seek(SeekFrom::Start(start - 9))?;
                out.write_all(&[1])?;
                out.write_all(&size.to_le_bytes())?;
                out.write_all(&((end - start) as u32).to_le_bytes())?;
                out.seek(SeekFrom::Start(end))?;
                continue;
            }
            out.seek(SeekFrom::Start(start))?;
            src.rewind()?;
        }
        if io::copy(&mut src, &mut out)? != size as u64 {
            return Err(invalid(format!("File changed while packing: {name}")));
        }
    }
    out.flush()?;
    let size = out.stream_position()?;
    out.get_ref().set_len(size)?;
    Ok(size)
}

pub fn discover_referenced_asset_paths(root: &Path) -> Vec<String> {
    let mut found = std::collections::BTreeSet::new();
    let exts = [
        ".png", ".jpg", ".jpeg", ".bmp", ".wav", ".ogg", ".ttf", ".otf", ".glb", ".gltf", ".hdr",
        ".rhai", ".ron", ".wgsl", ".webp", ".tga", ".exr",
    ];
    let mut text_files = Vec::new();
    for pat in [root.join("project.ron")] {
        if pat.is_file() {
            text_files.push(pat);
        }
    }
    for dir_name in ["scenes", "prefabs", "scripts", "data"] {
        let d = root.join(dir_name);
        if d.is_dir() && fs::symlink_metadata(&d).is_ok_and(|m| !manifest::linked(&m)) {
            collect_text_paths_recursive(&d, &mut text_files);
        }
    }
    for tf in text_files {
        if let Ok(raw) = fs::read_to_string(&tf) {
            extract_quoted_asset_paths(&raw, &exts, &mut found);
        }
    }
    manifest::extend_plugin_dependencies(root, &mut found, &exts);
    found.into_iter().collect()
}

pub fn verify_project_dependencies(root: &Path, pack: Option<&AssetPack>) -> Vec<String> {
    let mut dependencies = BTreeSet::new();
    for rel in discover_referenced_asset_paths(root) {
        if rel.starts_with("rt:") || rel.starts_with("builtin:") {
            continue;
        }
        if Path::new(&rel)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"))
            && let Ok(sidecars) = gltf_project_dependencies(root, &rel)
        {
            dependencies.extend(sidecars);
        }
        dependencies.insert(rel);
    }
    dependencies
        .into_iter()
        .filter(|name| !pack.map_or_else(|| root.join(name).is_file(), |p| p.contains(name)))
        .collect()
}

fn collect_text_paths_recursive(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if fs::symlink_metadata(&p).map_or(true, |m| manifest::linked(&m)) {
            continue;
        }
        if p.is_dir() {
            collect_text_paths_recursive(&p, out);
        } else if p.is_file() {
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            if ext.eq_ignore_ascii_case("ron") || ext.eq_ignore_ascii_case("rhai") {
                out.push(p);
            }
        }
    }
}

fn extract_quoted_asset_paths(
    text: &str,
    exts: &[&str],
    out: &mut std::collections::BTreeSet<String>,
) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    break;
                }
                j += 1;
            }
            if j < bytes.len() {
                let s = text[start..j].trim();
                let lower = s.to_ascii_lowercase();
                if !s.starts_with("plugin:")
                    && !s.contains("://")
                    && !s.starts_with('/')
                    && !s.contains('\n')
                    && exts.iter().any(|e| lower.ends_with(e))
                {
                    out.insert(normalize_rel_path(s));
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_discovers_and_includes_external_material_dependencies() {
        let dir = std::env::temp_dir().join(format!("flopr_fpk_deps_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scenes")).unwrap();
        fs::create_dir_all(dir.join("custom_mats")).unwrap();
        fs::write(dir.join("project.ron"), "()").unwrap();
        fs::write(
            dir.join("scenes/main.ron"),
            "albedo_texture: Some(\"custom_mats/tile_albedo.png\")",
        )
        .unwrap();
        fs::write(dir.join("custom_mats/tile_albedo.png"), b"PNGDATA").unwrap();

        let pack_path = dir.join("out.fpk");
        let (count, _) = AssetPack::pack_project_dir(&dir, &pack_path).unwrap();
        assert!(count >= 3);
        let pack = AssetPack::from_file(&pack_path).unwrap();
        assert!(pack.contains("custom_mats/tile_albedo.png"));
        assert!(verify_project_dependencies(&dir, Some(&pack)).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
