//! Windows `.ico` encoding and PE icon resource replacement helpers.

use image::ImageEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub(crate) struct IconFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

fn encode_dib_32bpp(rgba: &image::RgbaImage) -> Vec<u8> {
    let w = rgba.width();
    let h = rgba.height();
    let xor_size = (w * h * 4) as usize;
    let and_row_stride = (((w + 31) / 32) * 4) as usize;
    let and_size = and_row_stride * h as usize;
    let mut out = Vec::with_capacity(40 + xor_size + and_size);

    // BITMAPINFOHEADER (40 bytes): biHeight is doubled to include the 1-bpp AND mask.
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&((h * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(xor_size as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA XOR bitmap.
    for y in (0..h).rev() {
        for x in 0..w {
            let p = rgba.get_pixel(x, y);
            out.push(p[2]);
            out.push(p[1]);
            out.push(p[0]);
            out.push(p[3]);
        }
    }

    // Bottom-up 1-bpp AND mask.
    let mut and_mask = vec![0u8; and_size];
    for row in 0..h {
        let src_y = h - 1 - row;
        let row_offset = row as usize * and_row_stride;
        for x in 0..w {
            if rgba.get_pixel(x, src_y)[3] == 0 {
                and_mask[row_offset + (x as usize / 8)] |= 0x80 >> (x % 8);
            }
        }
    }
    out.extend_from_slice(&and_mask);
    out
}

fn parse_ico_frames(bytes: &[u8]) -> Result<Vec<IconFrame>, String> {
    if bytes.len() < 6 {
        return Err(String::from("Invalid ICO header"));
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let dir_end = 6 + count * 16;
    if count == 0 || bytes.len() < dir_end {
        return Err(String::from("Invalid ICO directory"));
    }
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let e = &bytes[6 + i * 16..6 + (i + 1) * 16];
        let w = if e[0] == 0 { 256 } else { e[0] as u32 };
        let h = if e[1] == 0 { 256 } else { e[1] as u32 };
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| String::from("ICO entry overflow"))?;
        if end > bytes.len() || size == 0 {
            return Err(String::from("ICO entry out of bounds"));
        }
        frames.push(IconFrame {
            width: w,
            height: h,
            data: bytes[offset..end].to_vec(),
        });
    }
    Ok(frames)
}

pub(crate) fn build_icon_frames_from_path(icon_path: &Path) -> Result<Vec<IconFrame>, String> {
    let bytes = fs::read(icon_path)
        .map_err(|e| format!("Cannot read icon '{}': {e}", icon_path.display()))?;
    if bytes.len() >= 6 && bytes[0..4] == [0, 0, 1, 0] {
        return parse_ico_frames(&bytes);
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Cannot decode icon '{}': {e}", icon_path.display()))?;
    let filter = if img.width().max(img.height()) <= 64 {
        FilterType::Nearest
    } else {
        FilterType::Lanczos3
    };
    let mut frames = Vec::with_capacity(4);
    for size in [16u32, 32, 48, 256] {
        let resized = img.resize_exact(size, size, filter).to_rgba8();
        let data = if size == 256 {
            let mut png = Vec::new();
            PngEncoder::new(&mut png)
                .write_image(resized.as_raw(), size, size, image::ExtendedColorType::Rgba8)
                .map_err(|e| format!("Cannot encode 256px PNG icon frame: {e}"))?;
            png
        } else {
            encode_dib_32bpp(&resized)
        };
        frames.push(IconFrame {
            width: size,
            height: size,
            data,
        });
    }
    Ok(frames)
}

#[cfg(windows)]
mod win32 {
    use super::IconFrame;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    type Hmodule = *mut c_void;
    type Handle = *mut c_void;
    type Bool = i32;
    type Lpcwstr = *const u16;

    const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x0000_0002;
    const RT_ICON: usize = 3;
    const RT_GROUP_ICON: usize = 14;

    #[derive(Clone)]
    enum ResName {
        Int(u16),
        Str(Vec<u16>),
    }

    impl ResName {
        unsafe fn from_raw(ptr: Lpcwstr) -> Self {
            let val = ptr as usize;
            if val < 0x10000 {
                Self::Int(val as u16)
            } else {
                let mut len = 0usize;
                unsafe {
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len + 1);
                    Self::Str(slice.to_vec())
                }
            }
        }

        fn as_lpcwstr(&self) -> Lpcwstr {
            match self {
                Self::Int(id) => *id as usize as Lpcwstr,
                Self::Str(buf) => buf.as_ptr(),
            }
        }
    }

    struct EnumCtx {
        entries: Vec<(usize, ResName, u16)>,
    }

    unsafe extern "system" fn enum_lang_cb(
        _hmod: Hmodule,
        rtype: Lpcwstr,
        rname: Lpcwstr,
        lang: u16,
        lparam: isize,
    ) -> Bool {
        let ctx = unsafe { &mut *(lparam as *mut EnumCtx) };
        let name = unsafe { ResName::from_raw(rname) };
        ctx.entries.push((rtype as usize, name, lang));
        1
    }

    unsafe extern "system" fn enum_name_cb(
        hmod: Hmodule,
        rtype: Lpcwstr,
        rname: Lpcwstr,
        lparam: isize,
    ) -> Bool {
        unsafe {
            EnumResourceLanguagesW(hmod, rtype, rname, Some(enum_lang_cb), lparam);
        }
        1
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(lpLibFileName: Lpcwstr, hFile: Handle, dwFlags: u32) -> Hmodule;
        fn FreeLibrary(hLibModule: Hmodule) -> Bool;
        fn EnumResourceNamesW(
            hModule: Hmodule,
            lpType: Lpcwstr,
            lpEnumFunc: Option<unsafe extern "system" fn(Hmodule, Lpcwstr, Lpcwstr, isize) -> Bool>,
            lParam: isize,
        ) -> Bool;
        fn EnumResourceLanguagesW(
            hModule: Hmodule,
            lpType: Lpcwstr,
            lpName: Lpcwstr,
            lpEnumFunc: Option<
                unsafe extern "system" fn(Hmodule, Lpcwstr, Lpcwstr, u16, isize) -> Bool,
            >,
            lParam: isize,
        ) -> Bool;
        fn BeginUpdateResourceW(pFileName: Lpcwstr, bDeleteExistingResources: Bool) -> Handle;
        fn UpdateResourceW(
            hUpdate: Handle,
            lpType: Lpcwstr,
            lpName: Lpcwstr,
            wLanguage: u16,
            lpData: *const u8,
            cb: u32,
        ) -> Bool;
        fn EndUpdateResourceW(hUpdate: Handle, fDiscard: Bool) -> Bool;
        fn GetLastError() -> u32;
    }

    fn to_wide_null(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn collect_existing_icons(wide_path: &[u16]) -> Result<Vec<(usize, ResName, u16)>, String> {
        let hmod = unsafe { LoadLibraryExW(wide_path.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE) };
        if hmod.is_null() {
            let err = unsafe { GetLastError() };
            return Err(format!("LoadLibraryExW failed with Win32 error {err}"));
        }
        let mut ctx = EnumCtx { entries: Vec::new() };
        let lparam = (&mut ctx as *mut EnumCtx) as isize;
        unsafe {
            EnumResourceNamesW(hmod, RT_GROUP_ICON as Lpcwstr, Some(enum_name_cb), lparam);
            EnumResourceNamesW(hmod, RT_ICON as Lpcwstr, Some(enum_name_cb), lparam);
            FreeLibrary(hmod);
        }
        Ok(ctx.entries)
    }

    fn build_group_icon_dir(frames: &[IconFrame]) -> Vec<u8> {
        let count = frames.len().min(u16::MAX as usize);
        let mut grp = Vec::with_capacity(6 + count * 14);
        grp.extend_from_slice(&0u16.to_le_bytes());
        grp.extend_from_slice(&1u16.to_le_bytes());
        grp.extend_from_slice(&(count as u16).to_le_bytes());
        for (idx, frame) in frames.iter().take(count).enumerate() {
            let w_byte = if frame.width >= 256 { 0 } else { frame.width as u8 };
            let h_byte = if frame.height >= 256 { 0 } else { frame.height as u8 };
            grp.push(w_byte);
            grp.push(h_byte);
            grp.push(0);
            grp.push(0);
            grp.extend_from_slice(&1u16.to_le_bytes());
            grp.extend_from_slice(&32u16.to_le_bytes());
            grp.extend_from_slice(&(frame.data.len() as u32).to_le_bytes());
            grp.extend_from_slice(&((idx + 1) as u16).to_le_bytes());
        }
        grp
    }

    pub(crate) fn replace_exe_icon(exe_path: &Path, frames: &[IconFrame]) -> Result<(), String> {
        if frames.is_empty() {
            return Err(String::from("Icon has no image frames"));
        }
        let wide = to_wide_null(exe_path);
        let existing = collect_existing_icons(&wide)?;
        let handle = unsafe { BeginUpdateResourceW(wide.as_ptr(), 0) };
        if handle.is_null() {
            let err = unsafe { GetLastError() };
            return Err(format!("BeginUpdateResourceW failed with Win32 error {err}"));
        }

        let mut ok = true;
        for (rtype, name, lang) in &existing {
            let res = unsafe {
                UpdateResourceW(
                    handle,
                    *rtype as Lpcwstr,
                    name.as_lpcwstr(),
                    *lang,
                    ptr::null(),
                    0,
                )
            };
            if res == 0 {
                ok = false;
                break;
            }
        }

        if ok {
            for (idx, frame) in frames.iter().take(u16::MAX as usize).enumerate() {
                let icon_id = (idx + 1) as Lpcwstr;
                let res = unsafe {
                    UpdateResourceW(
                        handle,
                        RT_ICON as Lpcwstr,
                        icon_id,
                        0,
                        frame.data.as_ptr(),
                        frame.data.len() as u32,
                    )
                };
                if res == 0 {
                    ok = false;
                    break;
                }
            }
        }

        if ok {
            let grp = build_group_icon_dir(frames);
            let res = unsafe {
                UpdateResourceW(
                    handle,
                    RT_GROUP_ICON as Lpcwstr,
                    1usize as Lpcwstr,
                    0,
                    grp.as_ptr(),
                    grp.len() as u32,
                )
            };
            if res == 0 {
                ok = false;
            }
        }

        if !ok {
            let err = unsafe { GetLastError() };
            unsafe {
                EndUpdateResourceW(handle, 1);
            }
            return Err(format!("UpdateResourceW failed with Win32 error {err}"));
        }
        if unsafe { EndUpdateResourceW(handle, 0) } == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!("EndUpdateResourceW failed with Win32 error {err}"));
        }
        Ok(())
    }
}

#[cfg(windows)]
pub(crate) fn replace_exe_icon(exe_path: &Path, icon_path: &Path) -> Result<(), String> {
    let frames = build_icon_frames_from_path(icon_path)?;
    win32::replace_exe_icon(exe_path, &frames)
}

#[cfg(not(windows))]
pub(crate) fn replace_exe_icon(_exe_path: &Path, _icon_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_four_ico_frames_from_png() {
        let dir = std::env::temp_dir().join("flopr_win_icon_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let png_path = dir.join("icon.png");
        let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([220, 80, 40, 255]));
        img.save(&png_path).unwrap();

        let frames = build_icon_frames_from_path(&png_path).unwrap();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].width, 16);
        assert_eq!(frames[1].width, 32);
        assert_eq!(frames[2].width, 48);
        assert_eq!(frames[3].width, 256);
        // 256x256 uses PNG signature; smaller sizes use 40-byte BITMAPINFOHEADER.
        assert_eq!(&frames[3].data[..4], b"\x89PNG");
        assert_eq!(&frames[0].data[..4], &40u32.to_le_bytes());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn replaces_pe_icon_on_copied_windows_executable() {
        let dir = std::env::temp_dir().join("flopr_win_icon_pe_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let exe_copy = dir.join("custom_game.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe_copy).unwrap();

        let png_path = dir.join("icon.png");
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([50, 200, 120, 255]));
        img.save(&png_path).unwrap();

        replace_exe_icon(&exe_copy, &png_path).unwrap();
        assert!(exe_copy.is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
