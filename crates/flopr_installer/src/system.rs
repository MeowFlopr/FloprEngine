//! Windows OS integration helpers: registry, shortcuts, PATH updates, disk queries, and file dialogs.

use std::ffi::{OsStr, OsString, c_void};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

pub const APP_KEY: &str = match option_env!("FLOPR_SETUP_APP_KEY") {
    Some(v) => v,
    None => "{09A399E7-E5D9-4558-8BFD-09A3BFB4F897}_is1",
};

const HKCU: isize = 0x8000_0001_u32 as i32 as isize;
const HWND_BROADCAST: isize = 0xffff;
const WM_SETTINGCHANGE: u32 = 0x001a;
const SMTO_ABORTIFHUNG: u32 = 0x0002;
const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const REG_DWORD: u32 = 4;

type Hwnd = isize;

pub fn application_key() -> String {
    format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{APP_KEY}")
}

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn from_wide(text: &[u16]) -> OsString {
    OsString::from_wide(&text[..text.iter().position(|v| *v == 0).unwrap_or(text.len())])
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetFolderPathW(owner: Hwnd, folder: i32, token: isize, flags: u32, out: *mut u16) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(owner: Hwnd, text: *const u16, caption: *const u16, flags: u32) -> i32;
    fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        window: Hwnd,
        attribute: u32,
        value: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *const c_void, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        context: u32,
        iid: *const Guid,
        object: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        len: *mut u32,
    ) -> i32;
    fn RegCreateKeyExW(
        key: isize,
        sub: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        access: u32,
        security: *const c_void,
        out: *mut isize,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        value: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteTreeW(key: isize, sub: *const u16) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn GetDiskFreeSpaceExW(
        directory: *const u16,
        free_bytes_available: *mut u64,
        total_bytes: *mut u64,
        total_free_bytes: *mut u64,
    ) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn WaitForSingleObject(handle: isize, millis: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
    fn CreateMutexW(attributes: *const c_void, initial: i32, name: *const u16) -> isize;
    fn ReleaseMutex(handle: isize) -> i32;
}

pub fn windows_russian() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x19 }
}

pub fn alert_box(message: &str, error: bool) {
    unsafe {
        MessageBoxW(
            0,
            wide(message).as_ptr(),
            wide("Flopr").as_ptr(),
            if error { 0x10 } else { 0x40 },
        );
    }
}

pub fn configure_frameless_window(hwnd: isize) {
    let dark: i32 = 1;
    let round: i32 = 2; // DWMWCP_ROUND
    unsafe {
        if DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4) < 0 {
            DwmSetWindowAttribute(hwnd, 19, (&dark as *const i32).cast(), 4);
        }
        DwmSetWindowAttribute(hwnd, 33, (&round as *const i32).cast(), 4);
    }
}

pub fn folder(csidl: i32) -> io::Result<PathBuf> {
    let mut buffer = [0; 260];
    let status = unsafe { SHGetFolderPathW(0, csidl, 0, 0, buffer.as_mut_ptr()) };
    hresult(status)?;
    Ok(PathBuf::from(from_wide(&buffer)))
}

pub fn free_disk_bytes(path: &Path) -> Option<u64> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    let query = if probe.as_os_str().is_empty() {
        path
    } else {
        &probe
    };
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide(query).as_ptr(),
            &mut avail,
            &mut total,
            &mut free,
        )
    };
    (ok != 0).then_some(avail)
}

pub fn browse_folder(initial: &Path, title: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if initial.is_dir() {
        dialog = dialog.set_directory(initial);
    } else if let Some(parent) = initial.parent().filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(parent);
    }
    dialog.pick_folder()
}

pub fn browse_config_file(initial: &Path, title: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(title)
        .add_filter("JSON / JSONC", &["json", "jsonc"]);
    if let Some(parent) = initial.parent().filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(parent);
    }
    dialog.pick_file()
}

struct Com;

impl Com {
    fn new() -> io::Result<Self> {
        hresult(unsafe { CoInitializeEx(null(), 2) })?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn hresult(status: i32) -> io::Result<()> {
    if status < 0 {
        Err(io::Error::other(format!(
            "Windows error 0x{:08X}",
            status as u32
        )))
    } else {
        Ok(())
    }
}

struct ComPtr(*mut c_void);

impl ComPtr {
    fn method(&self, index: usize) -> *const c_void {
        // COM interfaces expose IUnknown followed by methods in declaration order.
        unsafe { *(*(self.0 as *const *const *const c_void)).add(index) }
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        unsafe {
            let release: extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(self.method(2));
            release(self.0);
        }
    }
}

pub fn shortcut(path: &Path, target: &Path, directory: &Path) -> io::Result<()> {
    let _com = Com::new()?;
    const CLASS: Guid = Guid(0x00021401, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    const SHELL_LINK: Guid = Guid(0x000214f9, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    const PERSIST_FILE: Guid = Guid(0x0000010b, 0, 0, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
    let mut object = null_mut();
    unsafe {
        hresult(CoCreateInstance(
            &CLASS,
            null_mut(),
            1,
            &SHELL_LINK,
            &mut object,
        ))?;
        let link = ComPtr(object);
        type SetText = extern "system" fn(*mut c_void, *const u16) -> i32;
        let set_path: SetText = std::mem::transmute(link.method(20));
        let set_folder: SetText = std::mem::transmute(link.method(9));
        hresult(set_path(link.0, wide(target).as_ptr()))?;
        hresult(set_folder(link.0, wide(directory).as_ptr()))?;
        let query: extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(link.method(0));
        hresult(query(link.0, &PERSIST_FILE, &mut object))?;
        let persistence = ComPtr(object);
        let save: extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
            std::mem::transmute(persistence.method(6));
        hresult(save(persistence.0, wide(path).as_ptr(), 1))
    }
}

fn reg_get_string(subkey: &str, name: &str) -> Option<(OsString, u32)> {
    let key = wide(subkey);
    let name = wide(name);
    let mut len = 0u32;
    let mut kind = 0u32;
    // `RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND` = 0x1000_0006
    let flags = 0x1000_0006;
    let status = unsafe {
        RegGetValueW(
            HKCU,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            &mut kind,
            null_mut(),
            &mut len,
        )
    };
    if status != 0 || !(2..=65536).contains(&len) {
        return None;
    }
    let mut buffer = vec![0u16; len.div_ceil(2) as usize];
    let status = unsafe {
        RegGetValueW(
            HKCU,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut len,
        )
    };
    (status == 0).then(|| (from_wide(&buffer), kind))
}

pub fn state(name: &str) -> Option<OsString> {
    reg_get_string(&application_key(), name).map(|(value, _)| value)
}

pub struct Registry(isize);

impl Registry {
    pub fn open() -> io::Result<Self> {
        Self::open_subkey(&application_key())
    }

    fn open_subkey(subkey: &str) -> io::Result<Self> {
        let mut key = 0;
        let status = unsafe {
            RegCreateKeyExW(
                HKCU,
                wide(subkey).as_ptr(),
                0,
                null(),
                0,
                2 | 1,
                null(),
                &mut key,
                null_mut(),
            )
        };
        registry_status(status)?;
        Ok(Self(key))
    }

    pub fn text(&self, name: &str, value: impl AsRef<OsStr>) -> io::Result<()> {
        self.text_with_kind(name, value, REG_SZ)
    }

    fn text_with_kind(&self, name: &str, value: impl AsRef<OsStr>, kind: u32) -> io::Result<()> {
        let value = wide(value);
        let status = unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                kind,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        registry_status(status)
    }

    pub fn flag(&self, name: &str) -> io::Result<()> {
        let status = unsafe {
            RegSetValueExW(
                self.0,
                wide(name).as_ptr(),
                0,
                REG_DWORD,
                1u32.to_le_bytes().as_ptr(),
                4,
            )
        };
        registry_status(status)
    }

    pub fn remove() -> io::Result<()> {
        let status = unsafe { RegDeleteTreeW(HKCU, wide(application_key()).as_ptr()) };
        if status == 2 {
            Ok(())
        } else {
            registry_status(status)
        }
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn registry_status(status: i32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status))
    }
}

fn broadcast_environment_change() {
    let env = wide("Environment");
    let mut result = 0usize;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            1500,
            &mut result,
        );
    }
}

fn normalize_path_segment(s: &str) -> String {
    let trimmed = s.trim().trim_end_matches(['\\', '/']);
    trimmed.to_ascii_lowercase()
}

pub fn merge_path_entries(current: &str, dir: &str) -> (String, bool) {
    let target_norm = normalize_path_segment(dir);
    let mut parts: Vec<&str> = current
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts
        .iter()
        .any(|entry| normalize_path_segment(entry) == target_norm)
    {
        return (current.to_owned(), false);
    }
    let clean_dir = dir.trim().trim_end_matches(['\\', '/']);
    parts.push(clean_dir);
    (parts.join(";"), true)
}

pub fn strip_path_entries(current: &str, dir: &str) -> (String, bool) {
    let target_norm = normalize_path_segment(dir);
    let parts: Vec<&str> = current
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|entry| normalize_path_segment(entry) != target_norm)
        .collect();
    if kept.len() == parts.len() {
        return (current.to_owned(), false);
    }
    (kept.join(";"), true)
}

pub fn add_to_user_path(dir: &Path) -> io::Result<bool> {
    let dir_str = dir.to_string_lossy();
    let (current, kind) = reg_get_string("Environment", "Path")
        .map(|(v, k)| (v.to_string_lossy().into_owned(), k))
        .unwrap_or_else(|| (String::new(), REG_EXPAND_SZ));
    let (updated, changed) = merge_path_entries(&current, &dir_str);
    if !changed {
        return Ok(false);
    }
    let reg = Registry::open_subkey("Environment")?;
    let write_kind = if updated.contains('%') || kind == REG_EXPAND_SZ {
        REG_EXPAND_SZ
    } else {
        REG_SZ
    };
    reg.text_with_kind("Path", updated, write_kind)?;
    broadcast_environment_change();
    Ok(true)
}

pub fn remove_from_user_path(dir: &Path) -> io::Result<()> {
    let Some((current, kind)) = reg_get_string("Environment", "Path") else {
        return Ok(());
    };
    let current = current.to_string_lossy();
    let (updated, changed) = strip_path_entries(&current, &dir.to_string_lossy());
    if !changed {
        return Ok(());
    }
    let reg = Registry::open_subkey("Environment")?;
    let write_kind = if updated.contains('%') || kind == REG_EXPAND_SZ {
        REG_EXPAND_SZ
    } else {
        REG_SZ
    };
    reg.text_with_kind("Path", updated, write_kind)?;
    broadcast_environment_change();
    Ok(())
}

pub fn wait_exit(pid: u32) -> io::Result<()> {
    let process = unsafe { OpenProcess(0x0010_0000, 0, pid) };
    if process == 0 {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(87) {
            Ok(())
        } else {
            Err(error)
        };
    }
    let result = unsafe { WaitForSingleObject(process, 10_000) };
    unsafe { CloseHandle(process) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::other("The previous setup process is still open"))
    }
}

pub struct ActiveSetup(isize);

impl ActiveSetup {
    pub fn acquire() -> io::Result<Self> {
        let name = wide(format!(r"Local\FloprSetup-{APP_KEY}"));
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = unsafe { WaitForSingleObject(handle, 0) };
        if matches!(result, 0 | 0x80) {
            Ok(Self(handle))
        } else {
            unsafe { CloseHandle(handle) };
            Err(io::Error::other(
                "Another Flopr installation or removal is running",
            ))
        }
    }
}

impl Drop for ActiveSetup {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_merge_and_strip_are_idempotent_and_case_insensitive() {
        let base = r"C:\Tools;D:\SDK\bin";
        let (added, changed) = merge_path_entries(base, r"C:\Users\Me\AppData\Local\Programs\Flopr\");
        assert!(changed);
        assert_eq!(added, r"C:\Tools;D:\SDK\bin;C:\Users\Me\AppData\Local\Programs\Flopr");

        let (dup, dup_changed) =
            merge_path_entries(&added, r"c:\users\me\appdata\local\programs\flopr");
        assert!(!dup_changed);
        assert_eq!(dup, added);

        let (removed, rem_changed) =
            strip_path_entries(&added, r"c:\users\me\appdata\local\programs\flopr\");
        assert!(rem_changed);
        assert_eq!(removed, base);
    }
}
