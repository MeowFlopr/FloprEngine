//! Built-in interactables, branching dialogue runner, and multi-step quest tracker.

mod runner;

use crate::components::{ScriptValue, ViewMode};
use crate::world::EngineWorld;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) use runner::step_narrative;

fn default_one_i64() -> i64 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QuestStatus {
    #[default]
    Inactive,
    Active,
    Completed,
    Failed,
}

impl QuestStatus {
    pub fn from_str_loose(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "inactive" | "not_started" => Some(Self::Inactive),
            "active" | "in_progress" => Some(Self::Active),
            "completed" | "done" | "finished" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestStep {
    pub id: String,
    pub description: String,
    pub target: i64,
    pub current: i64,
    pub optional: bool,
    pub completed: bool,
}

impl Default for QuestStep {
    fn default() -> Self {
        Self {
            id: String::new(),
            description: String::new(),
            target: 1,
            current: 0,
            optional: false,
            completed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestDef {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: QuestStatus,
    pub steps: Vec<QuestStep>,
    pub auto_complete: bool,
}

impl Default for QuestDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            description: String::new(),
            status: QuestStatus::Inactive,
            steps: Vec::new(),
            auto_complete: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct QuestTracker {
    pub quests: Vec<QuestDef>,
}

impl QuestTracker {
    pub fn clear(&mut self) {
        self.quests.clear();
    }

    pub fn register(&mut self, mut def: QuestDef) {
        for step in &mut def.steps {
            let tgt = step.target.max(1);
            step.target = tgt;
            step.current = step.current.clamp(0, tgt);
            if step.current >= tgt {
                step.completed = true;
            }
        }
        if let Some(existing) = self.quests.iter_mut().find(|q| q.id == def.id) {
            *existing = def;
        } else {
            self.quests.push(def);
        }
    }

    pub fn register_missing_from(&mut self, other: &QuestTracker) {
        for q in &other.quests {
            if !self.quests.iter().any(|existing| existing.id == q.id) {
                self.register(q.clone());
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&QuestDef> {
        self.quests.iter().find(|q| q.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut QuestDef> {
        self.quests.iter_mut().find(|q| q.id == id)
    }

    pub fn status(&self, id: &str) -> Option<QuestStatus> {
        self.get(id).map(|q| q.status)
    }

    pub fn is_step_completed(&self, quest_id: &str, step_id: &str) -> bool {
        self.get(quest_id)
            .and_then(|q| q.steps.iter().find(|s| s.id == step_id))
            .is_some_and(|s| s.completed)
    }

    pub fn start(&mut self, id: &str, events: &mut Vec<(String, String)>) -> bool {
        let Some(q) = self.get_mut(id) else {
            return false;
        };
        if q.status == QuestStatus::Inactive {
            q.status = QuestStatus::Active;
            events.push((String::from("quest_started"), id.to_string()));
            true
        } else {
            false
        }
    }

    pub fn advance_step(
        &mut self,
        quest_id: &str,
        step_id: &str,
        amount: i64,
        events: &mut Vec<(String, String)>,
    ) -> bool {
        let Some(cur) = self
            .get(quest_id)
            .and_then(|q| q.steps.iter().find(|s| s.id == step_id))
            .map(|s| s.current)
        else {
            return false;
        };
        self.set_step_progress(quest_id, step_id, cur.saturating_add(amount), events)
    }

    pub fn set_step_progress(
        &mut self,
        quest_id: &str,
        step_id: &str,
        value: i64,
        events: &mut Vec<(String, String)>,
    ) -> bool {
        let Some(q) = self.get_mut(quest_id) else {
            return false;
        };
        if q.status == QuestStatus::Completed || q.status == QuestStatus::Failed {
            return false;
        }
        if q.status == QuestStatus::Inactive {
            q.status = QuestStatus::Active;
            events.push((String::from("quest_started"), quest_id.to_string()));
        }
        let Some(step) = q.steps.iter_mut().find(|s| s.id == step_id) else {
            return false;
        };
        let tgt = step.target.max(1);
        let next = value.clamp(0, tgt);
        let changed = next != step.current;
        step.current = next;
        let was_done = step.completed;
        step.completed = next >= tgt;
        if changed || (!was_done && step.completed) {
            events.push((
                String::from("quest_progress"),
                format!("{quest_id}:{step_id}:{next}/{tgt}"),
            ));
        }
        if !was_done && step.completed {
            events.push((
                String::from("quest_step_completed"),
                format!("{quest_id}:{step_id}"),
            ));
        }
        let all_req_done = !q.steps.is_empty()
            && q.steps
                .iter()
                .filter(|s| !s.optional)
                .all(|s| s.completed);
        if q.auto_complete && all_req_done && q.status != QuestStatus::Completed {
            q.status = QuestStatus::Completed;
            events.push((String::from("quest_completed"), quest_id.to_string()));
        }
        true
    }

    pub fn complete(&mut self, id: &str, events: &mut Vec<(String, String)>) -> bool {
        let Some(q) = self.get_mut(id) else {
            return false;
        };
        if q.status == QuestStatus::Completed {
            return false;
        }
        q.status = QuestStatus::Completed;
        for step in &mut q.steps {
            if !step.optional {
                step.current = step.target.max(1);
                step.completed = true;
            }
        }
        events.push((String::from("quest_completed"), id.to_string()));
        true
    }

    pub fn fail(&mut self, id: &str, events: &mut Vec<(String, String)>) -> bool {
        let Some(q) = self.get_mut(id) else {
            return false;
        };
        if q.status == QuestStatus::Failed {
            return false;
        }
        q.status = QuestStatus::Failed;
        events.push((String::from("quest_failed"), id.to_string()));
        true
    }

    pub fn summary_text(&self) -> String {
        let mut lines = Vec::new();
        for q in &self.quests {
            if q.status != QuestStatus::Active {
                continue;
            }
            let title = if q.title.trim().is_empty() {
                q.id.as_str()
            } else {
                q.title.as_str()
            };
            lines.push(title.to_string());
            for step in &q.steps {
                let mark = if step.completed { "[x]" } else { "[ ]" };
                let label = if step.description.trim().is_empty() {
                    step.id.as_str()
                } else {
                    step.description.as_str()
                };
                if step.target > 1 {
                    lines.push(format!("{mark} {label} ({}/{})", step.current, step.target));
                } else {
                    lines.push(format!("{mark} {label}"));
                }
            }
        }
        lines.join("\n")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NarrativeCondition {
    GlobalEquals { key: String, value: ScriptValue },
    GlobalAtLeast { key: String, value: f64 },
    GlobalFlag { key: String, expected: bool },
    QuestStatus { quest_id: String, status: QuestStatus },
    QuestStepCompleted { quest_id: String, step_id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NarrativeEffect {
    SetGlobal { key: String, value: ScriptValue },
    AddGlobal { key: String, delta: f64 },
    StartQuest { quest_id: String },
    AdvanceQuest {
        quest_id: String,
        step_id: String,
        #[serde(default = "default_one_i64")]
        amount: i64,
    },
    CompleteQuest { quest_id: String },
    FailQuest { quest_id: String },
    EmitEvent { name: String, data: String },
}

pub fn eval_condition(world: &EngineWorld, cond: &NarrativeCondition) -> bool {
    match cond {
        NarrativeCondition::GlobalEquals { key, value } => {
            world.globals.get(key) == Some(value)
        }
        NarrativeCondition::GlobalAtLeast { key, value } => world
            .globals
            .get(key)
            .and_then(ScriptValue::as_f64)
            .is_some_and(|v| v >= *value),
        NarrativeCondition::GlobalFlag { key, expected } => {
            let actual = match world.globals.get(key) {
                Some(ScriptValue::Bool(b)) => *b,
                Some(ScriptValue::Int(i)) => *i != 0,
                Some(ScriptValue::Float(f)) => f.abs() > 1e-6,
                _ => false,
            };
            actual == *expected
        }
        NarrativeCondition::QuestStatus { quest_id, status } => {
            world.quests.status(quest_id).unwrap_or(QuestStatus::Inactive) == *status
        }
        NarrativeCondition::QuestStepCompleted { quest_id, step_id } => {
            world.quests.is_step_completed(quest_id, step_id)
        }
    }
}

pub fn apply_effect(world: &mut EngineWorld, eff: &NarrativeEffect) {
    match eff {
        NarrativeEffect::SetGlobal { key, value } => {
            world.globals.insert(key.clone(), value.clone());
        }
        NarrativeEffect::AddGlobal { key, delta } => {
            let cur = world
                .globals
                .get(key)
                .and_then(ScriptValue::as_f64)
                .unwrap_or(0.0);
            world
                .globals
                .insert(key.clone(), ScriptValue::Float(cur + *delta));
        }
        NarrativeEffect::StartQuest { quest_id } => {
            world.quests.start(quest_id, &mut world.pending_events);
        }
        NarrativeEffect::AdvanceQuest {
            quest_id,
            step_id,
            amount,
        } => {
            world
                .quests
                .advance_step(quest_id, step_id, *amount, &mut world.pending_events);
        }
        NarrativeEffect::CompleteQuest { quest_id } => {
            world.quests.complete(quest_id, &mut world.pending_events);
        }
        NarrativeEffect::FailQuest { quest_id } => {
            world.quests.fail(quest_id, &mut world.pending_events);
        }
        NarrativeEffect::EmitEvent { name, data } => {
            world.pending_events.push((name.clone(), data.clone()));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interactable {
    pub enabled: bool,
    pub radius: f32,
    pub prompt: String,
    pub action: String,
    pub actor_tag: String,
    pub one_shot: bool,
    pub cooldown: f32,
    pub event: String,
    pub event_data: String,
    pub auto_start_dialogue: bool,
    #[serde(skip)]
    pub triggered: bool,
    #[serde(skip)]
    pub cooldown_timer: f32,
    #[serde(skip)]
    pub in_range: bool,
}

impl Default for Interactable {
    fn default() -> Self {
        Self {
            enabled: true,
            radius: 0.0,
            prompt: String::from("Interact"),
            action: String::from("action"),
            actor_tag: String::from("player"),
            one_shot: false,
            cooldown: 0.25,
            event: String::from("interact"),
            event_data: String::new(),
            auto_start_dialogue: true,
            triggered: false,
            cooldown_timer: 0.0,
            in_range: false,
        }
    }
}

impl Interactable {
    pub fn effective_radius(&self, view_mode: ViewMode) -> f32 {
        if self.radius > 0.0 {
            self.radius
        } else if view_mode == ViewMode::Mode3D {
            2.8
        } else {
            64.0
        }
    }

    pub fn preserve_runtime_from(&mut self, prev: &Self) {
        self.triggered = prev.triggered;
        self.cooldown_timer = prev.cooldown_timer;
        self.in_range = prev.in_range;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveInteractableInfo {
    pub entity_id: u64,
    pub entity_name: String,
    pub prompt: String,
    pub action: String,
    pub distance: f32,
    pub world_pos: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DialogueChoice {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    pub conditions: Vec<NarrativeCondition>,
    pub effects: Vec<NarrativeEffect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DialogueNode {
    pub id: String,
    pub speaker: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portrait: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    pub choices: Vec<DialogueChoice>,
    pub conditions: Vec<NarrativeCondition>,
    pub effects: Vec<NarrativeEffect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dialogue {
    pub start_node: String,
    pub nodes: Vec<DialogueNode>,
    pub auto_advance_input: bool,
}

impl Default for Dialogue {
    fn default() -> Self {
        Self {
            start_node: String::from("start"),
            nodes: Vec::new(),
            auto_advance_input: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DialogueUiBinding {
    pub root_ui: Option<String>,
    pub speaker_ui: Option<String>,
    pub text_ui: Option<String>,
    pub choice_uis: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DialogueSnapshot {
    pub active: bool,
    pub node_id: String,
    pub speaker: String,
    pub text: String,
    pub portrait: Option<String>,
    pub visible_chars: Option<u32>,
    pub choices: Vec<(usize, String)>,
    pub selected_choice: usize,
    pub source_entity_id: Option<u64>,
    pub source_entity_name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DialogueRunner {
    pub active: bool,
    pub source_entity_id: Option<u64>,
    pub source_entity_name: String,
    pub nodes: BTreeMap<String, DialogueNode>,
    pub current_node_id: Option<String>,
    pub selected_choice: usize,
    pub typewriter_chars: f32,
    pub typewriter_speed: f32,
    pub auto_advance_input: bool,
    pub just_started_this_tick: bool,
    pub ui_binding: DialogueUiBinding,
}

impl Default for DialogueRunner {
    fn default() -> Self {
        Self {
            active: false,
            source_entity_id: None,
            source_entity_name: String::new(),
            nodes: BTreeMap::new(),
            current_node_id: None,
            selected_choice: 0,
            typewriter_chars: 0.0,
            typewriter_speed: 0.0,
            auto_advance_input: true,
            just_started_this_tick: false,
            ui_binding: DialogueUiBinding::default(),
        }
    }
}

impl DialogueRunner {
    pub fn reset(&mut self) {
        let binding = std::mem::take(&mut self.ui_binding);
        let speed = self.typewriter_speed;
        *self = Self {
            typewriter_speed: speed,
            ui_binding: binding,
            ..Default::default()
        };
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }
}
