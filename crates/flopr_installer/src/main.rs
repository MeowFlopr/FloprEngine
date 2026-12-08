//! Commercial-safe, self-extracting GPU Liquid Glass installer and uninstaller for Flopr.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod bundle;
mod glass_gpu;
mod install;
mod logo;
mod system;
mod widgets;
mod wizard;

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const VERSION: &str = match option_env!("FLOPR_SETUP_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let [verb, directory, output, log] = args.as_slice()
        && verb == "--pack"
    {
        let result = std::env::current_exe()
            .and_then(|stub| bundle::pack(&stub, Path::new(directory), Path::new(output)));
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _ = fs::write(log, error.to_string());
                ExitCode::FAILURE
            }
        };
    }

    let silent = install::has(&args, "VERYSILENT") || install::has(&args, "SILENT");
    match run(&args, silent) {
        Ok(code) => code.into(),
        Err(error) => {
            if let Some(log) = install::value(&args, "LOG") {
                let _ = fs::write(log, error.to_string());
            }
            if !silent {
                system::alert_box(&error.to_string(), true);
            }
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString], silent: bool) -> io::Result<u8> {
    let executable = std::env::current_exe()?;
    if let Some(folder) = install::value(args, "REMOVEFROM") {
        let parent = install::value(args, "PARENT")
            .and_then(|pid| pid.to_str()?.parse().ok())
            .ok_or_else(|| io::Error::other("Missing uninstall process"))?;
        system::wait_exit(parent)?;
        install::uninstall(Path::new(&folder))?;
        if !silent {
            system::alert_box(
                if system::windows_russian() {
                    "Flopr удалён. Проекты и настройки сохранены."
                } else {
                    "Flopr was removed. Your projects and settings were kept."
                },
                false,
            );
        }
        return Ok(0);
    }
    if install::has(args, "UNINSTALL")
        || executable
            .file_name()
            .is_some_and(|name| name == install::UNINSTALLER)
    {
        let folder = executable
            .parent()
            .ok_or_else(|| io::Error::other("Missing installation folder"))?
            .to_path_buf();
        if silent {
            install::remove_from_temporary(&executable, &folder, true)?;
            return Ok(0);
        }
        return wizard::run_ui(wizard::Mode::Uninstall { executable, folder });
    }

    let plan = install::Plan::from_args(args)?;
    if !silent {
        return wizard::run_ui(wizard::Mode::Install { executable, plan });
    }
    let outcome = install::install(&executable, &plan, |_| {})?;
    let warnings = outcome.warnings.join("\n");
    if let Some(file) = install::value(args, "LOG") {
        let log = format!(
            "Flopr {VERSION} installed in {}\n{warnings}",
            plan.app.display()
        );
        fs::write(file, log)?;
    }
    if !warnings.is_empty()
        && let Some(file) = install::value(args, "FLOPRWARNINGS")
    {
        fs::write(PathBuf::from(file), warnings)?;
    }
    if !outcome.restarts.is_empty()
        && let Some(file) = install::value(args, "FLOPRRESTART")
    {
        fs::write(PathBuf::from(file), outcome.restarts.join("\n"))?;
    }
    Ok(0)
}
