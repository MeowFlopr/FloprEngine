use super::{StoryBibleSpec, validate_story_bible};
use flopr_core::{Dialogue, EngineWorld, EntityMeta, QuestStatus};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub id: String,
    pub checks: Vec<Value>,
}

pub(super) fn act_schema() -> Value {
    let fields = json!({
        "type":{"enum":["global_equals","quest_status","quest_step_completed","dialogue_active","scene_is","exists","ui_visible","ui_text"]},
        "key":{"type":"string"},"value":{},"quest_id":{"type":"string"},"step_id":{"type":"string"},
        "node_id":{"type":"string"},"speaker":{"type":"string"},"source":{"type":"string"},
        "path":{"type":"string"},"entity":{"type":"string"},"expected":{},"equals":{"type":"string"},"contains":{"type":"string"}
    });
    json!({"type":"array","items":{"type":"object","properties":{
        "name":{"type":"string"}, "summary":{"type":"string"},
        "goal":{"type":"string"}, "obstacle":{"type":"string"}, "cost":{"type":"string"},
        "core_verb":{"type":"string","description":"The action the player performs"},
        "world_change":{"type":"string","description":"Observable consequence of that action"},
        "outcomes":{"type":"array","description":"One outcome for a linear act, one per mutually exclusive branch otherwise. Verify each on a separate route with verify_playtest phases[].expect_outcome.",
            "items":{"type":"object","required":["id","checks"],"properties":{
                "id":{"type":"string","description":"Unique across acts"},
                "checks":{"type":"array","minItems":1,"items":{"type":"object","required":["type"],"properties":fields},"description":"All checks must hold together. Use verify_playtest assertions, e.g. {type:'global_equals',key:'ticket',value:true}."}
            }}}
    }}})
}

fn valid_check(c: &Value) -> bool {
    let text = |k: &str| c[k].as_str().is_some_and(|s| !s.trim().is_empty());
    let boolean = c.get("expected").is_none_or(Value::is_boolean);
    match c["type"].as_str().unwrap_or("") {
        "global_equals" => {
            text("key")
                && (c["value"].is_boolean() || c["value"].is_number() || c["value"].is_string())
        }
        "quest_status" => {
            text("quest_id")
                && c["expected"]
                    .as_str()
                    .and_then(QuestStatus::from_str_loose)
                    .is_some()
        }
        "quest_step_completed" => text("quest_id") && text("step_id") && boolean,
        "dialogue_active" => text("node_id") && c.get("expected").is_none_or(|v| v == true),
        "scene_is" => text("path"),
        "exists" | "ui_visible" => text("entity") && boolean,
        "ui_text" => text("entity") && (text("equals") || text("contains")),
        _ => false,
    }
}

fn normalized(s: &str) -> String {
    s.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn validate_bindings(
    spec: &StoryBibleSpec,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let mut ids = HashSet::new();
    for (i, act) in spec.acts.iter().enumerate() {
        if act.outcomes.is_empty() {
            warnings.push(format!("acts[{i}] has no playable outcome. Bind the consequence to a quest, dialogue node, flag, scene or object."));
            continue;
        }
        for (field, val) in [
            ("goal", &act.goal),
            ("obstacle", &act.obstacle),
            ("cost", &act.cost),
            ("core_verb", &act.core_verb),
            ("world_change", &act.world_change),
        ] {
            if !val.chars().any(char::is_alphabetic) {
                errors.push(format!("acts[{i}].{field} must describe this playable act"));
            }
        }
        let mut branches = HashSet::new();
        for outcome in &act.outcomes {
            if outcome.id.trim().is_empty()
                || outcome.id.trim() != outcome.id
                || !ids.insert(&outcome.id)
            {
                errors.push(format!(
                    "acts[{i}] requires a unique, nonempty outcome id: '{}'",
                    outcome.id
                ));
            }
            if outcome.checks.is_empty() || !outcome.checks.iter().all(valid_check) {
                errors.push(format!("Outcome '{}' needs valid state checks. See set_story_bible acts.outcomes.checks.",outcome.id));
            }
            let signature: BTreeSet<_> = outcome.checks.iter().map(Value::to_string).collect();
            if !branches.insert(signature) {
                errors.push(format!(
                    "acts[{i}] outcome '{}' repeats another branch's consequences",
                    outcome.id
                ));
            }
        }
    }
    let mut names = HashSet::new();
    let mut voices = HashMap::new();
    for ch in &spec.characters {
        if ch.name.trim().is_empty() || !names.insert(normalized(&ch.name)) {
            errors.push(format!("Character name missing or repeated: '{}'", ch.name));
        }
        if ch.max_words == 0 {
            errors.push(format!("{} needs max_words >= 1", ch.name));
        }
        if ch.role.trim().is_empty() || ch.subtext.trim().is_empty() {
            warnings.push(format!(
                "Give '{}' a role and subtext: what do they need but avoid saying?",
                ch.name
            ));
        }
        if !ch.voice_rules.trim().is_empty()
            && let Some(other) = voices.insert(normalized(&ch.voice_rules), &ch.name)
        {
            warnings.push(format!(
                "'{other}' and '{}' share identical voice rules",
                ch.name
            ));
        }
    }
}

pub(super) fn audit_dialogues(
    world: &EngineWorld,
    spec: &StoryBibleSpec,
    blockers: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let mut lines = HashMap::new();
    let mut unknown = BTreeSet::new();
    let cast: HashSet<_> = spec
        .characters
        .iter()
        .map(|ch| normalized(&ch.name))
        .collect();
    for (meta, dlg) in world.ecs.query::<(&EntityMeta, &Dialogue)>().iter() {
        let ids: HashSet<_> = dlg.nodes.iter().map(|n| n.id.as_str()).collect();
        if ids.len() != dlg.nodes.len() || ids.contains("") {
            blockers.push(format!(
                "Dialogue '{}' has duplicate or empty node IDs",
                meta.name
            ));
        }
        if !dlg.start_node.is_empty() && !ids.contains(dlg.start_node.as_str()) {
            warnings.push(format!(
                "Dialogue '{}' falls back to the first node because '{}' is absent",
                meta.name, dlg.start_node
            ));
        }
        for n in &dlg.nodes {
            let at = format!("{}/{}", meta.name, n.id);
            for dest in n
                .next
                .iter()
                .chain(n.choices.iter().filter_map(|c| c.next.as_ref()))
            {
                if !ids.contains(dest.as_str()) {
                    blockers.push(format!("Dialogue '{at}' points to missing node '{dest}'"));
                }
            }
            let speaker = normalized(&n.speaker);
            if !cast.is_empty() && !speaker.is_empty() && !cast.contains(&speaker) {
                unknown.insert(speaker.clone());
            }
            let line = normalized(&n.text);
            if !speaker.is_empty()
                && line.split_whitespace().count() >= 5
                && let Some(prev) = lines.insert(line, speaker.clone())
                && prev != speaker
            {
                warnings.push(format!(
                    "Dialogue '{at}' repeats a line verbatim from '{prev}'"
                ));
            }
            for (i, c) in n.choices.iter().enumerate() {
                if c.text.trim().is_empty() {
                    warnings.push(format!("Dialogue '{at}' choice {i} is blank"));
                }
                if n.choices[..i]
                    .iter()
                    .any(|other| other.next == c.next && other.effects == c.effects)
                {
                    warnings.push(format!("Dialogue '{at}' choice {i} shares a destination and effects with an earlier choice. Verify a distinct consequence or intentional convergence."));
                }
            }
            for banned in &spec.forbidden_cliches {
                let phrase = normalized(banned);
                if !phrase.is_empty()
                    && std::iter::once(&n.text)
                        .chain(n.choices.iter().map(|c| &c.text))
                        .any(|t| normalized(t).contains(&phrase))
                {
                    warnings.push(format!("Dialogue '{at}' uses forbidden phrase '{banned}'"));
                }
            }
        }
    }
    for name in unknown {
        warnings.push(format!("No character voice defined for speaker '{name}'"));
    }
}

pub(crate) fn load_for_test(world: &EngineWorld) -> Result<StoryBibleSpec, String> {
    let raw = world
        .read_project_string("story_bible.ron")
        .map_err(|e| format!("Cannot verify story outcomes: {e}"))?;
    let spec = ron::from_str(&raw).map_err(|e| format!("Invalid story_bible.ron: {e}"))?;
    let (errors, _) = validate_story_bible(&spec);
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(spec)
}

pub(crate) fn verify_outcome(
    spec: &StoryBibleSpec,
    id: &str,
    mut check: impl FnMut(&Value) -> Result<(), String>,
) -> Result<(), String> {
    let act = spec
        .acts
        .iter()
        .find(|a| a.outcomes.iter().any(|o| o.id == id))
        .ok_or_else(|| format!("Unknown story outcome '{id}'"))?;
    for outcome in &act.outcomes {
        let result = outcome.checks.iter().try_for_each(&mut check);
        if outcome.id == id {
            result.map_err(|e| format!("Act '{}' outcome '{id}': {e}", act.name))?;
        } else if result.is_ok() {
            return Err(format!(
                "Act '{}' also matches '{}'; expected only '{id}'",
                act.name, outcome.id
            ));
        }
    }
    Ok(())
}
