use flopr_core::{ProjectConfig, ViewMode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use crate::locale::Language;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct DiscoveredProject {
    pub name: String,
    pub path: PathBuf,
    pub view_mode: ViewMode,
    pub is_recent: bool,
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_snap_size() -> f32 {
    16.0
}

fn default_custom_accent() -> [u8; 3] {
    [78, 205, 196]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExperienceMode {
    VibeCoder,
    #[default]
    Standard,
    Expert,
}

impl ExperienceMode {
    pub const ALL: [Self; 3] = [Self::VibeCoder, Self::Standard, Self::Expert];

    pub fn label(self) -> &'static str {
        match self {
            Self::VibeCoder => "Vibe Coder",
            Self::Standard => "Standard",
            Self::Expert => "Expert",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::VibeCoder => "Focused viewport, essential controls & AI-first workflow",
            Self::Standard => "Balanced indie workspace with collapsible advanced settings",
            Self::Expert => "Full IDE with all technical panels and low-level parameters",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiThemeStyle {
    #[default]
    Material3Expressive,
    LiquidGlass,
    ProStudio,
}

impl UiThemeStyle {
    pub const ALL: [Self; 3] = [
        Self::Material3Expressive,
        Self::LiquidGlass,
        Self::ProStudio,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Material3Expressive => "Material 3 Expressive",
            Self::LiquidGlass => "Liquid Glass",
            Self::ProStudio => "Pro Studio",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Material3Expressive => "Tonal surfaces, containment groups & spring morphing",
            Self::LiquidGlass => "Solid content layers with refractive floating navigation",
            Self::ProStudio => "Neutral precision dark ladder with crisp hairline borders",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AccentPreset {
    #[default]
    MineralTeal,
    IndigoPulse,
    CobaltSky,
    CoralBloom,
    AmberSpark,
    LimeMint,
    Custom,
}

impl AccentPreset {
    pub const PRESETS: [Self; 6] = [
        Self::MineralTeal,
        Self::IndigoPulse,
        Self::CobaltSky,
        Self::CoralBloom,
        Self::AmberSpark,
        Self::LimeMint,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MineralTeal => "Mineral Teal",
            Self::IndigoPulse => "Indigo Pulse",
            Self::CobaltSky => "Cobalt Sky",
            Self::CoralBloom => "Coral Bloom",
            Self::AmberSpark => "Amber Spark",
            Self::LimeMint => "Lime Mint",
            Self::Custom => "Custom",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::MineralTeal => [78, 205, 196],
            Self::IndigoPulse => [138, 124, 255],
            Self::CobaltSky => [88, 166, 255],
            Self::CoralBloom => [244, 114, 146],
            Self::AmberSpark => [245, 184, 78],
            Self::LimeMint => [132, 222, 118],
            Self::Custom => [78, 205, 196],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorSettings {
    #[serde(default)]
    pub recent_projects: Vec<RecentProject>,
    #[serde(default = "default_projects_dir_str")]
    pub projects_dir: String,
    #[serde(default = "default_exports_dir_str")]
    pub exports_dir: String,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,
    #[serde(default)]
    pub auto_save_on_play: bool,
    #[serde(default = "default_true")]
    pub default_show_grid: bool,
    #[serde(default = "default_true")]
    pub default_show_colliders: bool,
    #[serde(default)]
    pub default_snap: bool,
    #[serde(default = "default_snap_size")]
    pub default_snap_size: f32,
    #[serde(default = "default_true")]
    pub startup_animation: bool,
    #[serde(default = "default_true")]
    pub mcp_notifications: bool,
    #[serde(default)]
    pub ui_theme: UiThemeStyle,
    #[serde(default)]
    pub experience_mode: ExperienceMode,
    #[serde(default)]
    pub accent_preset: AccentPreset,
    #[serde(default = "default_custom_accent")]
    pub custom_accent: [u8; 3],
    #[serde(default = "default_true")]
    pub playful_motion: bool,
    #[serde(default)]
    pub language: Language,
    #[cfg(windows)]
    #[serde(default = "default_true")]
    pub check_updates: bool,
    #[serde(skip)]
    removed_recents: BTreeSet<String>,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            recent_projects: Vec::new(),
            projects_dir: default_projects_dir_str(),
            exports_dir: default_exports_dir_str(),
            ui_scale: 1.0,
            auto_save_on_play: false,
            default_show_grid: true,
            default_show_colliders: true,
            default_snap: false,
            default_snap_size: 16.0,
            startup_animation: true,
            mcp_notifications: true,
            ui_theme: UiThemeStyle::Material3Expressive,
            experience_mode: ExperienceMode::Standard,
            accent_preset: AccentPreset::MineralTeal,
            custom_accent: default_custom_accent(),
            playful_motion: true,
            language: Language::default(),
            #[cfg(windows)]
            check_updates: true,
            removed_recents: BTreeSet::new(),
        }
    }
}

impl EditorSettings {
    pub fn resolved_accent(&self) -> [u8; 3] {
        match self.accent_preset {
            AccentPreset::Custom => self.custom_accent,
            preset => preset.rgb(),
        }
    }
}

pub fn default_projects_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("projects");
            if sibling.is_dir() {
                return sibling;
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let local = cwd.join("projects");
        if local.is_dir() {
            return local;
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join("Documents").join("FloprProjects");
    }
    PathBuf::from("projects")
}

fn default_projects_dir_str() -> String {
    default_projects_dir().display().to_string()
}

pub fn default_exports_dir() -> PathBuf {
    if let Ok(val) = std::env::var("FLOPR_EXPORT_DIR") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join("Documents").join("FloprExports");
    }
    PathBuf::from("exports")
}

fn default_exports_dir_str() -> String {
    default_exports_dir().display().to_string()
}

impl EditorSettings {
    pub fn settings_path() -> PathBuf {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("Flopr")
                .join("editor_settings.json");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("flopr")
                .join("editor_settings.json");
        }
        PathBuf::from(".flopr_editor_settings.json")
    }

    pub fn preview_cache_dir() -> PathBuf {
        Self::settings_path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("cache")
            .join("project_previews")
    }

    fn legacy_settings_path() -> Option<PathBuf> {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(
                PathBuf::from(appdata)
                    .join("FloprEngine")
                    .join("editor_settings.json"),
            );
        }
        if let Some(home) = std::env::var_os("HOME") {
            return Some(
                PathBuf::from(home)
                    .join(".config")
                    .join("flopr_engine")
                    .join("editor_settings.json"),
            );
        }
        None
    }

    pub fn load() -> Self {
        let path = Self::settings_path();
        let raw = fs::read_to_string(&path).or_else(|_| {
            Self::legacy_settings_path()
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
                .and_then(fs::read_to_string)
        });
        if let Ok(raw) = raw {
            if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                parsed.ui_scale = parsed.ui_scale.clamp(0.85, 1.5);
                parsed.default_snap_size = parsed.default_snap_size.clamp(1.0, 256.0);
                if parsed.projects_dir.trim().is_empty() {
                    parsed.projects_dir = default_projects_dir_str();
                }
                if parsed.exports_dir.trim().is_empty() {
                    parsed.exports_dir = default_exports_dir_str();
                }
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        self.save_to_path(&Self::settings_path());
    }

    pub(crate) fn save_to_path(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let disk_recents = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .map(|s| s.recent_projects)
            .unwrap_or_default();
        let mut to_write = self.clone();
        to_write.recent_projects =
            merge_recent_projects(&self.recent_projects, &disk_recents, &self.removed_recents, 12);
        let Ok(encoded) = serde_json::to_string_pretty(&to_write) else {
            return;
        };
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!("editor_settings.{}.tmp", std::process::id()));
        if fs::write(&tmp, encoded).is_err() {
            return;
        }
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }

    pub fn record_recent(&mut self, name: String, path: &Path) {
        let norm = normalize_path(path);
        let key = path_dedup_key(&norm);
        self.removed_recents.remove(&key);
        self.recent_projects
            .retain(|r| path_dedup_key(Path::new(&r.path)) != key);
        self.recent_projects.insert(
            0,
            RecentProject {
                name,
                path: norm.display().to_string(),
            },
        );
        if self.recent_projects.len() > 12 {
            self.recent_projects.truncate(12);
        }
        self.save();
    }

    pub fn rename_recent(&mut self, path: &Path, name: &str) {
        let key = path_dedup_key(path);
        if let Some(project) = self
            .recent_projects
            .iter_mut()
            .find(|project| path_dedup_key(Path::new(&project.path)) == key)
        {
            project.name = name.to_owned();
            self.save();
        }
    }

    pub fn remove_recent(&mut self, path: &str) {
        let key = path_dedup_key(Path::new(path));
        self.removed_recents.insert(key.clone());
        self.recent_projects
            .retain(|r| path_dedup_key(Path::new(&r.path)) != key);
        self.save();
    }

    pub fn discover_projects(&self) -> Vec<DiscoveredProject> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();

        for recent in &self.recent_projects {
            let p = PathBuf::from(&recent.path);
            if let Some(proj) = read_project_entry(&p, true) {
                let k = path_dedup_key(&proj.path);
                if seen.insert(k) {
                    out.push(proj);
                }
            }
        }

        let mut scan_roots = Vec::new();
        if !self.projects_dir.trim().is_empty() {
            scan_roots.push(PathBuf::from(self.projects_dir.trim()));
        }
        if let Ok(cwd) = std::env::current_dir() {
            scan_roots.push(cwd.join("projects"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                scan_roots.push(dir.join("projects"));
            }
        }

        for root in scan_roots {
            if let Ok(entries) = fs::read_dir(&root) {
                let mut dirs: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                dirs.sort();
                for dir in dirs {
                    if let Some(proj) = read_project_entry(&dir, false) {
                        let k = path_dedup_key(&proj.path);
                        if seen.insert(k) {
                            out.push(proj);
                        }
                    }
                }
            }
        }

        out
    }
}

fn merge_recent_projects(
    caller: &[RecentProject],
    disk: &[RecentProject],
    removed: &BTreeSet<String>,
    max_len: usize,
) -> Vec<RecentProject> {
    let mut out = Vec::with_capacity(caller.len().saturating_add(disk.len()));
    let mut seen = BTreeSet::new();
    for item in caller {
        let key = path_dedup_key(Path::new(&item.path));
        if seen.insert(key) {
            out.push(item.clone());
        }
    }
    for item in disk {
        let key = path_dedup_key(Path::new(&item.path));
        if !removed.contains(&key) && seen.insert(key) {
            out.push(item.clone());
        }
    }
    if out.len() > max_len {
        out.truncate(max_len);
    }
    out
}

fn read_project_entry(dir: &Path, is_recent: bool) -> Option<DiscoveredProject> {
    let manifest = dir.join("project.ron");
    let raw = fs::read_to_string(&manifest).ok()?;
    let cfg: ProjectConfig = ron::from_str(&raw).ok()?;
    Some(DiscoveredProject {
        name: cfg.name,
        path: normalize_path(dir),
        view_mode: cfg.default_view,
        is_recent,
    })
}

pub fn normalize_path(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        let s = canon.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
        return canon;
    }
    path.to_path_buf()
}

pub(crate) fn path_dedup_key(path: &Path) -> String {
    let norm = normalize_path(path);
    let s = norm.to_string_lossy().replace('\\', "/");
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

pub fn pick_folder_dialog(initial_dir: Option<&str>) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = initial_dir.filter(|s| !s.trim().is_empty()) {
        let p = Path::new(dir);
        if p.exists() {
            dlg = dlg.set_directory(p);
        }
    }
    dlg.pick_folder()
}

pub fn pick_files_dialog(title: &str, filter: &str, initial_dir: Option<&str>) -> Vec<PathBuf> {
    let mut dlg = rfd::FileDialog::new().set_title(title);
    if let Some(dir) = initial_dir.filter(|s| !s.trim().is_empty()) {
        let p = Path::new(dir);
        if p.exists() {
            dlg = dlg.set_directory(p);
        }
    }
    let parts: Vec<&str> = filter.split('|').collect();
    for pair in parts.chunks_exact(2) {
        let label = pair[0].trim();
        let exts: Vec<&str> = pair[1]
            .split(';')
            .map(str::trim)
            .filter_map(|p| p.strip_prefix("*."))
            .filter(|ext| !ext.is_empty() && *ext != "*")
            .collect();
        if !label.is_empty() && !exts.is_empty() {
            dlg = dlg.add_filter(label, &exts);
        }
    }
    dlg.pick_files().unwrap_or_default()
}

pub fn save_file_dialog(
    default_dir: &Path,
    default_name: &str,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new().set_file_name(default_name);
    if default_dir.is_dir() {
        dlg = dlg.set_directory(default_dir);
    }
    if !filter_name.is_empty() && !extensions.is_empty() {
        dlg = dlg.add_filter(filter_name, extensions);
    }
    dlg.save_file()
}

pub fn pick_file_dialog(
    default_dir: &Path,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if default_dir.is_dir() {
        dlg = dlg.set_directory(default_dir);
    }
    if !filter_name.is_empty() && !extensions.is_empty() {
        dlg = dlg.add_filter(filter_name, extensions);
    }
    dlg.pick_file()
}

pub fn open_in_file_manager(path: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_settings_round_trip_and_recent_dedup() {
        let mut settings = EditorSettings::default();
        settings.ui_scale = 1.15;
        settings.auto_save_on_play = true;
        settings.recent_projects.push(RecentProject {
            name: String::from("Alpha"),
            path: String::from("C:/Games/Alpha"),
        });
        settings.recent_projects.push(RecentProject {
            name: String::from("Beta"),
            path: String::from("C:/Games/Beta"),
        });
        let encoded = serde_json::to_string(&settings).unwrap();
        let decoded: EditorSettings = serde_json::from_str(&encoded).unwrap();
        assert!((decoded.ui_scale - 1.15).abs() < 0.001);
        assert!(decoded.auto_save_on_play);
        assert_eq!(decoded.recent_projects.len(), 2);

        let key_a = path_dedup_key(Path::new(r"C:\Games\Alpha"));
        let key_b = path_dedup_key(Path::new("C:/Games/Alpha"));
        assert_eq!(key_a, key_b);

        let legacy: EditorSettings = serde_json::from_str("{}").unwrap();
        assert!(legacy.mcp_notifications);
        assert_eq!(legacy.ui_theme, UiThemeStyle::Material3Expressive);
        assert_eq!(legacy.experience_mode, ExperienceMode::Standard);
        assert_eq!(legacy.accent_preset, AccentPreset::MineralTeal);
        assert!(legacy.playful_motion);
        assert_eq!(legacy.resolved_accent(), [78, 205, 196]);
    }

    #[test]
    fn experience_mode_and_pro_studio_round_trip() {
        let mut settings = EditorSettings::default();
        settings.ui_theme = UiThemeStyle::ProStudio;
        settings.experience_mode = ExperienceMode::VibeCoder;
        let encoded = serde_json::to_string(&settings).unwrap();
        let decoded: EditorSettings = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.ui_theme, UiThemeStyle::ProStudio);
        assert_eq!(decoded.experience_mode, ExperienceMode::VibeCoder);

        settings.experience_mode = ExperienceMode::Expert;
        let encoded_expert = serde_json::to_string(&settings).unwrap();
        let decoded_expert: EditorSettings = serde_json::from_str(&encoded_expert).unwrap();
        assert_eq!(decoded_expert.experience_mode, ExperienceMode::Expert);

        let legacy_no_mode = r#"{"ui_theme":"LiquidGlass","ui_scale":1.1}"#;
        let parsed: EditorSettings = serde_json::from_str(legacy_no_mode).unwrap();
        assert_eq!(parsed.ui_theme, UiThemeStyle::LiquidGlass);
        assert_eq!(parsed.experience_mode, ExperienceMode::Standard);
    }

    #[test]
    fn atomic_save_merges_concurrent_recents_and_honors_removals() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_editor_cfg_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("editor_settings.json");

        let mut win_a = EditorSettings::default();
        win_a.recent_projects.push(RecentProject {
            name: String::from("Alpha"),
            path: String::from("C:/Games/Alpha"),
        });
        win_a.recent_projects.push(RecentProject {
            name: String::from("OldRemoved"),
            path: String::from("C:/Games/OldRemoved"),
        });
        win_a.save_to_path(&path);

        let mut win_b = EditorSettings::default();
        win_b.recent_projects.push(RecentProject {
            name: String::from("Beta"),
            path: String::from("C:/Games/Beta"),
        });
        win_b.removed_recents.insert(path_dedup_key(Path::new("C:/Games/OldRemoved")));
        win_b.save_to_path(&path);

        let loaded: EditorSettings =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let names: Vec<&str> = loaded.recent_projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Beta", "Alpha"]);
        assert!(!dir.join(format!("editor_settings.{}.tmp", std::process::id())).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
