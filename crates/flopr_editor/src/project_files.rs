use crate::config::normalize_path;
use flopr_core::ProjectConfig;
use ron::value::RawValue;
use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct ProjectName<'a> {
    #[serde(borrow)]
    name: &'a RawValue,
}

fn read_manifest(project: &Path) -> Result<(PathBuf, String), String> {
    let path = project.join("project.ron");
    let metadata =
        fs::symlink_metadata(&path).map_err(|err| format!("Read {} — {err}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "{} must be a regular project manifest.",
            path.display()
        ));
    }
    let source =
        fs::read_to_string(&path).map_err(|err| format!("Read {} — {err}", path.display()))?;
    ron::from_str::<ProjectConfig>(&source)
        .map_err(|err| format!("Invalid project manifest — {err}"))?;
    Ok((path, source))
}

pub(crate) fn valid_project_name(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

pub(crate) fn rename_project(project: &Path, name: &str) -> Result<(), String> {
    if !valid_project_name(name) {
        return Err(String::from(
            "Enter a project name without control characters.",
        ));
    }
    let root = selected_project_root(project)?;
    let (manifest, mut source) = read_manifest(&root)?;
    let parsed: ProjectName<'_> = ron::from_str(&source).map_err(|err| err.to_string())?;
    let original = parsed.name.trim().get_ron();
    let start = original
        .as_ptr()
        .addr()
        .checked_sub(source.as_ptr().addr())
        .filter(|offset| *offset <= source.len() - original.len())
        .ok_or_else(|| String::from("Could not locate the project name in the manifest."))?;
    let end = start + original.len();
    let replacement = ron::to_string(name.trim()).map_err(|err| err.to_string())?;
    if original == replacement {
        return Ok(());
    }
    source.replace_range(start..end, &replacement);

    let metadata = fs::metadata(&manifest).map_err(|err| err.to_string())?;
    if metadata.permissions().readonly() {
        return Err(String::from("The project manifest is read-only."));
    }
    let mut temporary = tempfile::Builder::new()
        .prefix(".flopr-project-")
        .tempfile_in(&root)
        .map_err(|err| format!("Could not prepare the new name — {err}"))?;
    temporary
        .write_all(source.as_bytes())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|err| format!("Could not write the project manifest — {err}"))?;
    temporary
        .as_file()
        .set_permissions(metadata.permissions())
        .map_err(|err| format!("Could not preserve the manifest permissions — {err}"))?;
    temporary
        .persist(&manifest)
        .map_err(|err| format!("Could not replace {} — {}", manifest.display(), err.error))?;
    Ok(())
}

fn selected_project_root(project: &Path) -> Result<PathBuf, String> {
    let root = normalize_path(project);
    if root != project
        || root.file_name().is_none()
        || !fs::symlink_metadata(&root).is_ok_and(|meta| meta.is_dir())
    {
        return Err(String::from(
            "The selected project folder is missing or has moved.",
        ));
    }
    Ok(root)
}

pub(crate) fn recycle_project(project: &Path) -> Result<(), String> {
    let root = selected_project_root(project)?;
    if let Ok(exe) = std::env::current_exe()
        && normalize_path(&exe).starts_with(&root)
    {
        return Err(String::from(
            "The project folder contains the running editor.",
        ));
    }
    read_manifest(&root)?;
    move_to_recycle_bin(&root)?;
    if root.is_dir() {
        return Err(String::from("The project folder is still on disk."));
    }
    Ok(())
}

#[cfg(windows)]
fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_NO_UI, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
        IFileOperation, IShellItem, SHCreateItemFromParsingName,
    };
    use windows::core::PCWSTR;

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: The guard is created only after successful COM initialization on this thread.
            unsafe { CoUninitialize() };
        }
    }

    let path_wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: The reserved argument is null. The guard balances this call on the same thread.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|err| format!("Could not initialize Windows Shell — {err}"))?;
    let _apartment = Apartment;

    let operation = || -> windows::core::Result<bool> {
        // SAFETY: COM is initialized, path_wide remains NUL-terminated and alive, and the
        // Shell objects stay on this thread until they are dropped.
        unsafe {
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            operation.SetOperationFlags(
                FOF_NO_UI | FOFX_EARLYFAILURE | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD,
            )?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path_wide.as_ptr()), None)?;
            operation.DeleteItem(&item, None)?;
            operation.PerformOperations()?;
            Ok(operation.GetAnyOperationsAborted()?.as_bool())
        }
    };
    if operation()
        .map_err(|err| format!("Could not move the project to the Recycle Bin — {err}"))?
    {
        return Err(String::from(
            "Moving the project to the Recycle Bin was cancelled.",
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn move_to_recycle_bin(_: &Path) -> Result<(), String> {
    Err(String::from(
        "Moving projects to the Recycle Bin is available on Windows.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_preserves_other_manifest_text_and_escapes_the_new_name() {
        let project = tempfile::tempdir().unwrap();
        let manifest = project.path().join("project.ron");
        let source = r#"(
// Project metadata
name: "Old",
start_scene: "scenes/test.ron",
default_view: Mode2D,
fixed_dt: 0.016666667,
future_setting: "keep me",
)
"#;
        fs::write(&manifest, source).unwrap();

        let new_name = "Пример \"Two\"";
        rename_project(&normalize_path(project.path()), new_name).unwrap();

        let actual = fs::read_to_string(manifest).unwrap();
        let config: ProjectConfig = ron::from_str(&actual).unwrap();
        assert_eq!(config.name, new_name);
        assert_eq!(
            actual,
            source.replace("\"Old\"", &ron::to_string(new_name).unwrap())
        );
    }

    #[test]
    fn recycle_rejects_a_folder_without_a_valid_project_manifest() {
        let folder = tempfile::tempdir().unwrap();
        let path = normalize_path(folder.path());
        let document = path.join("document.txt");
        fs::write(&document, "keep me").unwrap();

        assert!(recycle_project(&path).is_err());
        assert!(document.is_file());
    }
}
