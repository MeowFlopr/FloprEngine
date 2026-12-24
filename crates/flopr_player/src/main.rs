#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod check;

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
fn main() -> std::process::ExitCode {
    if std::env::args_os().skip(1).any(|arg| arg == "--check") {
        return check::run(std::env::args_os().skip(1));
    }
    if std::env::args_os().skip(1).any(|arg| arg == "--headless-smoke") {
        return flopr_player::headless_smoke::run(std::env::args_os().skip(1));
    }
    flopr_player::run_desktop();
    std::process::ExitCode::SUCCESS
}

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn main() {}
