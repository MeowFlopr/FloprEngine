use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path) = env::var("PATH") {
        for dir in env::split_paths(&path) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if kits_root.is_dir()
        && let Ok(entries) = fs::read_dir(kits_root)
    {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        if let Some(last) = versions.pop() {
            return Some(last);
        }
    }
    None
}

fn main() {
    let icon_path = Path::new("../../assets/brand/flopr_icon.ico");
    println!("cargo:rerun-if-changed={}", icon_path.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(abs_icon) = fs::canonicalize(icon_path) else {
        return;
    };
    let Some(rc) = find_rc_exe() else {
        return;
    };
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_file = out_dir.join("flopr_icon.rc");
    let res_file = out_dir.join("flopr_icon.res");
    let icon_str = abs_icon
        .display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .replace('\\', "\\\\");
    fs::write(&rc_file, format!("1 ICON \"{icon_str}\"\n")).unwrap();

    let status = Command::new(rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();
    if let Ok(s) = status
        && s.success()
        && res_file.is_file()
    {
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    }
}
