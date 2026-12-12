use crate::locale::tr;
use semver::Version;
use serde::Deserialize;
use std::io::{Read, Write};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

const REPO: &str = "https://github.com/MeowFlopr/FloprEngine";
const LATEST: &str = "https://api.github.com/repos/MeowFlopr/FloprEngine/releases/latest";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MAX_INSTALLER_BYTES: u64 = 512 * 1024 * 1024;
const CHECK_REQUEST: &str = "flopr_check_updates";

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

struct Available {
    version: Version,
    page: String,
    installer: Option<Asset>,
}

enum Status {
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Launched,
    Failed(String),
}

enum Event {
    Checked(Result<Option<Available>, String>),
    Launched(Result<(), String>),
}

pub struct Updates {
    status: Status,
    release: Option<Available>,
    worker: Option<Receiver<Event>>,
    open: bool,
}

impl Updates {
    pub fn new(automatic: bool) -> Self {
        let mut updates = Self {
            status: Status::Idle,
            release: None,
            worker: None,
            open: false,
        };
        if automatic {
            updates.check();
        }
        updates
    }

    fn check(&mut self) {
        self.release = None;
        self.status = Status::Checking;
        let (send, receive) = mpsc::channel();
        self.worker = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(Event::Checked(
                check_latest().map_err(|err| err.to_string()),
            ));
        });
    }

    pub fn draw(&mut self, ctx: &egui::Context) {
        let requested = ctx.data_mut(|data| {
            data.remove_temp::<bool>(egui::Id::unique(CHECK_REQUEST))
                .unwrap_or(false)
        });
        if requested {
            self.open = true;
            if self.worker.is_none() {
                self.check();
            }
        }
        if let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(event) => {
                    self.worker = None;
                    self.status = match event {
                        Event::Checked(Ok(Some(release))) => {
                            self.release = Some(release);
                            self.open = true;
                            Status::Available
                        }
                        Event::Checked(Ok(None)) => Status::Current,
                        Event::Launched(Ok(())) => Status::Launched,
                        Event::Checked(Err(error)) | Event::Launched(Err(error)) => {
                            Status::Failed(error)
                        }
                    };
                }
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.status =
                        Status::Failed(tr("The background task ended unexpectedly.").into());
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            }
        }
        if !self.open {
            return;
        }

        let mut download = false;
        let mut retry = false;
        egui::Window::new(tr("Flopr Updates"))
            .id(egui::Id::unique("flopr_updates"))
            .open(&mut self.open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(crate::theme::modal_card_frame())
            .collapsible(false)
            .resizable(false)
            .default_width(340.0)
            .show(ctx, |ui| {
                ui.label(format!("{} {CURRENT}", tr("Installed version")));
                if let Some(release) = &self.release {
                    ui.label(format!("{} {}", tr("Available version"), release.version));
                    ui.hyperlink_to(tr("Open GitHub release"), &release.page);
                    if release.installer.is_some()
                        && self.worker.is_none()
                        && !matches!(self.status, Status::Launched)
                    {
                        download = ui.button(tr("Download and run installer")).clicked();
                    }
                }
                match &self.status {
                    Status::Idle => {}
                    Status::Checking => {
                        ui.spinner();
                        ui.label(tr("Checking GitHub…"));
                    }
                    Status::Current => {
                        ui.label(tr("You have the latest version."));
                    }
                    Status::Available
                        if self
                            .release
                            .as_ref()
                            .is_some_and(|release| release.installer.is_none()) =>
                    {
                        ui.label(tr("Download this release from GitHub."));
                    }
                    Status::Available => {}
                    Status::Downloading => {
                        ui.spinner();
                        ui.label(tr("Downloading and verifying the installer…"));
                    }
                    Status::Launched => {
                        ui.label(tr(
                            "Installer started. Save any open work before closing Flopr.",
                        ));
                    }
                    Status::Failed(error) => {
                        ui.label(tr("Update failed."));
                        ui.weak(error);
                        retry = ui.button(tr("Check again")).clicked();
                    }
                }
            });
        if download
            && let Some(asset) = self
                .release
                .as_mut()
                .and_then(|release| release.installer.take())
        {
            self.status = Status::Downloading;
            let (send, receive) = mpsc::channel();
            self.worker = Some(receive);
            std::thread::spawn(move || match launch_installer(&asset) {
                Ok((mut child, _temp)) => {
                    let _ = send.send(Event::Launched(Ok(())));
                    let _ = child.wait();
                }
                Err(err) => {
                    let _ = send.send(Event::Launched(Err(err.to_string())));
                }
            });
        }
        if retry {
            self.check();
        }
    }
}

pub fn draw_settings(ui: &mut egui::Ui, automatic: &mut bool) -> bool {
    let changed = ui
        .checkbox(automatic, tr("Check for updates at startup"))
        .changed();
    if ui.button(tr("Check for updates now")).clicked() {
        request_check(ui.ctx());
    }
    changed
}

pub fn request_check(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(CHECK_REQUEST), true));
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .https_only(true)
            .build(),
    )
}

fn check_latest() -> Result<Option<Available>, Box<dyn std::error::Error>> {
    let mut response = agent(Duration::from_secs(12))
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("Flopr/", env!("CARGO_PKG_VERSION")))
        .call()?;
    let text = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()?;
    newer_release(serde_json::from_str(&text)?, &Version::parse(CURRENT)?)
}

fn newer_release(
    release: Release,
    current: &Version,
) -> Result<Option<Available>, Box<dyn std::error::Error>> {
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || version.cmp_precedence(current).is_le()
    {
        return Ok(None);
    }

    let page = format!("{REPO}/releases/tag/{}", release.tag_name);
    let arch = match std::env::consts::ARCH {
        "x86_64" => Some("x86_64"),
        "aarch64" => Some("aarch64"),
        _ => None,
    };
    let installer = arch.and_then(|arch| {
        let filename = format!("Flopr-v{version}-windows-{arch}-setup.exe");
        let download_url = format!("{REPO}/releases/download/{}/{filename}", release.tag_name);
        release.assets.into_iter().find(|asset| {
            asset.name == filename
                && asset.browser_download_url == download_url
                && (1..=MAX_INSTALLER_BYTES).contains(&asset.size)
                && asset.digest.as_deref().is_some_and(valid_digest)
        })
    });
    Ok(Some(Available {
        version,
        page,
        installer,
    }))
}

fn valid_digest(digest: &str) -> bool {
    digest
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn launch_installer(
    asset: &Asset,
) -> Result<(std::process::Child, tempfile::TempDir), Box<dyn std::error::Error>> {
    use sha2::{Digest, Sha256};

    let temp = tempfile::Builder::new().prefix("flopr-update-").tempdir()?;
    let path = temp.path().join(&asset.name);
    let mut installer = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let mut response = agent(Duration::from_secs(300))
        .get(&asset.browser_download_url)
        .header("User-Agent", concat!("Flopr/", env!("CARGO_PKG_VERSION")))
        .call()?;
    let reader = response
        .body_mut()
        .with_config()
        .limit(asset.size + 1)
        .reader();
    let mut reader = reader.take(asset.size + 1);
    let mut chunk = [0; 32 * 1024];
    let mut size = 0;
    let mut hasher = Sha256::new();
    loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        size += count as u64;
        installer.write_all(&chunk[..count])?;
        hasher.update(&chunk[..count]);
    }
    if size != asset.size {
        return Err("Unexpected installer size".into());
    }
    installer.flush()?;
    let actual = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let actual = format!("sha256:{actual}");
    if !asset
        .digest
        .as_deref()
        .is_some_and(|expected| actual.eq_ignore_ascii_case(expected))
    {
        return Err("Installer SHA-256 verification failed".into());
    }
    drop(installer);
    let child = std::process::Command::new(path).arg("/NORESTART").spawn()?;
    Ok((child, temp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_stable_versions_and_only_selects_verified_setup_assets() {
        let current = Version::parse("0.6.0").unwrap();
        for tag in ["v0.4.9", "v0.5.0", "v0.6.0", "v0.6.1-rc.1"] {
            let release = Release {
                tag_name: tag.into(),
                draft: false,
                prerelease: false,
                assets: vec![],
            };
            assert!(newer_release(release, &current).unwrap().is_none());
        }
        for (host, selected) in [(REPO, true), ("https://example.com", false)] {
            let tag = "v0.10.0";
            let name = format!("Flopr-{tag}-windows-{}-setup.exe", std::env::consts::ARCH);
            let release = Release {
                tag_name: tag.into(),
                draft: false,
                prerelease: false,
                assets: vec![Asset {
                    browser_download_url: format!("{host}/releases/download/{tag}/{name}"),
                    name,
                    size: 123,
                    digest: Some(format!("sha256:{}", "ab".repeat(32))),
                }],
            };
            let update = newer_release(release, &current).unwrap().unwrap();
            assert_eq!(update.installer.is_some(), selected);
        }
    }
}
