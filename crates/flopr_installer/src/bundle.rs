//! LZMS self-extracting payload packer/reader (`FLOPRSETUP01` format) using Windows `cabinet.dll`.

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::ptr::null;

const MAGIC: &[u8; 12] = b"FLOPRSETUP01";
const TRAILER: u64 = 20;
const LZMS: u32 = 5;
const MAX_FILE: u64 = 512 * 1024 * 1024;

#[link(name = "cabinet")]
unsafe extern "system" {
    fn CreateCompressor(kind: u32, alloc: *const c_void, handle: *mut isize) -> i32;
    fn CreateDecompressor(kind: u32, alloc: *const c_void, handle: *mut isize) -> i32;
    fn CloseCompressor(handle: isize) -> i32;
    fn CloseDecompressor(handle: isize) -> i32;
    fn Compress(
        handle: isize,
        src: *const u8,
        len: usize,
        dst: *mut u8,
        cap: usize,
        actual: *mut usize,
    ) -> i32;
    fn Decompress(
        handle: isize,
        src: *const u8,
        len: usize,
        dst: *mut u8,
        cap: usize,
        actual: *mut usize,
    ) -> i32;
}

struct Codec {
    handle: isize,
    writing: bool,
}

impl Codec {
    fn new(writing: bool) -> io::Result<Self> {
        let create = if writing {
            CreateCompressor
        } else {
            CreateDecompressor
        };
        let mut handle = 0;
        // SAFETY: `handle` is a valid out-pointer for `CreateCompressor`/`CreateDecompressor`.
        if unsafe { create(LZMS, null(), &mut handle) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, writing })
    }

    fn encode(&self, bytes: &[u8]) -> io::Result<Vec<u8>> {
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        let mut required = 0;
        let result = unsafe {
            Compress(
                self.handle,
                bytes.as_ptr(),
                bytes.len(),
                std::ptr::null_mut(),
                0,
                &mut required,
            )
        };
        if result == 0 && io::Error::last_os_error().raw_os_error() != Some(122) {
            return Err(io::Error::last_os_error());
        }
        let mut encoded = vec![0; required];
        let result = unsafe {
            Compress(
                self.handle,
                bytes.as_ptr(),
                bytes.len(),
                encoded.as_mut_ptr(),
                encoded.len(),
                &mut required,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        encoded.truncate(required);
        Ok(encoded)
    }

    fn decode(&self, bytes: &[u8], size: usize) -> io::Result<Vec<u8>> {
        if bytes.is_empty() && size == 0 {
            return Ok(Vec::new());
        }
        let mut decoded = vec![0; size];
        let mut actual = 0;
        let result = unsafe {
            Decompress(
                self.handle,
                bytes.as_ptr(),
                bytes.len(),
                decoded.as_mut_ptr(),
                size,
                &mut actual,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        if actual != size {
            return Err(invalid("Unexpected decompressed size"));
        }
        Ok(decoded)
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        unsafe {
            if self.writing {
                CloseCompressor(self.handle);
            } else {
                CloseDecompressor(self.handle);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Core,
    Player,
    Demo,
    Mcp,
}

pub fn group(path: &Path) -> Option<Group> {
    if !path.components().all(|part| {
        let Component::Normal(name) = part else {
            return false;
        };
        let Some(name) = name.to_str() else {
            return false;
        };
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "NUL" | "AUX" | "PRN")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit());
        !reserved
            && !name.ends_with(['.', ' '])
            && !name.contains([':', '"', '<', '>', '|', '?', '*'])
            && !name.chars().any(char::is_control)
    }) {
        return None;
    }
    let path_text = path.to_str()?.replace('\\', "/");
    match path_text.as_str() {
        "Flopr.exe" | "flopr-build.json" | "LICENSE" => Some(Group::Core),
        "flopr_player.exe" | "libflopr_player.so" | "flopr_player.js" | "flopr_player_bg.wasm" => {
            Some(Group::Player)
        }
        "flopr_mcp.exe" | "flopr_setup.exe" => Some(Group::Mcp),
        p if (path.starts_with("skills/flopr-engine")
            || path.starts_with("skills/flopr-engine-dev"))
            && p.split('/').count() >= 3 =>
        {
            Some(Group::Mcp)
        }
        p if path.starts_with("projects/") && p.split('/').count() >= 3 => Some(Group::Demo),
        _ => None,
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn collect_files(root: &Path, directory: &Path, result: &mut Vec<PathBuf>) -> io::Result<()> {
    let dir = root.join(directory);
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let relative = directory.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_files(root, &relative, result)?;
        } else if kind.is_file() && group(&relative).is_some() {
            result.push(relative);
        }
    }
    Ok(())
}

pub fn pack(stub: &Path, root: &Path, output: &Path) -> io::Result<()> {
    let mut paths = [
        "Flopr.exe",
        "flopr-build.json",
        "LICENSE",
        "flopr_player.exe",
        "flopr_mcp.exe",
        "flopr_setup.exe",
    ]
    .map(PathBuf::from)
    .to_vec();
    for optional in ["libflopr_player.so", "flopr_player.js", "flopr_player_bg.wasm"] {
        if root.join(optional).is_file() {
            paths.push(PathBuf::from(optional));
        }
    }
    collect_files(root, Path::new("projects"), &mut paths)?;
    for skill in ["skills/flopr-engine", "skills/flopr-engine-dev"] {
        collect_files(root, Path::new(skill), &mut paths)?;
    }
    paths.sort_unstable();
    let mut input = File::open(stub)?;
    let mut out_file = File::create(output)?;
    let stub_size = io::copy(&mut input, &mut out_file)?;
    let codec = Codec::new(true)?;
    out_file.write_all(&(paths.len() as u32).to_le_bytes())?;
    for relative in paths {
        let bytes = fs::read(root.join(&relative))?;
        let name = relative
            .to_str()
            .ok_or_else(|| invalid("Unsupported path encoding"))?;
        let name_len = u16::try_from(name.len()).map_err(|_| invalid("Path is too long"))?;
        let compressed = codec.encode(&bytes)?;
        let stored = if compressed.len() < bytes.len() {
            &compressed
        } else {
            &bytes
        };
        out_file.write_all(&name_len.to_le_bytes())?;
        out_file.write_all(name.as_bytes())?;
        out_file.write_all(&(bytes.len() as u64).to_le_bytes())?;
        out_file.write_all(&(stored.len() as u64).to_le_bytes())?;
        out_file.write_all(&checksum(&bytes).to_le_bytes())?;
        out_file.write_all(stored)?;
    }
    out_file.write_all(&stub_size.to_le_bytes())?;
    out_file.write_all(MAGIC)?;
    out_file.sync_all()
}

#[derive(Clone, Copy, Default)]
pub struct GroupSizes {
    pub core: u64,
    pub player: u64,
    pub demo: u64,
    pub mcp: u64,
}

pub struct Bundle {
    file: File,
    codec: Codec,
    stub_size: u64,
    pub entries: Vec<Entry>,
}

#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub group: Group,
    pub size: u64,
    stored: u64,
    offset: u64,
    checksum: u32,
}

impl Bundle {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < TRAILER {
            return Err(invalid("Installer payload is missing"));
        }
        let end = file.seek(SeekFrom::End(-(TRAILER as i64)))?;
        let stub_size = u64::from_le_bytes(read_array(&mut file)?);
        if &read_array::<12>(&mut file)? != MAGIC || stub_size >= end {
            return Err(invalid("Installer payload is missing"));
        }
        file.seek(SeekFrom::Start(stub_size))?;
        let count = u32::from_le_bytes(read_array(&mut file)?);
        if count == 0 || count > 10_000 {
            return Err(invalid("Invalid package manifest"));
        }
        let mut entries = Vec::with_capacity(count as usize);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..count {
            let name_len = u16::from_le_bytes(read_array(&mut file)?) as usize;
            let mut name = vec![0; name_len];
            file.read_exact(&mut name)?;
            let name = String::from_utf8(name).map_err(|_| invalid("Invalid package path"))?;
            let path = PathBuf::from(&name);
            let grp = group(&path).ok_or_else(|| invalid("Path outside package layout"))?;
            if !seen.insert(name.replace('\\', "/").to_lowercase()) {
                return Err(invalid("Duplicate file in package manifest"));
            }
            let size = u64::from_le_bytes(read_array(&mut file)?);
            let stored = u64::from_le_bytes(read_array(&mut file)?);
            let sum = u32::from_le_bytes(read_array(&mut file)?);
            let offset = file.stream_position()?;
            if size > MAX_FILE
                || stored > size
                || offset.checked_add(stored).is_none_or(|next| next > end)
            {
                return Err(invalid("Invalid package file length"));
            }
            entries.push(Entry {
                path,
                group: grp,
                size,
                stored,
                offset,
                checksum: sum,
            });
            file.seek(SeekFrom::Start(offset + stored))?;
        }
        if file.stream_position()? != end
            || !entries.iter().any(|e| e.path == Path::new("Flopr.exe"))
        {
            return Err(invalid("Incomplete package"));
        }
        Ok(Self {
            file,
            codec: Codec::new(false)?,
            stub_size,
            entries,
        })
    }

    pub fn group_sizes(&self) -> GroupSizes {
        let mut sizes = GroupSizes::default();
        for e in &self.entries {
            match e.group {
                Group::Core => sizes.core += e.size,
                Group::Player => sizes.player += e.size,
                Group::Demo => sizes.demo += e.size,
                Group::Mcp => sizes.mcp += e.size,
            }
        }
        sizes
    }

    pub fn copy_stub(&mut self, to: &Path) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        io::copy(
            &mut (&mut self.file).take(self.stub_size),
            &mut File::create(to)?,
        )?;
        Ok(())
    }

    pub fn extract(&mut self, entry: &Entry, to: &Path) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(entry.offset))?;
        let mut stored = vec![0; entry.stored as usize];
        self.file.read_exact(&mut stored)?;
        let bytes = if entry.stored == entry.size {
            stored
        } else {
            self.codec.decode(&stored, entry.size as usize)?
        };
        if checksum(&bytes) != entry.checksum {
            return Err(invalid("Package checksum mismatch"));
        }
        fs::write(to, bytes)
    }
}

fn read_array<const N: usize>(file: &mut File) -> io::Result<[u8; N]> {
    let mut result = [0; N];
    file.read_exact(&mut result)?;
    Ok(result)
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |state, byte| {
        (state ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_open_extract_roundtrip() {
        let root = std::env::temp_dir().join(format!("flopr_bundle_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dist = root.join("dist");
        fs::create_dir_all(dist.join("projects/demo_2d_lantern")).unwrap();
        fs::create_dir_all(dist.join("projects/demo_3d_outpost")).unwrap();
        fs::create_dir_all(dist.join("skills/flopr-engine")).unwrap();

        let stub = root.join("stub.exe");
        fs::write(&stub, b"MZ-STUB-BYTES").unwrap();
        fs::write(dist.join("Flopr.exe"), b"CORE-EDITOR-DATA-123456").unwrap();
        fs::write(dist.join("flopr-build.json"), b"{}").unwrap();
        fs::write(dist.join("LICENSE"), b"MIT License").unwrap();
        fs::write(dist.join("flopr_player.exe"), b"PLAYER-BIN").unwrap();
        fs::write(dist.join("flopr_mcp.exe"), b"MCP-BIN").unwrap();
        fs::write(dist.join("flopr_setup.exe"), b"SETUP-BIN").unwrap();
        fs::write(dist.join("projects/demo_2d_lantern/project.ron"), b"(name:\"Demo2D\")").unwrap();
        fs::write(dist.join("projects/demo_3d_outpost/project.ron"), b"(name:\"Demo3D\")").unwrap();
        fs::write(dist.join("skills/flopr-engine/SKILL.md"), b"# Skill").unwrap();

        let packaged = root.join("packaged.exe");
        pack(&stub, &dist, &packaged).unwrap();

        let mut bundle = Bundle::open(&packaged).unwrap();
        let sizes = bundle.group_sizes();
        assert_eq!(sizes.core, 23 + 11 + 2);
        assert_eq!(sizes.player, 10);
        assert_eq!(sizes.demo, 15 + 15);
        assert_eq!(sizes.mcp, 7 + 9 + 7);

        let extracted_stub = root.join("out_stub.exe");
        bundle.copy_stub(&extracted_stub).unwrap();
        assert_eq!(fs::read(&extracted_stub).unwrap(), b"MZ-STUB-BYTES");

        let core_entry = bundle
            .entries
            .iter()
            .find(|e| e.path == Path::new("Flopr.exe"))
            .unwrap()
            .clone();
        let out_core = root.join("Flopr.exe");
        bundle.extract(&core_entry, &out_core).unwrap();
        assert_eq!(fs::read(&out_core).unwrap(), b"CORE-EDITOR-DATA-123456");

        let _ = fs::remove_dir_all(&root);
    }
}
