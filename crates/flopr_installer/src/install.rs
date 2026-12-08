//! Installation plan, CLI compatibility, MCP detection, transactional install/uninstall, and settings seeding.

use crate::VERSION;
use crate::bundle::{self, Bundle, Group};
use crate::system::{self, Registry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const MANIFEST: &str = ".flopr-install.files";
pub const UNINSTALLER: &str = "FloprUninstall.exe";

pub const CLIENTS: [(&str, &str, &str); 6] = [
    ("codex", "Codex", "MCP + skills -> ~/.codex & ~/.agents/skills"),
    ("claude", "Claude Code", "MCP + skills -> ~/.claude.json & ~/.claude/skills"),
    ("antigravity", "Google Antigravity", "MCP + skills -> ~/.gemini/config"),
    ("opencode", "OpenCode 2", "MCP + skills -> ~/.config/opencode"),
    ("opencode_v1", "OpenCode 1", "MCP + skills -> ~/.config/opencode"),
    ("customclient", "JSON / JSONC", "Custom config & skills path"),
];

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InitialTheme {
    Material3Expressive,
    #[default]
    LiquidGlass,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentPreset {
    #[default]
    MineralTeal,
    IndigoPulse,
    CobaltSky,
    CoralBloom,
    AmberSpark,
    LimeMint,
}

impl AccentPreset {
    pub const ALL: [Self; 6] = [
        Self::MineralTeal,
        Self::IndigoPulse,
        Self::CobaltSky,
        Self::CoralBloom,
        Self::AmberSpark,
        Self::LimeMint,
    ];

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::MineralTeal => [78, 205, 196],
            Self::IndigoPulse => [138, 124, 255],
            Self::CobaltSky => [88, 166, 255],
            Self::CoralBloom => [244, 114, 146],
            Self::AmberSpark => [245, 184, 78],
            Self::LimeMint => [132, 222, 118],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MineralTeal => "Mineral Teal",
            Self::IndigoPulse => "Indigo Pulse",
            Self::CobaltSky => "Cobalt Sky",
            Self::CoralBloom => "Coral Bloom",
            Self::AmberSpark => "Amber Spark",
            Self::LimeMint => "Lime Mint",
        }
    }

    pub fn json_name(self) -> &'static str {
        match self {
            Self::MineralTeal => "MineralTeal",
            Self::IndigoPulse => "IndigoPulse",
            Self::CobaltSky => "CobaltSky",
            Self::CoralBloom => "CoralBloom",
            Self::AmberSpark => "AmberSpark",
            Self::LimeMint => "LimeMint",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Editor,
    Compact,
    Full,
    Custom,
}

#[derive(Clone)]
pub struct Plan {
    pub app: PathBuf,
    pub demo_dir: PathBuf,
    pub config: PathBuf,
    pub skills: PathBuf,
    pub player: bool,
    pub demo: bool,
    pub mcp: bool,
    pub start: bool,
    pub desktop: bool,
    pub add_to_path: bool,
    pub russian: bool,
    pub apply_ui_settings: bool,
    pub initial_theme: InitialTheme,
    pub accent_preset: AccentPreset,
    pub ui_scale: f32,
    pub playful_motion: bool,
    pub clients: BTreeSet<usize>,
    pub launch_after: bool,
    pub open_demo_after: bool,
}

impl Plan {
    pub fn from_args(args: &[OsString]) -> io::Result<Self> {
        let local = system::folder(28)?;
        let documents = system::folder(5)?;
        let previous_component =
            state("FloprComponents").or_else(|| state("Inno Setup: Selected Components"));
        let native_tasks = system::state("FloprTasks");
        let previous_tasks = native_tasks
            .clone()
            .or_else(|| system::state("Inno Setup: Selected Tasks"));
        let previous_language = state("FloprLanguage").or_else(|| state("Inno Setup: Language"));
        let russian = match value(args, "LANG").or(previous_language) {
            Some(language) => {
                language.eq_ignore_ascii_case("russian") || language.eq_ignore_ascii_case("ru")
            }
            None => system::windows_russian(),
        };
        let mut plan = Self {
            app: value(args, "DIR")
                .map(PathBuf::from)
                .or_else(registered_dir)
                .unwrap_or_else(|| local.join("Programs/Flopr")),
            demo_dir: field(
                args,
                "FLOPRDEMODIR",
                "FloprDemoDir",
                "Inno Setup CodeFile: DemoDir",
            )
            .unwrap_or_else(|| documents.join("FloprProjects")),
            config: field(
                args,
                "FLOPRCONFIG",
                "FloprConfig",
                "Inno Setup CodeFile: OtherMcpConfig",
            )
            .unwrap_or_default(),
            skills: field(
                args,
                "FLOPRSKILLS",
                "FloprSkills",
                "Inno Setup CodeFile: OtherSkills",
            )
            .unwrap_or_default(),
            player: true,
            demo: true,
            mcp: true,
            start: true,
            desktop: false,
            add_to_path: false,
            russian,
            apply_ui_settings: !has_existing_editor_settings(),
            initial_theme: InitialTheme::LiquidGlass,
            accent_preset: AccentPreset::MineralTeal,
            ui_scale: 1.0,
            playful_motion: true,
            clients: BTreeSet::new(),
            launch_after: true,
            open_demo_after: false,
        };
        let kind = value(args, "TYPE");
        match kind
            .as_deref()
            .and_then(OsStr::to_str)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("full") => plan.set_preset(Preset::Full),
            Some("compact") => plan.set_preset(Preset::Compact),
            Some("editoronly" | "editor") => plan.set_preset(Preset::Editor),
            _ => {
                if let Some(selected) = value(args, "COMPONENTS").or(previous_component) {
                    let includes = |name| selection_has(&selected, name);
                    plan.player = includes("player");
                    plan.demo = includes("demo");
                    plan.mcp = includes("mcp");
                }
            }
        }
        if let Some(tasks) = value(args, "TASKS") {
            plan.set_tasks(&tasks, false);
        } else if let Some(tasks) = previous_tasks {
            plan.set_tasks(&tasks, native_tasks.is_none());
        }
        if has(args, "NOICONS") {
            plan.start = false;
        }
        Ok(plan)
    }

    fn set_tasks(&mut self, tasks: &OsStr, default_start: bool) {
        self.start = selection_has(tasks, "startmenu") || default_start;
        self.desktop = selection_has(tasks, "desktop");
        self.add_to_path = selection_has(tasks, "addpath");
        self.clients = CLIENTS
            .iter()
            .enumerate()
            .filter_map(|(i, (name, _, _))| selection_has(tasks, name).then_some(i))
            .collect();
        if self.clients.contains(&3) {
            self.clients.remove(&4);
        }
    }

    pub fn preset(&self) -> Preset {
        match (self.player, self.demo, self.mcp) {
            (false, false, false) => Preset::Editor,
            (true, false, false) => Preset::Compact,
            (true, true, true) => Preset::Full,
            _ => Preset::Custom,
        }
    }

    pub fn set_preset(&mut self, preset: Preset) {
        if preset == Preset::Custom {
            return;
        }
        self.player = preset != Preset::Editor;
        self.demo = preset == Preset::Full;
        self.mcp = self.demo;
    }

    pub fn toggle_client(&mut self, index: usize) {
        if !self.clients.remove(&index) {
            self.clients.insert(index);
            if index == 3 {
                self.clients.remove(&4);
            }
            if index == 4 {
                self.clients.remove(&3);
            }
        }
    }

    pub fn selected(&self, group: Group) -> bool {
        match group {
            Group::Core => true,
            Group::Player => self.player,
            Group::Demo => self.demo,
            Group::Mcp => self.mcp,
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        if !self.app.is_absolute() || self.app.parent().is_none() {
            return Err(problem(
                self,
                "Choose an absolute installation folder.",
                "Укажите полный путь к папке установки.",
            ));
        }
        if self.demo && !self.demo_dir.is_absolute() {
            return Err(problem(
                self,
                "Choose an absolute demo folder.",
                "Укажите полный путь к папке демопроекта.",
            ));
        }
        if self.mcp
            && self.clients.contains(&5)
            && (!self.config.is_absolute() || !self.skills.is_absolute())
        {
            return Err(problem(
                self,
                "Enter absolute paths for the client configuration and skills.",
                "Укажите полные пути к конфигурации клиента и навыкам.",
            ));
        }
        Ok(())
    }

    pub fn tr<'a>(&self, en: &'a str, ru: &'a str) -> &'a str {
        if self.russian { ru } else { en }
    }
}

pub fn detect_installed_clients() -> [bool; 6] {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let Some(home) = home else {
        return [false; 6];
    };
    let codex = std::env::var_os("CODEX_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    let claude_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    let opencode_root = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("opencode");
    let antigravity_dir = home.join(".gemini/config");

    let opencode_present = opencode_root.exists();
    [
        codex.exists(),
        claude_dir.exists() || home.join(".claude.json").is_file(),
        antigravity_dir.exists() || home.join(".gemini/antigravity").exists(),
        opencode_present,
        opencode_present,
        false,
    ]
}

fn problem(plan: &Plan, english: &str, russian: &str) -> io::Error {
    io::Error::other(plan.tr(english, russian))
}

fn field(args: &[OsString], flag: &str, primary: &str, legacy: &str) -> Option<PathBuf> {
    value(args, flag)
        .or_else(|| state(primary))
        .or_else(|| state(legacy))
        .map(PathBuf::from)
}

fn selection_has(items: &OsStr, item: &str) -> bool {
    items
        .to_string_lossy()
        .split(',')
        .any(|value| value.trim().eq_ignore_ascii_case(item))
}

pub fn value(args: &[OsString], name: &str) -> Option<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    args.iter().rev().find_map(|arg| {
        let text: Vec<u16> = arg.encode_wide().collect();
        let equals = text.iter().position(|ch| *ch == b'=' as u16)?;
        let prefix = String::from_utf16_lossy(&text[..equals]);
        prefix
            .strip_prefix('/')
            .is_some_and(|p| p.eq_ignore_ascii_case(name))
            .then(|| OsString::from_wide(&text[equals + 1..]))
    })
}

pub fn has(args: &[OsString], name: &str) -> bool {
    args.iter().any(|arg| {
        arg.to_str()
            .and_then(|s| s.strip_prefix('/'))
            .is_some_and(|s| s.eq_ignore_ascii_case(name))
    })
}

fn state(name: &str) -> Option<OsString> {
    system::state(name).filter(|value| !value.is_empty())
}

pub fn registered_dir() -> Option<PathBuf> {
    state("InstallLocation")
        .or_else(|| state("Inno Setup: App Path"))
        .map(PathBuf::from)
}

pub fn existing_version() -> Option<String> {
    state("DisplayVersion").map(|v| v.to_string_lossy().into_owned())
}

pub fn editor_settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|appdata| PathBuf::from(appdata).join("Flopr").join("editor_settings.json"))
}

pub fn has_existing_editor_settings() -> bool {
    editor_settings_path().is_some_and(|p| p.is_file())
}

fn seed_initial_editor_settings(plan: &Plan) -> io::Result<()> {
    if !plan.apply_ui_settings {
        return Ok(());
    }
    let Some(path) = editor_settings_path() else {
        return Ok(());
    };
    let projects_dir = if plan.demo {
        plan.demo_dir.display().to_string()
    } else {
        system::folder(5)
            .map(|d| d.join("FloprProjects").display().to_string())
            .unwrap_or_default()
    };
    apply_editor_settings_to_path(&path, plan, &projects_dir)
}

fn apply_editor_settings_to_path(path: &Path, plan: &Plan, projects_dir: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let language = if plan.russian { "Russian" } else { "English" };
    let theme = match plan.initial_theme {
        InitialTheme::LiquidGlass => "LiquidGlass",
        InitialTheme::Material3Expressive => "Material3Expressive",
    };
    let mut root = match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default(),
        Err(_) => serde_json::Map::new(),
    };
    if !root.contains_key("projects_dir") && !projects_dir.is_empty() {
        root.insert(
            "projects_dir".into(),
            serde_json::Value::String(projects_dir.to_owned()),
        );
    }
    root.insert(
        "ui_theme".into(),
        serde_json::Value::String(theme.to_owned()),
    );
    root.insert(
        "accent_preset".into(),
        serde_json::Value::String(plan.accent_preset.json_name().to_owned()),
    );
    root.insert(
        "ui_scale".into(),
        serde_json::json!(plan.ui_scale.clamp(0.85, 1.5)),
    );
    root.insert(
        "playful_motion".into(),
        serde_json::Value::Bool(plan.playful_motion),
    );
    root.insert(
        "language".into(),
        serde_json::Value::String(language.to_owned()),
    );
    fs::write(
        path,
        serde_json::to_vec_pretty(&serde_json::Value::Object(root)).unwrap_or_default(),
    )
}

fn same_directory(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => false,
    }
}

fn unique() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

fn regular_entry(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && meta.file_attributes() & 0x400 == 0 => Ok(true),
        Ok(_) => Err(io::Error::other(format!(
            "Existing path is not a regular file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn safe_parent(root: &Path, relative: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut at = root.to_path_buf();
    if let Some(parent) = relative.parent() {
        for component in parent.components() {
            at.push(component.as_os_str());
            match fs::symlink_metadata(&at) {
                Ok(m) if m.is_dir() && m.file_attributes() & 0x400 == 0 => {}
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "Cannot write within {}",
                        at.display()
                    )));
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&at)?;
                    created.push(at.clone());
                }
                Err(err) => return Err(err),
            }
        }
    }
    Ok(())
}

struct Change {
    target: PathBuf,
    backup: Option<PathBuf>,
    wrote: bool,
}

struct Transaction {
    stage: PathBuf,
    changes: Vec<Change>,
    directories: Vec<PathBuf>,
    committed: bool,
}

impl Transaction {
    fn new(root: &Path) -> io::Result<Self> {
        let stage = root.join(format!(".flopr-stage-{}", unique()));
        fs::create_dir(&stage)?;
        Ok(Self {
            stage,
            changes: Vec::new(),
            directories: Vec::new(),
            committed: false,
        })
    }

    fn place(&mut self, target: &Path, source: Option<&Path>, replace: bool) -> io::Result<()> {
        let existing = regular_entry(target)?;
        if existing && !replace {
            return Err(io::Error::other(format!(
                "File already exists: {}",
                target.display()
            )));
        }
        let backup = if existing {
            let backup = self.stage.join(format!("old-{}", self.changes.len()));
            fs::rename(target, &backup)
                .map_err(|error| io::Error::other(format!("{}: {error}", target.display())))?;
            Some(backup)
        } else {
            None
        };
        self.changes.push(Change {
            target: target.to_owned(),
            backup,
            wrote: false,
        });
        if let Some(source) = source {
            fs::rename(source, target)?;
            if let Some(change) = self.changes.last_mut() {
                change.wrote = true;
            }
        }
        Ok(())
    }

    fn place_demo(&mut self, target: PathBuf, source: &Path) -> io::Result<()> {
        let mut input = File::open(source)?;
        let mut output = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(output) => output,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
            Err(error) => return Err(error),
        };
        self.changes.push(Change {
            target,
            backup: None,
            wrote: true,
        });
        io::copy(&mut input, &mut output)?;
        Ok(())
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let mut preserve_backup = false;
        if !self.committed {
            for change in self.changes.iter().rev() {
                if change.wrote {
                    let _ = fs::remove_file(&change.target);
                }
                if let Some(backup) = &change.backup {
                    preserve_backup |= fs::rename(backup, &change.target).is_err();
                }
            }
            for directory in self.directories.iter().rev() {
                let _ = fs::remove_dir(directory);
            }
        }
        if !preserve_backup {
            let _ = fs::remove_dir_all(&self.stage);
        }
    }
}

fn legacy_file(path: &Path) -> bool {
    let Some(name) = path.to_str() else {
        return false;
    };
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    stem.strip_prefix("unins")
        .is_some_and(|digits| digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit()))
        && matches!(ext, "exe" | "dat" | "msg")
}

fn load_manifest(app: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let path = app.join(MANIFEST);
    if !regular_entry(&path)? {
        return Ok(BTreeSet::new());
    }
    let text = fs::read_to_string(path)?;
    Ok(text
        .lines()
        .map(PathBuf::from)
        .filter(|path| {
            bundle::group(path).is_some_and(|group| group != Group::Demo) || legacy_file(path)
        })
        .collect())
}

pub struct Outcome {
    pub warnings: Vec<String>,
    pub restarts: Vec<&'static str>,
}

pub struct ProgressEvent {
    pub fraction: f32,
    pub item: String,
    pub done_files: usize,
    pub total_files: usize,
}

pub fn install(
    executable: &Path,
    plan: &Plan,
    mut report: impl FnMut(ProgressEvent),
) -> io::Result<Outcome> {
    plan.validate()?;
    let _active = system::ActiveSetup::acquire()?;
    let old = registered_dir();
    if let Some(path) = old.as_ref().filter(|path| path.join("Flopr.exe").is_file())
        && !same_directory(path, &plan.app)
    {
        let text = plan.tr(
            "Flopr is already installed in another folder",
            "Flopr уже установлен в другую папку",
        );
        return Err(io::Error::other(format!("{text}\n{}", path.display())));
    }
    let mut bundle = Bundle::open(executable)?;
    let entries: Vec<_> = bundle
        .entries
        .iter()
        .filter(|e| plan.selected(e.group))
        .cloned()
        .collect();
    let total_files = entries.len();
    let mut work = Directory::new(&plan.app)?;
    let mut transaction = Transaction::new(&plan.app)?;
    let known_installation = old
        .as_ref()
        .is_some_and(|old| same_directory(old, &plan.app));
    let legacy = known_installation && state("FloprComponents").is_none();
    let mut owned = load_manifest(&plan.app)?;
    if legacy {
        for entry in &bundle.entries {
            if entry.group != Group::Demo && regular_entry(&plan.app.join(&entry.path))? {
                owned.insert(entry.path.clone());
            }
        }
        if let Some(uninstall) = state("UninstallString") {
            let path = PathBuf::from(uninstall.to_string_lossy().trim_matches('"'));
            if let (Some(parent), Some(file)) = (path.parent(), path.file_name())
                && same_directory(parent, &plan.app)
                && legacy_file(Path::new(file))
            {
                for ext in ["exe", "dat", "msg"] {
                    let sibling = PathBuf::from(file).with_extension(ext);
                    if regular_entry(&plan.app.join(&sibling))? {
                        owned.insert(sibling);
                    }
                }
            }
        }
    }

    let total: u64 = entries.iter().map(|file| file.size.max(1)).sum();
    let mut written = 0;
    for (index, entry) in entries.iter().enumerate() {
        let staged = transaction.stage.join(format!("file-{index}"));
        report(ProgressEvent {
            fraction: 0.88 * written as f32 / total.max(1) as f32,
            item: entry.path.to_string_lossy().into_owned(),
            done_files: index,
            total_files,
        });
        bundle.extract(entry, &staged)?;
        if entry.group == Group::Demo {
            let relative = entry
                .path
                .strip_prefix("projects")
                .map_err(io::Error::other)?;
            fs::create_dir_all(&plan.demo_dir)?;
            safe_parent(&plan.demo_dir, relative, &mut transaction.directories)?;
            transaction.place_demo(plan.demo_dir.join(relative), &staged)?;
        } else {
            safe_parent(&plan.app, &entry.path, &mut transaction.directories)?;
            transaction.place(
                &plan.app.join(&entry.path),
                Some(&staged),
                owned.contains(&entry.path) && known_installation,
            )?;
            owned.insert(entry.path.clone());
        }
        written += entry.size.max(1);
    }

    report(ProgressEvent {
        fraction: 0.90,
        item: plan
            .tr("Registering installation", "Регистрация установки")
            .to_owned(),
        done_files: total_files,
        total_files,
    });

    let uninstaller = transaction.stage.join("uninstaller");
    bundle.copy_stub(&uninstaller)?;
    transaction.place(
        &plan.app.join(UNINSTALLER),
        Some(&uninstaller),
        known_installation,
    )?;
    let archive = transaction.stage.join("manifest");
    let mut output = File::create(&archive)?;
    for path in &owned {
        writeln!(output, "{}", path.display())?;
    }
    drop(output);
    transaction.place(&plan.app.join(MANIFEST), Some(&archive), known_installation)?;

    let registry = Registry::open()?;
    register(&registry, plan)?;
    transaction.committed = true;
    work.keep = true;

    let mut outcome = Outcome {
        warnings: Vec::new(),
        restarts: Vec::new(),
    };
    update_shortcuts(&registry, plan, &mut outcome.warnings);
    if plan.add_to_path {
        match system::add_to_user_path(&plan.app) {
            Ok(added) => {
                if added {
                    let _ = registry.text("FloprPathAdded", "1");
                }
            }
            Err(err) => outcome.warnings.push(format!("PATH: {err}")),
        }
    }
    if let Err(err) = seed_initial_editor_settings(plan) {
        outcome.warnings.push(format!("Settings: {err}"));
    }
    if plan.mcp && !plan.clients.is_empty() {
        report(ProgressEvent {
            fraction: 0.94,
            item: plan
                .tr("Setting up MCP clients", "Настройка клиентов MCP")
                .to_owned(),
            done_files: total_files,
            total_files,
        });
        configure_clients(plan, &transaction.stage, &mut outcome, &mut report, total_files);
    }
    report(ProgressEvent {
        fraction: 1.0,
        item: plan
            .tr("Installation complete", "Установка завершена")
            .to_owned(),
        done_files: total_files,
        total_files,
    });
    Ok(outcome)
}

fn register(registry: &Registry, plan: &Plan) -> io::Result<()> {
    registry.text("DisplayName", "Flopr")?;
    registry.text("DisplayVersion", VERSION)?;
    registry.text("Publisher", "Flopr")?;
    registry.text("DisplayIcon", plan.app.join("Flopr.exe"))?;
    let uninstaller = plan.app.join(UNINSTALLER);
    let mut command = OsString::from("\"");
    command.push(uninstaller);
    command.push("\" /uninstall");
    registry.text("UninstallString", &command)?;
    command.push(" /verysilent");
    registry.text("QuietUninstallString", &command)?;
    registry.flag("NoModify")?;
    registry.flag("NoRepair")?;
    registry.text(
        "FloprLanguage",
        if plan.russian { "russian" } else { "english" },
    )?;
    registry.text("FloprDemoDir", &plan.demo_dir)?;
    registry.text("FloprConfig", &plan.config)?;
    registry.text("FloprSkills", &plan.skills)?;
    let components = [
        ("editor", true),
        ("player", plan.player),
        ("demo", plan.demo),
        ("mcp", plan.mcp),
    ];
    let selection: Vec<_> = components
        .into_iter()
        .filter_map(|(c, on)| on.then_some(c))
        .collect();
    registry.text("FloprComponents", selection.join(","))?;
    let mut tasks: Vec<_> = [
        ("startmenu", plan.start),
        ("desktop", plan.desktop),
        ("addpath", plan.add_to_path),
    ]
    .into_iter()
    .filter_map(|(name, on)| on.then_some(name))
    .collect();
    if plan.mcp {
        tasks.extend(plan.clients.iter().map(|index| CLIENTS[*index].0));
    }
    registry.text("FloprTasks", tasks.join(","))?;
    registry.text("InstallLocation", &plan.app)
}

fn shortcuts() -> [(io::Result<PathBuf>, &'static str); 2] {
    [
        (
            system::folder(2).map(|p| p.join("Flopr/Flopr.lnk")),
            "FloprStartLink",
        ),
        (
            system::folder(16).map(|p| p.join("Flopr.lnk")),
            "FloprDesktopLink",
        ),
    ]
}

fn update_shortcuts(registry: &Registry, plan: &Plan, warnings: &mut Vec<String>) {
    for ((result, name), selected) in shortcuts().into_iter().zip([plan.start, plan.desktop]) {
        let result = result.and_then(|path| {
            let owned = state(name).is_some_and(|value| value == path.as_os_str());
            if selected && (!path.exists() || owned) {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                system::shortcut(&path, &plan.app.join("Flopr.exe"), &plan.app)?;
                registry.text(name, path)
            } else if !selected && owned {
                if regular_entry(&path)? {
                    fs::remove_file(&path)?;
                }
                registry.text(name, "")
            } else {
                Ok(())
            }
        });
        if let Err(error) = result {
            warnings.push(error.to_string());
        }
    }
}

fn configure_clients(
    plan: &Plan,
    work: &Path,
    outcome: &mut Outcome,
    report: &mut impl FnMut(ProgressEvent),
    total_files: usize,
) {
    for &index in &plan.clients {
        let (key, label, _) = CLIENTS[index];
        report(ProgressEvent {
            fraction: 0.96,
            item: label.to_owned(),
            done_files: total_files,
            total_files,
        });
        let id = match key {
            "opencode_v1" => "opencode-v1",
            "customclient" => "custom",
            name => name,
        };
        let file = work.join(format!("client-{index}"));
        let mut command = Command::new(plan.app.join("flopr_setup.exe"));
        command
            .arg(&file)
            .arg(id)
            .arg(&plan.app)
            .creation_flags(0x0800_0000);
        if id == "custom" {
            command.arg(&plan.config).arg(&plan.skills);
        }
        let status = command.status();
        let note = fs::read_to_string(file).unwrap_or_default();
        match status {
            Ok(status) if status.success() && note == "restart" => outcome.restarts.push(label),
            Ok(status) if status.success() => {}
            Ok(status) => outcome.warnings.push(format!(
                "{label}: {}",
                if note.is_empty() {
                    status.to_string()
                } else {
                    note
                }
            )),
            Err(error) => outcome.warnings.push(format!("{label}: {error}")),
        }
    }
}

pub fn uninstall(path: &Path) -> io::Result<()> {
    let _active = system::ActiveSetup::acquire()?;
    if !registered_dir()
        .as_ref()
        .is_some_and(|old| same_directory(old, path))
        || !regular_entry(&path.join(MANIFEST))?
    {
        return Err(io::Error::other("Flopr installation could not be verified"));
    }

    let files = load_manifest(path)?;
    let mut transaction = Transaction::new(path)?;
    let mut directories = BTreeSet::new();
    for file in files
        .iter()
        .map(PathBuf::as_path)
        .chain([Path::new(MANIFEST), Path::new(UNINSTALLER)])
    {
        safe_parent(path, file, &mut transaction.directories)?;
        transaction.place(&path.join(file), None, true)?;
        let mut parent = file.parent().filter(|path| !path.as_os_str().is_empty());
        while let Some(directory) = parent {
            directories.insert(path.join(directory));
            parent = directory.parent().filter(|p| !p.as_os_str().is_empty());
        }
    }

    let owned_shortcuts: Vec<_> = shortcuts()
        .into_iter()
        .filter_map(|(path, name)| {
            let path = path.ok()?;
            state(name)
                .filter(|value| value == path.as_os_str())
                .map(|_| path)
        })
        .collect();
    if state("FloprPathAdded").is_some() {
        let _ = system::remove_from_user_path(path);
    }
    Registry::remove()?;
    transaction.committed = true;
    drop(transaction);
    for link in owned_shortcuts {
        if regular_entry(&link).is_ok_and(|found| found) {
            let _ = fs::remove_file(link);
        }
    }
    for directory in directories.iter().rev() {
        let _ = fs::remove_dir(directory);
    }
    let _ = fs::remove_dir(path);
    Ok(())
}

pub fn remove_from_temporary(exe: &Path, path: &Path, silent: bool) -> io::Result<()> {
    let temp = std::env::temp_dir().join(format!("Flopr-uninstall-{}.exe", unique()));
    fs::copy(exe, &temp)?;
    let mut args = OsString::from("/REMOVEFROM=");
    args.push(path);
    let mut command = Command::new(&temp);
    command
        .arg(args)
        .arg(format!("/PARENT={}", std::process::id()));
    if silent {
        command.arg("/VERYSILENT");
    }
    command.spawn()?;
    Ok(())
}

struct Directory {
    path: PathBuf,
    keep: bool,
}

impl Directory {
    fn new(path: &Path) -> io::Result<Self> {
        let existed = path.exists();
        fs::create_dir_all(path)?;
        Ok(Self {
            path: path.to_owned(),
            keep: existed,
        })
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_arguments_override_components_tasks_and_language() {
        let args: Vec<OsString> = [
            "/LANG=english",
            r"/DIR=D:\Apps\Flopr",
            "/TYPE=compact",
            "/TASKS=desktop,addpath,codex,antigravity",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let plan = Plan::from_args(&args).unwrap();
        assert!(!plan.russian);
        assert_eq!(plan.app, PathBuf::from(r"D:\Apps\Flopr"));
        assert!(plan.player);
        assert!(!plan.demo);
        assert!(!plan.mcp);
        assert!(plan.desktop);
        assert!(plan.add_to_path);
        assert!(plan.clients.contains(&0));
        assert!(plan.clients.contains(&2));
    }

    #[test]
    fn custom_client_validation_requires_absolute_paths() {
        let args = [OsString::from("/LANG=en")];
        let mut plan = Plan::from_args(&args).unwrap();
        plan.mcp = true;
        plan.clients.insert(5);
        plan.config = PathBuf::from("relative.json");
        plan.skills = PathBuf::from(r"C:\Skills");
        assert!(plan.validate().is_err());

        plan.config = PathBuf::from(r"C:\Config\mcp.json");
        assert!(plan.validate().is_ok());
    }

    #[test]
    fn settings_merge_preserves_existing_projects_and_keys() {
        let dir = std::env::temp_dir().join(format!("flopr_inst_settings_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("editor_settings.json");
        fs::write(
            &file,
            r#"{"recent_projects":[{"name":"MyGame","path":"C:/Games/MyGame"}],"projects_dir":"D:/Projects","default_snap":true}"#,
        )
        .unwrap();

        let mut plan = Plan::from_args(&[OsString::from("/LANG=ru")]).unwrap();
        plan.apply_ui_settings = true;
        plan.initial_theme = InitialTheme::Material3Expressive;
        plan.accent_preset = AccentPreset::IndigoPulse;
        plan.ui_scale = 1.1;
        plan.playful_motion = false;
        apply_editor_settings_to_path(&file, &plan, "C:/Fallback").unwrap();

        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["recent_projects"][0]["name"], "MyGame");
        assert_eq!(saved["projects_dir"], "D:/Projects");
        assert_eq!(saved["default_snap"], true);
        assert_eq!(saved["ui_theme"], "Material3Expressive");
        assert_eq!(saved["accent_preset"], "IndigoPulse");
        assert_eq!(saved["playful_motion"], false);
        assert_eq!(saved["language"], "Russian");

        let _ = fs::remove_dir_all(&dir);
    }
}
