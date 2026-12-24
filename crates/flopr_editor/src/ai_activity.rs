use crate::locale::tr;
use crate::config::path_dedup_key;
use crate::icon::{Icon, icon_button};
use crate::theme::{
    self, draw_primary_button, draw_tonal_button, draw_wavy_progress, heading, modal_card_frame,
    paint_glass_sheen, spring_scalar, trigger_sparkle_burst, with_alpha,
};
use crate::{ACCENT, DANGER, MUTED, PRIMARY, SELECTED, SUCCESS, TEXT};
use egui::{Color32, RichText, Vec2};
use flopr_core::EngineWorld;
use flopr_mcp::IpcResponse;
use flopr_mcp::activity::{
    McpActionCategory, McpActivityEntry, McpSessionSnapshot, build_activity_entry,
    default_sessions_dir, now_epoch_ms, read_sessions,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const OFFER_RECENT_WINDOW_MS: u64 = 5 * 60 * 1000;
const SESSION_POLL_WINDOW_MS: u64 = 30 * 60 * 1000;
const POLL_INTERVAL: Duration = Duration::from_millis(300);
const MAX_LIVE_ENTRIES: usize = 120;
const VIEWPORT_PILL_RECENT_MS: u64 = 8_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiOfferSource {
    LiveIpc,
    ExternalSession,
}

impl AiOfferSource {
    pub fn badge_label(self) -> &'static str {
        match self {
            Self::LiveIpc => "MCP · Live",
            Self::ExternalSession => "MCP · Headless",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiProjectOffer {
    pub session_id: String,
    pub project_root: PathBuf,
    pub project_key: String,
    pub project_name: String,
    pub created: bool,
    pub source: AiOfferSource,
    pub is_busy: bool,
    pub latest_summary: String,
    pub updated_at_ms: u64,
    pub total_actions: u64,
}

#[derive(Debug, Clone)]
pub enum AiOfferAction {
    None,
    OpenProject {
        path: PathBuf,
        source: AiOfferSource,
    },
    OpenInNewWindow {
        path: PathBuf,
    },
    AddToRecentOnly {
        path: PathBuf,
        name: String,
    },
    Dismiss,
}

#[derive(Debug, Clone)]
pub struct AiSessionSummary {
    pub session_id: String,
    pub project_root: PathBuf,
    pub project_key: String,
    pub project_name: String,
    pub active_tool: Option<String>,
    pub is_busy: bool,
    pub total_actions: u64,
    pub updated_at_ms: u64,
    pub source: AiOfferSource,
}

#[derive(Debug, Clone, Default)]
pub struct AiPanelOutcome {
    pub reload_requested: bool,
    pub open_in_new_window: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternalSyncAction {
    ReloadScene,
    ReloadScripts,
    ReloadProjectConfig,
    InvalidateTexture(String),
    ClearAudioCache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiCategoryFilter {
    All,
    Edits,
    Simulation,
    Inspect,
    Errors,
}

#[derive(Debug, Clone)]
pub struct DisplayActivityItem {
    pub source: AiOfferSource,
    pub entry: McpActivityEntry,
}

#[derive(Debug, Clone)]
pub struct StatusSummary {
    pub text: String,
    pub tooltip: String,
    pub active: bool,
    pub busy: bool,
    pub has_error: bool,
}

struct LiveSessionState {
    session_id: String,
    project_root: Option<PathBuf>,
    project_name: Option<String>,
    scene_name: Option<String>,
    project_created: bool,
    updated_at_ms: u64,
    total_actions: u64,
    next_seq: u64,
    entries: Vec<McpActivityEntry>,
}

impl Default for LiveSessionState {
    fn default() -> Self {
        Self {
            session_id: format!("live_{}", std::process::id()),
            project_root: None,
            project_name: None,
            scene_name: None,
            project_created: false,
            updated_at_ms: 0,
            total_actions: 0,
            next_seq: 1,
            entries: Vec::new(),
        }
    }
}

pub struct AiActivityState {
    sessions_dir: PathBuf,
    live: LiveSessionState,
    external_sessions: Vec<McpSessionSnapshot>,
    file_fingerprints: HashMap<PathBuf, (u64, SystemTime)>,
    last_poll: Instant,
    dismissed_offers: HashSet<(String, String)>,
    add_recent_toast: Option<(PathBuf, String)>,
    last_synced_seq: HashMap<String, u64>,
    pub pending_external_reload: bool,
    pub filter: AiCategoryFilter,
    pub search: String,
    pub current_project_only: bool,
    cleared_before_ms: u64,
}

impl Default for AiActivityState {
    fn default() -> Self {
        Self::new_in_dir(default_sessions_dir())
    }
}

impl AiActivityState {
    pub fn new_in_dir(sessions_dir: PathBuf) -> Self {
        Self {
            sessions_dir,
            live: LiveSessionState::default(),
            external_sessions: Vec::new(),
            file_fingerprints: HashMap::new(),
            last_poll: Instant::now() - POLL_INTERVAL,
            dismissed_offers: HashSet::new(),
            add_recent_toast: None,
            last_synced_seq: HashMap::new(),
            pending_external_reload: false,
            filter: AiCategoryFilter::All,
            search: String::new(),
            current_project_only: false,
            cleared_before_ms: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_live_tool(
        &mut self,
        tool: &str,
        args: &Value,
        resp: &IpcResponse,
        duration_ms: u64,
        project_root: Option<&Path>,
        project_name: Option<&str>,
        scene_name: Option<&str>,
    ) {
        let now = now_epoch_ms();
        let next_root = project_root.map(Path::to_path_buf);
        if tool == "create_project" && resp.ok {
            self.live.project_created = true;
        } else if tool == "open_project" && resp.ok {
            let changed = match (&self.live.project_root, &next_root) {
                (Some(prev), Some(curr)) => path_dedup_key(prev) != path_dedup_key(curr),
                (None, Some(_)) => true,
                _ => false,
            };
            if changed {
                self.live.project_created = false;
            }
        }

        if let Some(root) = next_root {
            self.live.project_root = Some(root);
        }
        if let Some(name) = project_name {
            self.live.project_name = Some(name.to_string());
        }
        if let Some(scene) = scene_name {
            self.live.scene_name = Some(scene.to_string());
        }

        self.live.updated_at_ms = now;
        self.live.total_actions = self.live.total_actions.saturating_add(1);

        let entry = build_activity_entry(
            self.live.next_seq,
            now,
            tool,
            args,
            resp,
            duration_ms,
            self.live
                .project_root
                .as_ref()
                .map(|p| p.display().to_string()),
            self.live.project_name.clone(),
            self.live.scene_name.clone(),
        );
        self.live.next_seq = self.live.next_seq.saturating_add(1);
        self.live.entries.push(entry);
        if self.live.entries.len() > MAX_LIVE_ENTRIES {
            let excess = self.live.entries.len() - MAX_LIVE_ENTRIES;
            self.live.entries.drain(0..excess);
        }
    }

    pub fn queue_add_recent_toast(&mut self, path: PathBuf, name: String) {
        self.add_recent_toast = Some((path, name));
    }

    pub fn mark_project_opened(&mut self, path: &Path) {
        let key = path_dedup_key(path);
        if let Some((toast_path, _)) = &self.add_recent_toast
            && path_dedup_key(toast_path) == key
        {
            self.add_recent_toast = None;
        }
        self.pending_external_reload = false;
        self.refresh_external_sessions(true);
        for session in &self.external_sessions {
            let Some(root) = session.project_root.as_deref() else {
                continue;
            };
            if path_dedup_key(Path::new(root)) == key
                && let Some(last) = session.recent_actions.last()
            {
                self.last_synced_seq
                    .insert(session.session_id.clone(), last.seq);
            }
        }
    }

    pub fn dismiss_offer(&mut self, session_id: &str, project_key: &str) {
        self.dismissed_offers
            .insert((session_id.to_string(), project_key.to_string()));
    }

    pub fn dismiss_add_recent_toast(&mut self) {
        self.add_recent_toast = None;
    }

    pub fn clear_entries(&mut self) {
        self.cleared_before_ms = now_epoch_ms();
        self.live.entries.clear();
    }

    pub fn poll_external_sessions(
        &mut self,
        open_project_root: Option<&Path>,
        editor_open: bool,
        force: bool,
    ) -> Vec<ExternalSyncAction> {
        self.refresh_external_sessions(force);
        if !editor_open {
            return Vec::new();
        }
        let Some(open_root) = open_project_root else {
            return Vec::new();
        };
        let open_key = path_dedup_key(open_root);
        let mut reload_scene = false;
        let mut reload_scripts = false;
        let mut reload_config = false;
        let mut clear_audio = false;
        let mut textures = Vec::new();

        for session in &self.external_sessions {
            let Some(root) = session.project_root.as_deref() else {
                continue;
            };
            if path_dedup_key(Path::new(root)) != open_key {
                continue;
            }
            let last_seq = self
                .last_synced_seq
                .entry(session.session_id.clone())
                .or_insert(0);
            for entry in &session.recent_actions {
                if entry.seq <= *last_seq {
                    continue;
                }
                *last_seq = entry.seq;
                if !entry.ok {
                    continue;
                }
                match entry.tool.as_str() {
                    "save_scene" | "load_scene" => reload_scene = true,
                    "write_script" => reload_scripts = true,
                    "set_project_settings" => reload_config = true,
                    "generate_pixel_sprite" | "generate_art" => {
                        if let Some(rel) = &entry.mutated_asset_path
                            && !textures.contains(rel)
                        {
                            textures.push(rel.clone());
                        }
                    }
                    "generate_sfx" | "generate_music" => clear_audio = true,
                    _ => {}
                }
            }
        }

        let mut actions = Vec::new();
        if reload_config {
            actions.push(ExternalSyncAction::ReloadProjectConfig);
        }
        if reload_scripts {
            actions.push(ExternalSyncAction::ReloadScripts);
        }
        for rel in textures {
            actions.push(ExternalSyncAction::InvalidateTexture(rel));
        }
        if clear_audio {
            actions.push(ExternalSyncAction::ClearAudioCache);
        }
        if reload_scene {
            actions.push(ExternalSyncAction::ReloadScene);
        }
        actions
    }

    fn refresh_external_sessions(&mut self, force: bool) {
        if !force && self.last_poll.elapsed() < POLL_INTERVAL {
            return;
        }
        self.last_poll = Instant::now();

        let Ok(dir_entries) = fs::read_dir(&self.sessions_dir) else {
            if !self.external_sessions.is_empty() {
                self.external_sessions.clear();
                self.file_fingerprints.clear();
            }
            return;
        };

        let mut current = HashMap::new();
        for entry in dir_entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !name.starts_with("session_") || !name.ends_with(".json") {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && let Ok(modified) = meta.modified()
            {
                current.insert(path, (meta.len(), modified));
            }
        }

        if current == self.file_fingerprints {
            return;
        }
        self.file_fingerprints = current;
        let own_pid = std::process::id();
        self.external_sessions = read_sessions(&self.sessions_dir, SESSION_POLL_WINDOW_MS)
            .into_iter()
            .filter(|s| s.pid != own_pid)
            .collect();
    }

    pub fn active_sessions(&self) -> Vec<AiSessionSummary> {
        let now = now_epoch_ms();
        let mut sessions = Vec::new();
        for session in &self.external_sessions {
            let recent =
                session.active || now.saturating_sub(session.updated_at_ms) <= OFFER_RECENT_WINDOW_MS;
            if !recent {
                continue;
            }
            let Some(root_str) = session.project_root.as_deref() else {
                continue;
            };
            let root = PathBuf::from(root_str);
            let key = path_dedup_key(&root);
            let project_name = resolve_project_name(&root, session.project_name.as_deref());
            let active_tool = session
                .busy_tool
                .clone()
                .or_else(|| session.recent_actions.last().map(|e| e.tool.clone()));
            sessions.push(AiSessionSummary {
                session_id: session.session_id.clone(),
                project_root: root,
                project_key: key,
                project_name,
                active_tool,
                is_busy: session.busy_tool.is_some(),
                total_actions: session.total_actions,
                updated_at_ms: session.updated_at_ms,
                source: AiOfferSource::ExternalSession,
            });
        }
        if self.live.total_actions > 0
            && now.saturating_sub(self.live.updated_at_ms) <= OFFER_RECENT_WINDOW_MS
            && let Some(root) = self.live.project_root.as_ref()
        {
            let key = path_dedup_key(root);
            let project_name = resolve_project_name(root, self.live.project_name.as_deref());
            let active_tool = self.live.entries.last().map(|e| e.tool.clone());
            sessions.push(AiSessionSummary {
                session_id: self.live.session_id.clone(),
                project_root: root.clone(),
                project_key: key,
                project_name,
                active_tool,
                is_busy: false,
                total_actions: self.live.total_actions,
                updated_at_ms: self.live.updated_at_ms,
                source: AiOfferSource::LiveIpc,
            });
        }
        sessions.sort_by(|a, b| {
            b.is_busy
                .cmp(&a.is_busy)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
        });
        sessions
    }

    pub fn current_offer(
        &self,
        open_project: Option<&Path>,
        editor_open: bool,
        notifications_enabled: bool,
    ) -> Option<AiProjectOffer> {
        if !notifications_enabled {
            return None;
        }
        let now = now_epoch_ms();
        let open_key = if editor_open {
            open_project.map(path_dedup_key)
        } else {
            None
        };

        let mut candidates: Vec<AiProjectOffer> = Vec::new();

        for session in &self.external_sessions {
            let recent =
                session.active || now.saturating_sub(session.updated_at_ms) <= OFFER_RECENT_WINDOW_MS;
            if !recent {
                continue;
            }
            let Some(root_str) = session.project_root.as_deref() else {
                continue;
            };
            let root = PathBuf::from(root_str);
            if !root.join("project.ron").is_file() {
                continue;
            }
            let key = path_dedup_key(&root);
            if open_key.as_deref() == Some(key.as_str()) {
                continue;
            }
            if self
                .dismissed_offers
                .contains(&(session.session_id.clone(), key.clone()))
            {
                continue;
            }
            let project_name = resolve_project_name(&root, session.project_name.as_deref());
            let latest_summary = if let Some(tool) = &session.busy_tool {
                format!("Running {tool}...")
            } else {
                session
                    .recent_actions
                    .last()
                    .map(|e| e.summary.clone())
                    .unwrap_or_else(|| String::from("Connected to MCP server"))
            };
            candidates.push(AiProjectOffer {
                session_id: session.session_id.clone(),
                project_root: root,
                project_key: key,
                project_name,
                created: session.project_created,
                source: AiOfferSource::ExternalSession,
                is_busy: session.busy_tool.is_some(),
                latest_summary,
                updated_at_ms: session.updated_at_ms,
                total_actions: session.total_actions,
            });
        }

        if self.live.total_actions > 0
            && now.saturating_sub(self.live.updated_at_ms) <= OFFER_RECENT_WINDOW_MS
            && let Some(root) = self.live.project_root.as_ref()
            && root.join("project.ron").is_file()
        {
            let key = path_dedup_key(root);
            let already_open = open_key.as_deref() == Some(key.as_str());
            let dismissed = self
                .dismissed_offers
                .contains(&(self.live.session_id.clone(), key.clone()));
            if !already_open && !dismissed {
                let project_name = resolve_project_name(root, self.live.project_name.as_deref());
                let latest_summary = self
                    .live
                    .entries
                    .last()
                    .map(|e| e.summary.clone())
                    .unwrap_or_else(|| String::from("Connected to live editor"));
                candidates.push(AiProjectOffer {
                    session_id: self.live.session_id.clone(),
                    project_root: root.clone(),
                    project_key: key,
                    project_name,
                    created: self.live.project_created,
                    source: AiOfferSource::LiveIpc,
                    is_busy: false,
                    latest_summary,
                    updated_at_ms: self.live.updated_at_ms,
                    total_actions: self.live.total_actions,
                });
            }
        }

        candidates.sort_by(|a, b| {
            b.is_busy
                .cmp(&a.is_busy)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
        });
        candidates.into_iter().next()
    }

    pub fn display_entries(&self, open_project: Option<&Path>) -> Vec<DisplayActivityItem> {
        let open_key = open_project.map(path_dedup_key);
        let query = self.search.trim().to_ascii_lowercase();
        let mut items = Vec::new();

        for entry in &self.live.entries {
            items.push(DisplayActivityItem {
                source: AiOfferSource::LiveIpc,
                entry: entry.clone(),
            });
        }
        for session in &self.external_sessions {
            for entry in &session.recent_actions {
                items.push(DisplayActivityItem {
                    source: AiOfferSource::ExternalSession,
                    entry: entry.clone(),
                });
            }
        }

        items.retain(|item| {
            let e = &item.entry;
            if e.timestamp_ms <= self.cleared_before_ms {
                return false;
            }
            if self.current_project_only
                && let Some(ref open) = open_key
            {
                let matches = e
                    .project_root
                    .as_deref()
                    .is_some_and(|p| path_dedup_key(Path::new(p)) == *open);
                if !matches {
                    return false;
                }
            }
            let cat_ok = match self.filter {
                AiCategoryFilter::All => true,
                AiCategoryFilter::Edits => e.category.is_edit(),
                AiCategoryFilter::Simulation => matches!(
                    e.category,
                    McpActionCategory::Simulation | McpActionCategory::Export
                ),
                AiCategoryFilter::Inspect => e.category == McpActionCategory::Inspect,
                AiCategoryFilter::Errors => !e.ok,
            };
            if !cat_ok {
                return false;
            }
            if !query.is_empty() {
                let hay_match = e.summary.to_ascii_lowercase().contains(&query)
                    || e.tool.to_ascii_lowercase().contains(&query)
                    || e.detail
                        .as_deref()
                        .is_some_and(|d| d.to_ascii_lowercase().contains(&query))
                    || e.project_name
                        .as_deref()
                        .is_some_and(|n| n.to_ascii_lowercase().contains(&query))
                    || e.scene_name
                        .as_deref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(&query));
                if !hay_match {
                    return false;
                }
            }
            true
        });

        items.sort_by(|a, b| {
            b.entry
                .timestamp_ms
                .cmp(&a.entry.timestamp_ms)
                .then_with(|| b.entry.seq.cmp(&a.entry.seq))
        });
        items
    }

    pub fn visible_count(&self, open_project: Option<&Path>) -> usize {
        self.display_entries(open_project).len()
    }

    pub fn active_busy_tool(&self, open_project: Option<&Path>) -> Option<(&'static str, &str)> {
        let open_key = open_project.map(path_dedup_key);
        for session in &self.external_sessions {
            if let Some(tool) = session.busy_tool.as_deref() {
                let matches_open = open_key.as_deref().is_none_or(|ok| {
                    session
                        .project_root
                        .as_deref()
                        .is_some_and(|r| path_dedup_key(Path::new(r)) == ok)
                });
                if matches_open {
                    return Some(("Headless", tool));
                }
            }
        }
        None
    }

    pub fn latest_entry_for_project(&self, open_project: Option<&Path>) -> Option<DisplayActivityItem> {
        let open_key = open_project.map(path_dedup_key);
        let mut best: Option<DisplayActivityItem> = None;

        for entry in &self.live.entries {
            if entry.timestamp_ms <= self.cleared_before_ms {
                continue;
            }
            if let Some(ref ok) = open_key {
                let matches = entry
                    .project_root
                    .as_deref()
                    .is_some_and(|p| path_dedup_key(Path::new(p)) == *ok);
                if !matches {
                    continue;
                }
            }
            if best
                .as_ref()
                .is_none_or(|b| entry.timestamp_ms >= b.entry.timestamp_ms)
            {
                best = Some(DisplayActivityItem {
                    source: AiOfferSource::LiveIpc,
                    entry: entry.clone(),
                });
            }
        }

        for session in &self.external_sessions {
            for entry in &session.recent_actions {
                if entry.timestamp_ms <= self.cleared_before_ms {
                    continue;
                }
                if let Some(ref ok) = open_key {
                    let matches = entry
                        .project_root
                        .as_deref()
                        .is_some_and(|p| path_dedup_key(Path::new(p)) == *ok);
                    if !matches {
                        continue;
                    }
                }
                if best
                    .as_ref()
                    .is_none_or(|b| entry.timestamp_ms >= b.entry.timestamp_ms)
                {
                    best = Some(DisplayActivityItem {
                        source: AiOfferSource::ExternalSession,
                        entry: entry.clone(),
                    });
                }
            }
        }

        best
    }

    pub fn current_project_status(&self, open_project: Option<&Path>, ipc_addr: &str) -> StatusSummary {
        let now = now_epoch_ms();
        if let Some((_, tool)) = self.active_busy_tool(open_project) {
            return StatusSummary {
                text: format!("AI: {tool}"),
                tooltip: format!("AI agent is running {tool}\nMCP IPC: {ipc_addr}"),
                active: true,
                busy: true,
                has_error: false,
            };
        }

        if let Some(latest) = self.latest_entry_for_project(open_project) {
            let age_ms = now.saturating_sub(latest.entry.timestamp_ms);
            let recent = age_ms <= 60_000;
            let age_str = format_relative_ms(age_ms);
            let text = if recent {
                format!("AI: {}", truncate_chars(&latest.entry.summary, 28))
            } else {
                String::from("MCP")
            };
            let tooltip = format!(
                "{} · {} ({})\nMCP IPC: {ipc_addr}\nClick to open AI Activity",
                latest.source.badge_label(),
                latest.entry.summary,
                age_str
            );
            return StatusSummary {
                text,
                tooltip,
                active: recent,
                busy: false,
                has_error: !latest.entry.ok,
            };
        }

        StatusSummary {
            text: String::from("MCP"),
            tooltip: format!("MCP IPC: {ipc_addr}\nClick to open AI Activity"),
            active: false,
            busy: false,
            has_error: false,
        }
    }

    pub fn draw_offer_notification(
        &mut self,
        ui: &egui::Ui,
        open_project: Option<&Path>,
        editor_open: bool,
        notifications_enabled: bool,
    ) -> AiOfferAction {
        let offer = self.current_offer(open_project, editor_open, notifications_enabled);
        let toast = if notifications_enabled && editor_open {
            self.add_recent_toast.clone()
        } else {
            None
        };

        let visible = offer.is_some() || toast.is_some();
        let open_id = egui::Id::unique("ai_offer_open_t");
        if !visible {
            theme::reset_motion(ui.ctx(), open_id, 0.0);
            return AiOfferAction::None;
        }

        let p = theme::palette();
        let open_t = spring_scalar(ui.ctx(), open_id, 1.0, 340.0, 24.0).clamp(0.0, 1.0);
        let mut action = AiOfferAction::None;
        let t = ui.input(|i| i.time);
        let pulse = ((t * 4.2).sin() * 0.5 + 0.5) as f32;

        let screen_rect = ui.ctx().content_rect();
        let backdrop_resp = egui::Area::new(egui::Id::unique("ai_project_offer_backdrop"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha((128.0 * open_t).round() as u8));
                resp
            })
            .inner;

        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if backdrop_resp.clicked() || esc_pressed {
            if let Some(offer) = &offer {
                self.dismiss_offer(&offer.session_id, &offer.project_key);
            } else if toast.is_some() {
                self.dismiss_add_recent_toast();
            }
            return AiOfferAction::Dismiss;
        }

        let slide_y = (1.0 - open_t) * 20.0;
        egui::Area::new(egui::Id::unique("ai_project_offer"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, slide_y))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(450.0);
                ui.set_min_width(390.0);
                let frame_resp = modal_card_frame().show(ui, |ui| {
                    if let Some(offer) = &offer {
                        if offer.is_busy {
                            ui.ctx().request_repaint_after(Duration::from_millis(80));
                        }
                        let dot_color = if offer.is_busy {
                            with_alpha(p.success, (135.0 + 120.0 * pulse) as u8)
                        } else {
                            p.accent
                        };

                        egui::Sides::new().show(
                            ui,
                            |ui| {
                                let (badge_rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(34.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    badge_rect,
                                    egui::CornerRadius::same(11),
                                    p.selected,
                                );
                                Icon::Agent.paint(
                                    ui,
                                    egui::Rect::from_center_size(badge_rect.center(), Vec2::splat(18.0)),
                                    p.accent,
                                );
                                ui.painter().circle_filled(
                                    badge_rect.right_top() + egui::vec2(-3.0, 3.0),
                                    4.0,
                                    dot_color,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(heading(tr("AI Agent Active"), 16.5));
                                    ui.label(
                                        RichText::new(offer.source.badge_label())
                                            .small()
                                            .color(p.accent),
                                    );
                                });
                            },
                            |ui| {
                                if icon_button(ui, Icon::Close, "Dismiss", true, false).clicked() {
                                    self.dismiss_offer(&offer.session_id, &offer.project_key);
                                    action = AiOfferAction::Dismiss;
                                }
                            },
                        );

                        ui.add_space(10.0);
                        let prompt = if offer.created {
                            format!(
                                "Your AI agent is creating \"{}\" in this MCP server. Would you like to open the project?",
                                offer.project_name
                            )
                        } else {
                            format!(
                                "Your AI agent is working on \"{}\" in this MCP server. Would you like to open the project?",
                                offer.project_name
                            )
                        };
                        ui.label(RichText::new(prompt).color(p.text));

                        ui.add_space(8.0);
                        let path_str = offer.project_root.to_string_lossy();
                        egui::Frame::new()
                            .fill(if p.is_glass() {
                                with_alpha(p.shell, 190)
                            } else {
                                p.shell
                            })
                            .corner_radius(10)
                            .inner_margin(egui::Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    Icon::Folder.show(ui, p.muted);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(path_str.as_ref()).small().color(p.muted),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(path_str.as_ref());
                                });
                            });

                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(if p.is_glass() { p.header } else { p.header })
                            .stroke(egui::Stroke::new(
                                1.0,
                                if p.is_glass() {
                                    p.glass_rim
                                } else {
                                    with_alpha(p.border, 120)
                                },
                            ))
                            .corner_radius(12)
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} actions", offer.total_actions))
                                            .small()
                                            .color(p.accent),
                                    );
                                    ui.separator();
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&offer.latest_summary)
                                                .small()
                                                .color(p.text),
                                        )
                                        .truncate(),
                                    );
                                });
                                if offer.is_busy {
                                    ui.add_space(4.0);
                                    draw_wavy_progress(ui, ui.available_width(), true);
                                }
                            });

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let open_btn = draw_primary_button(
                                ui,
                                Some(Icon::Folder),
                                "Open Project",
                                Vec2::new(150.0, 34.0),
                                p.primary,
                            )
                            .on_hover_text(
                                "Open project in editor and add it to your Projects list",
                            );
                            if open_btn.clicked() {
                                trigger_sparkle_burst(ui.ctx(), open_btn.rect.center(), 10);
                                action = AiOfferAction::OpenProject {
                                    path: offer.project_root.clone(),
                                    source: offer.source,
                                };
                            }
                            let differs_from_open = open_project
                                .is_some_and(|p| path_dedup_key(p) != offer.project_key);
                            if editor_open && differs_from_open {
                                if draw_tonal_button(
                                    ui,
                                    None,
                                    "New Window",
                                    Vec2::new(112.0, 34.0),
                                )
                                .on_hover_text("Open this project in a separate Flopr window")
                                .clicked()
                                {
                                    action = AiOfferAction::OpenInNewWindow {
                                        path: offer.project_root.clone(),
                                    };
                                }
                            }
                            if draw_tonal_button(ui, None, "Dismiss", Vec2::new(96.0, 34.0))
                                .clicked()
                            {
                                self.dismiss_offer(&offer.session_id, &offer.project_key);
                                action = AiOfferAction::Dismiss;
                            }
                        });
                    } else if let Some((path, name)) = &toast {
                        egui::Sides::new().show(
                            ui,
                            |ui| {
                                let (badge_rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(32.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(
                                    badge_rect,
                                    egui::CornerRadius::same(10),
                                    p.selected,
                                );
                                Icon::Agent.paint(
                                    ui,
                                    egui::Rect::from_center_size(badge_rect.center(), Vec2::splat(17.0)),
                                    p.accent,
                                );
                                ui.add_space(4.0);
                                ui.label(heading(tr("New MCP Project"), 16.0));
                            },
                            |ui| {
                                if icon_button(ui, Icon::Close, "Dismiss", true, false).clicked() {
                                    self.dismiss_add_recent_toast();
                                    action = AiOfferAction::Dismiss;
                                }
                            },
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!(
                            "Your AI agent opened \"{name}\" outside your Projects folder. Add it to your Projects list?"
                        )).color(p.text));
                        ui.add_space(6.0);
                        let path_str = path.to_string_lossy();
                        ui.add(
                            egui::Label::new(
                                RichText::new(path_str.as_ref()).small().color(p.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(path_str.as_ref());
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let add_btn = draw_primary_button(
                                ui,
                                Some(Icon::Plus),
                                "Add to Projects",
                                Vec2::new(154.0, 34.0),
                                p.primary,
                            );
                            if add_btn.clicked() {
                                trigger_sparkle_burst(ui.ctx(), add_btn.rect.center(), 8);
                                action = AiOfferAction::AddToRecentOnly {
                                    path: path.clone(),
                                    name: name.clone(),
                                };
                            }
                            if draw_tonal_button(ui, None, "Dismiss", Vec2::new(96.0, 34.0))
                                .clicked()
                            {
                                self.dismiss_add_recent_toast();
                                action = AiOfferAction::Dismiss;
                            }
                        });
                    }
                });
                paint_glass_sheen(ui.painter(), frame_resp.response.rect, 20);
            });

        action
    }

    pub fn draw_ai_activity_panel(
        &mut self,
        ui: &mut egui::Ui,
        open_project: Option<&Path>,
        ipc_addr: &str,
    ) -> AiPanelOutcome {
        let mut outcome = AiPanelOutcome::default();
        let now = now_epoch_ms();
        let sessions = self.active_sessions();
        let active_external_count = sessions
            .iter()
            .filter(|s| s.source == AiOfferSource::ExternalSession)
            .count();
        let open_key = open_project.map(path_dedup_key);

        let busy_info = self
            .active_busy_tool(open_project)
            .map(|(m, t)| (m, t.to_string()));
        let pending_reload = self.pending_external_reload;
        let search = &mut self.search;
        let current_project_only = &mut self.current_project_only;
        let filter = &mut self.filter;

        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                Icon::Search.show(ui, MUTED);
                ui.add(
                    egui::TextEdit::singleline(search)
                        .hint_text(tr("Filter AI actions..."))
                        .desired_width(170.0),
                );
                ui.checkbox(current_project_only, tr("Current project"));
                if let Some((mode, tool)) = &busy_info {
                    ui.ctx().request_repaint_after(Duration::from_millis(80));
                    egui::Frame::new()
                        .fill(SELECTED)
                        .stroke(egui::Stroke::new(1.0, ACCENT))
                        .corner_radius(4)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Running ({mode}): {tool}"))
                                    .small()
                                    .color(Color32::from_rgb(113, 214, 164)),
                            );
                        });
                }
                if pending_reload {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(tr("Reload Scene")).small().color(TEXT))
                                .fill(PRIMARY),
                        )
                        .on_hover_text(
                            "An external MCP session saved scene changes while you had unsaved edits or Play active",
                        )
                        .clicked()
                    {
                        outcome.reload_requested = true;
                    }
                }
            },
            |ui| {
                for (opt, label) in [
                    (AiCategoryFilter::Errors, "Errors"),
                    (AiCategoryFilter::Inspect, "Inspect"),
                    (AiCategoryFilter::Simulation, "Sim"),
                    (AiCategoryFilter::Edits, "Edits"),
                    (AiCategoryFilter::All, "All"),
                ] {
                    ui.selectable_value(filter, opt, label);
                }
                ui.separator();
                let conn_label = if active_external_count > 0 {
                    format!("Live + {active_external_count} Headless")
                } else {
                    String::from("Live IPC")
                };
                ui.label(RichText::new(conn_label).small().color(MUTED))
                    .on_hover_text(format!("Editor MCP IPC: {ipc_addr}"));
            },
        );

        if !sessions.is_empty() {
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sessions:").small().color(MUTED));
                for sess in &sessions {
                    let is_current = open_key.as_deref() == Some(sess.project_key.as_str());
                    let age = format_relative_ms(now.saturating_sub(sess.updated_at_ms));
                    let tool_part = sess
                        .active_tool
                        .as_deref()
                        .map(|t| if sess.is_busy { format!(" {t}...") } else { format!(" {t}") })
                        .unwrap_or_default();
                    let label = format!("{}{tool_part} ({age})", sess.project_name);
                    egui::Frame::new()
                        .fill(if is_current { SELECTED } else { Color32::from_rgba_unmultiplied(40, 44, 52, 180) })
                        .stroke(egui::Stroke::new(1.0, if sess.is_busy { ACCENT } else { Color32::from_gray(70) }))
                        .corner_radius(6)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(label).small().color(if sess.is_busy {
                                    Color32::from_rgb(113, 214, 164)
                                } else {
                                    TEXT
                                }))
                                .on_hover_text(format!(
                                    "{}\n{} · {} actions",
                                    sess.project_root.to_string_lossy(),
                                    sess.session_id,
                                    sess.total_actions
                                ));
                                if !is_current
                                    && sess.project_root.join("project.ron").is_file()
                                    && ui
                                        .small_button("Open in New Window")
                                        .on_hover_text(sess.project_root.to_string_lossy().as_ref())
                                        .clicked()
                                {
                                    outcome.open_in_new_window = Some(sess.project_root.clone());
                                }
                            });
                        });
                }
            });
        }

        ui.add_space(3.0);
        let items = self.display_entries(open_project);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if items.is_empty() {
                    ui.weak(if self.search.trim().is_empty() && self.filter == AiCategoryFilter::All {
                        "No AI agent MCP actions recorded yet"
                    } else {
                        "No matching AI actions"
                    });
                    return;
                }
                for item in items {
                    let e = &item.entry;
                    let age = format_relative_ms(now.saturating_sub(e.timestamp_ms));
                    let (badge_color, badge_text) = if !e.ok {
                        (Color32::from_rgb(251, 143, 157), "ERR")
                    } else {
                        (category_color(e.category), e.category.label())
                    };
                    let source_tag = match item.source {
                        AiOfferSource::LiveIpc => "LIVE",
                        AiOfferSource::ExternalSession => "MCP",
                    };

                    egui::Sides::new().shrink_left().show(
                        ui,
                        |ui| {
                            ui.add_sized(
                                [46.0, 17.0],
                                egui::Label::new(
                                    RichText::new(age).small().monospace().color(MUTED),
                                ),
                            );
                            ui.add_sized(
                                [60.0, 17.0],
                                egui::Label::new(
                                    RichText::new(badge_text)
                                        .small()
                                        .monospace()
                                        .color(badge_color),
                                ),
                            );
                            ui.add_sized(
                                [34.0, 17.0],
                                egui::Label::new(
                                    RichText::new(source_tag).small().monospace().color(MUTED),
                                ),
                            );
                            ui.label(RichText::new(&e.summary).color(if e.ok {
                                TEXT
                            } else {
                                Color32::from_rgb(251, 143, 157)
                            }));
                            if let Some(detail) = &e.detail {
                                ui.add(
                                    egui::Label::new(RichText::new(detail).small().color(MUTED))
                                        .truncate(),
                                )
                                .on_hover_text(detail);
                            }
                        },
                        |ui| {
                            ui.label(
                                RichText::new(format!("{} · {}ms", e.tool, e.duration_ms))
                                    .small()
                                    .monospace()
                                    .color(MUTED),
                            );
                        },
                    );
                }
            });

        outcome
    }

    pub fn draw_viewport_activity_pill(
        &self,
        ui: &egui::Ui,
        viewport_rect: egui::Rect,
        open_project: Option<&Path>,
    ) -> bool {
        let now = now_epoch_ms();
        let busy = self.active_busy_tool(open_project);
        let latest = self.latest_entry_for_project(open_project);
        let recent = latest
            .as_ref()
            .filter(|item| now.saturating_sub(item.entry.timestamp_ms) <= VIEWPORT_PILL_RECENT_MS);

        if busy.is_none() && recent.is_none() {
            return false;
        }
        if viewport_rect.width() < 220.0 || viewport_rect.height() < 90.0 {
            return false;
        }

        let p = theme::palette();
        let (label, dot_color, is_busy) = if let Some((_, tool)) = busy {
            (format!("AI: {tool}..."), p.success, true)
        } else if let Some(item) = recent {
            let dot = if item.entry.ok { p.accent } else { p.danger };
            (
                format!("AI: {}", truncate_chars(&item.entry.summary, 36)),
                dot,
                false,
            )
        } else {
            return false;
        };

        if is_busy {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }

        let pos = viewport_rect.left_bottom() + egui::vec2(10.0, -10.0);
        let mut clicked = false;
        egui::Area::new(egui::Id::unique("viewport_ai_activity_pill"))
            .fixed_pos(pos)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                let pill_fill = if p.is_glass() {
                    p.glass_pill
                } else {
                    with_alpha(p.panel, 236)
                };
                let resp = egui::Frame::new()
                    .fill(pill_fill)
                    .stroke(egui::Stroke::new(
                        1.0,
                        if p.is_glass() {
                            p.glass_rim
                        } else {
                            p.accent
                        },
                    ))
                    .corner_radius(14)
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot_rect.center(), 3.2, dot_color);
                            ui.label(RichText::new(label).small().color(p.text));
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp
                    .on_hover_text(tr("Click to open AI Activity panel"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    clicked = true;
                }
            });
        clicked
    }
}

fn resolve_project_name(root: &Path, preferred: Option<&str>) -> String {
    if let Some(name) = preferred.map(str::trim).filter(|s| !s.is_empty()) {
        return name.to_string();
    }
    if let Ok(cfg) = EngineWorld::peek_project_config_dir(root)
        && !cfg.name.trim().is_empty()
    {
        return cfg.name;
    }
    root.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("FloprGame")
        .to_string()
}

fn category_color(category: McpActionCategory) -> Color32 {
    match category {
        McpActionCategory::Project => ACCENT,
        McpActionCategory::Scene => Color32::from_rgb(104, 196, 232),
        McpActionCategory::Entity => SUCCESS,
        McpActionCategory::Script => Color32::from_rgb(240, 192, 110),
        McpActionCategory::Asset => Color32::from_rgb(232, 152, 186),
        McpActionCategory::Simulation => Color32::from_rgb(128, 178, 240),
        McpActionCategory::Export => DANGER,
        McpActionCategory::Inspect => MUTED,
    }
}

fn format_relative_ms(age_ms: u64) -> String {
    let secs = age_ms / 1000;
    if secs < 2 {
        String::from("just now")
    } else if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else {
        format!("{}h ago", secs / 3600)
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_mcp::activity::{McpSessionMode, McpSessionWriter};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(label: &str) -> PathBuf {
        let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flopr_editor_ai_test_{}_{}_{}_{}",
            label,
            std::process::id(),
            now_epoch_ms(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn create_dummy_project(dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(
            dir.join("project.ron"),
            format!("(name: \"{name}\", start_scene: \"scenes/main.ron\")"),
        )
        .unwrap();
    }

    fn ok_resp(result: Value) -> IpcResponse {
        IpcResponse {
            ok: true,
            result,
            error: None,
            screenshot_png_base64: None,
        }
    }

    #[test]
    fn offer_prompts_for_headless_project_and_respects_dismissal() {
        let base = temp_dir("offer_headless");
        let sessions_dir = base.join("sessions");
        let project_dir = base.join("ai_game");
        create_dummy_project(&project_dir, "AlienRun");

        let mut writer =
            McpSessionWriter::new_in_dir(sessions_dir.clone(), McpSessionMode::Headless, None);
        writer.finish_tool(
            "create_project",
            &json!({ "name": "AlienRun", "path": project_dir.display().to_string() }),
            &ok_resp(json!({ "created": project_dir.display().to_string() })),
            10,
            Some(&project_dir),
            Some("AlienRun"),
            Some("Main"),
        );

        let mut state = AiActivityState::new_in_dir(sessions_dir);
        state.external_sessions = read_sessions(&state.sessions_dir, SESSION_POLL_WINDOW_MS);

        let offer = state.current_offer(None, false, true).unwrap();
        assert_eq!(offer.project_name, "AlienRun");
        assert!(offer.created);
        assert_eq!(offer.source, AiOfferSource::ExternalSession);

        assert!(state.current_offer(None, false, false).is_none());

        state.dismiss_offer(&offer.session_id, &offer.project_key);
        assert!(state.current_offer(None, false, true).is_none());

        drop(writer);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn offer_hides_when_same_project_already_open_in_editor() {
        let base = temp_dir("offer_open");
        let sessions_dir = base.join("sessions");
        let project_dir = base.join("my_game");
        create_dummy_project(&project_dir, "MyGame");

        let mut writer =
            McpSessionWriter::new_in_dir(sessions_dir.clone(), McpSessionMode::Headless, None);
        writer.finish_tool(
            "spawn_entity",
            &json!({ "name": "Hero" }),
            &ok_resp(json!({ "id": 2 })),
            4,
            Some(&project_dir),
            Some("MyGame"),
            Some("Main"),
        );

        let mut state = AiActivityState::new_in_dir(sessions_dir);
        state.external_sessions = read_sessions(&state.sessions_dir, SESSION_POLL_WINDOW_MS);

        assert!(state.current_offer(Some(&project_dir), true, true).is_none());
        assert!(state.current_offer(Some(&project_dir), false, true).is_some());

        drop(writer);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn external_sync_emits_reload_actions_once_per_seq() {
        let base = temp_dir("external_sync");
        let sessions_dir = base.join("sessions");
        let project_dir = base.join("sync_game");
        create_dummy_project(&project_dir, "SyncGame");

        let mut writer =
            McpSessionWriter::new_in_dir(sessions_dir.clone(), McpSessionMode::Headless, None);
        writer.finish_tool(
            "write_script",
            &json!({ "path": "scripts/hero.rhai", "source": "fn on_update(dt) {}" }),
            &ok_resp(json!({ "path": "scripts/hero.rhai" })),
            5,
            Some(&project_dir),
            Some("SyncGame"),
            Some("Main"),
        );
        writer.finish_tool(
            "generate_pixel_sprite",
            &json!({ "path": "assets/textures/hero.png" }),
            &ok_resp(json!({ "width": 16, "height": 16 })),
            8,
            Some(&project_dir),
            Some("SyncGame"),
            Some("Main"),
        );
        writer.finish_tool(
            "save_scene",
            &json!({}),
            &ok_resp(json!({ "saved": "scenes/main.ron" })),
            3,
            Some(&project_dir),
            Some("SyncGame"),
            Some("Main"),
        );

        let mut state = AiActivityState::new_in_dir(sessions_dir);
        state.external_sessions = read_sessions(&state.sessions_dir, SESSION_POLL_WINDOW_MS);
        state.last_poll = Instant::now();

        let actions = state.poll_external_sessions(Some(&project_dir), true, false);
        assert_eq!(
            actions,
            vec![
                ExternalSyncAction::ReloadScripts,
                ExternalSyncAction::InvalidateTexture(String::from("assets/textures/hero.png")),
                ExternalSyncAction::ReloadScene,
            ]
        );

        let second = state.poll_external_sessions(Some(&project_dir), true, false);
        assert!(second.is_empty());

        drop(writer);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn active_sessions_lists_concurrent_projects() {
        let base = std::env::temp_dir().join(format!(
            "flopr_editor_multi_sess_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let sessions_dir = base.join("sessions");
        let proj_a = base.join("GameA");
        let proj_b = base.join("GameB");
        fs::create_dir_all(&proj_a).unwrap();
        fs::create_dir_all(&proj_b).unwrap();

        let now = now_epoch_ms();
        let mut state = AiActivityState::new_in_dir(sessions_dir);
        state.external_sessions = vec![
            McpSessionSnapshot {
                session_id: String::from("sess_a"),
                pid: 1001,
                mode: McpSessionMode::Headless,
                ipc_addr: None,
                started_at_ms: now.saturating_sub(10_000),
                updated_at_ms: now.saturating_sub(1_000),
                active: true,
                busy_tool: None,
                project_root: Some(proj_a.display().to_string()),
                project_name: Some(String::from("GameA")),
                scene_name: Some(String::from("Main")),
                project_created: false,
                total_actions: 4,
                recent_actions: Vec::new(),
            },
            McpSessionSnapshot {
                session_id: String::from("sess_b"),
                pid: 1002,
                mode: McpSessionMode::Headless,
                ipc_addr: None,
                started_at_ms: now.saturating_sub(5_000),
                updated_at_ms: now,
                active: true,
                busy_tool: Some(String::from("screenshot")),
                project_root: Some(proj_b.display().to_string()),
                project_name: Some(String::from("GameB")),
                scene_name: Some(String::from("Main")),
                project_created: false,
                total_actions: 2,
                recent_actions: Vec::new(),
            },
        ];

        let active = state.active_sessions();
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].project_name, "GameB");
        assert!(active[0].is_busy);
        assert_eq!(active[0].total_actions, 2);
        assert_eq!(active[1].project_name, "GameA");
        assert!(!active[1].is_busy);
        assert_eq!(active[1].total_actions, 4);

        let _ = fs::remove_dir_all(&base);
    }
}
