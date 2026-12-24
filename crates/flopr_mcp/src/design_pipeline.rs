use crate::EngineRuntime;
use crate::playtest::{
    PhaseTracker, eval_single_assertion, snapshot_positions, step_and_track,
};
use crate::sim_seq::apply_input_step;
use flopr_core::{Dialogue, EngineWorld, EntityMeta, Mesh3D, Sprite2D, Terrain3D, TileMap2D};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;

mod story_quality;
pub(crate) mod story;

pub(crate) const BANNED_TITLE_PHRASES: &[&str] = &[
    "echoes of",
    "chronicles of",
    "legacy of",
    "veil of",
    "whispering",
    "shattered realm",
    "shadow realm",
    "neon nexus",
    "neon abyss",
    "aetheria",
    "fragment of signal",
    "signal lost",
    "forgotten ruins",
    "flopr game",
    "untitled",
    "showcase",
    "tech demo",
    "prototype",
    "эхо ",
    "хроники ",
    "наследие ",
    "завеса ",
    "по ту сторону",
    "обрывок сигнала",
    "фрагмент сигнала",
    "осколки ",
    "шёпот ",
    "шепот ",
    "забытый архипелаг",
    "тихий горизонт",
    "витрина",
    "прототип",
];

pub(crate) const EXTRA_CLICHE_PATTERNS: &[&str] = &[
    "abyssal",
    "aether",
    "cybernetic",
    "неоновый",
    "тени прошлого",
    "древняя аномалия",
];

pub(crate) const BANNED_CHARACTER_NAMES: &[&str] = &[
    "elara",
    "kaelen",
    "lyra",
    "aria",
    "zephyr",
    "orion",
    "thoren",
    "isolde",
    "элара",
    "каэлен",
    "лира",
    "зефир",
];

pub(crate) fn narrative_cliche_matches(corpus_lower: &str) -> std::collections::BTreeSet<&'static str> {
    let mut matched = std::collections::BTreeSet::new();
    for &pat in BANNED_TITLE_PHRASES
        .iter()
        .chain(EXTRA_CLICHE_PATTERNS.iter())
        .chain(BANNED_CHARACTER_NAMES.iter())
    {
        if corpus_lower.contains(pat) {
            matched.insert(pat.trim());
        }
    }
    matched
}

fn default_max_words() -> usize {
    26
}

fn default_expected_traversals() -> f32 {
    2.0
}

fn default_player_hp() -> f32 {
    100.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TitleCandidate {
    pub title: String,
    pub typicality: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StoryAct {
    pub name: String,
    pub summary: String,
    pub goal: String,
    pub obstacle: String,
    pub cost: String,
    pub core_verb: String,
    pub world_change: String,
    pub outcomes: Vec<story::Outcome>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterVoice {
    pub name: String,
    pub role: String,
    pub voice_rules: String,
    pub subtext: String,
    #[serde(default = "default_max_words")]
    pub max_words: usize,
}

impl Default for CharacterVoice {
    fn default() -> Self {
        Self {
            name: String::new(),
            role: String::new(),
            voice_rules: String::new(),
            subtext: String::new(),
            max_words: default_max_words(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StoryBibleSpec {
    pub title: String,
    pub title_from_user: bool,
    pub title_candidates: Vec<TitleCandidate>,
    pub genre_tone: String,
    pub premise: String,
    pub ending_hook: String,
    pub central_conflict: String,
    pub grounded_details: Vec<String>,
    pub acts: Vec<StoryAct>,
    pub characters: Vec<CharacterVoice>,
    pub forbidden_cliches: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PacingPhase {
    pub name: String,
    pub scene_path: String,
    pub primary_verb: String,
    pub tension: f32,
    pub target_minutes: f32,
    pub rule_breaker: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TraversalSpec {
    pub move_speed: f32,
    pub sprint_speed: f32,
    pub playable_span: f32,
    #[serde(default = "default_expected_traversals")]
    pub expected_traversals: f32,
}

impl Default for TraversalSpec {
    fn default() -> Self {
        Self {
            move_speed: 5.0,
            sprint_speed: 7.0,
            playable_span: 60.0,
            expected_traversals: default_expected_traversals(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnemyArchetypeSpec {
    pub name: String,
    pub hp: f32,
    pub dps: f32,
    pub count_in_run: u32,
    pub is_boss: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CombatPacingSpec {
    #[serde(default = "default_player_hp")]
    pub player_hp: f32,
    pub player_dps: f32,
    pub enemies: Vec<EnemyArchetypeSpec>,
}

impl Default for CombatPacingSpec {
    fn default() -> Self {
        Self {
            player_hp: default_player_hp(),
            player_dps: 10.0,
            enemies: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EconomyCurrencySpec {
    pub name: String,
    pub start_amount: f32,
    pub earn_per_minute: f32,
    pub first_sink_cost: f32,
    pub total_sink_cost: f32,
    pub hard_gate_minutes: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EconomyPacingSpec {
    pub currencies: Vec<EconomyCurrencySpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProgressionNodeSpec {
    pub path: String,
    pub requires_flags: Vec<String>,
    pub grants_flags: Vec<String>,
    pub next_scenes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProgressionGraphSpec {
    pub start_scene: String,
    pub victory_flags: Vec<String>,
    pub scenes: Vec<ProgressionNodeSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PacingSpec {
    pub target_playtime_minutes: f32,
    pub phases: Vec<PacingPhase>,
    pub traversal: TraversalSpec,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat: Option<CombatPacingSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub economy: Option<EconomyPacingSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progression_graph: Option<ProgressionGraphSpec>,
}

fn contains_banned_title(raw: &str) -> Option<&'static str> {
    let lower = raw.trim().to_ascii_lowercase();
    let lower_utf = raw.trim().to_lowercase();
    for &pat in BANNED_TITLE_PHRASES {
        if lower.contains(pat) || lower_utf.contains(pat) {
            return Some(pat.trim());
        }
    }
    None
}

fn contains_banned_character(raw: &str) -> Option<&'static str> {
    let lower = raw.trim().to_lowercase();
    for &name in BANNED_CHARACTER_NAMES {
        if lower.split_whitespace().any(|w| w.trim_matches(|c: char| !c.is_alphanumeric()) == name) {
            return Some(name);
        }
    }
    None
}

pub(crate) fn validate_story_bible(spec: &StoryBibleSpec) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    story_quality::validate(spec, &mut errors, &mut warnings);
    story::validate_bindings(spec, &mut errors, &mut warnings);

    for ch in &spec.characters {
        if let Some(bad) = contains_banned_character(&ch.name) {
            errors.push(format!(
                "Character '{}' uses stock AI name '{bad}'; replace with a grounded setting-specific name",
                ch.name
            ));
        }
        if ch.max_words > 45 {
            warnings.push(format!(
                "Character '{}' max_words={} risks verbose AI dialogue dumps (target <= 30)",
                ch.name, ch.max_words
            ));
        }
        if ch.voice_rules.trim().is_empty() {
            warnings.push(format!(
                "Character '{}' has empty voice_rules (characters risk collapsing into identical tone)",
                ch.name
            ));
        }
    }

    (errors, warnings)
}

pub(crate) fn execute_set_story_bible(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let root = runtime
        .world
        .project_root
        .as_ref()
        .ok_or_else(|| String::from("No project loaded"))?
        .clone();

    let spec: StoryBibleSpec = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid story_bible spec: {e}"))?;

    let (errors, warnings) = validate_story_bible(&spec);
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }

    let ron_text = ron::ser::to_string_pretty(&spec, Default::default())
        .map_err(|e| format!("Failed to serialize story_bible.ron: {e}"))?;
    let out_path = root.join("story_bible.ron");
    fs::write(&out_path, ron_text).map_err(|e| e.to_string())?;

    let sync_name = args
        .get("sync_project_name")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if sync_name && let Some(cfg) = runtime.world.project_config.as_mut() {
        cfg.name = spec.title.clone();
        runtime.world.save_project_config().map_err(|e| e.to_string())?;
    }

    Ok((
        json!({
            "saved_path": out_path.display().to_string(),
            "story_bible": spec,
            "warnings": warnings,
        }),
        None,
    ))
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PacingAnalysis {
    pub warnings: Vec<String>,
    pub blockers: Vec<String>,
    pub cross_map_seconds: f32,
    pub total_traversal_minutes: f32,
    pub total_combat_minutes: f32,
    pub estimated_median_minutes: f32,
    pub estimated_speedrun_minutes: f32,
    pub estimated_cautious_minutes: f32,
    pub collapse_ratio: f32,
    pub distinct_verbs: usize,
    pub tension_spread: f32,
    pub unreachable_scenes: Vec<String>,
    pub missing_scene_files: Vec<String>,
    pub missing_victory_flags: Vec<String>,
    pub enemy_ttk_breakdown: Vec<Value>,
    pub economy_breakdown: Vec<Value>,
}

fn lcg_next(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((*state >> 33) as f32) / (u32::MAX as f32)
}

fn analyze_progression_graph(
    graph: &ProgressionGraphSpec,
    phases: &[PacingPhase],
    project_root: Option<&Path>,
    blockers: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut missing_files = Vec::new();
    let mut node_map: BTreeMap<String, &ProgressionNodeSpec> = BTreeMap::new();
    for node in &graph.scenes {
        let p = node.path.trim().replace('\\', "/");
        if !p.is_empty() {
            if node_map.insert(p.clone(), node).is_some() {
                blockers.push(format!("Duplicate progression scene '{p}'"));
            }
            if let Some(root) = project_root
                && !root.join(&p).is_file()
                && !missing_files.contains(&p)
            {
                missing_files.push(p);
            }
        }
    }
    for ph in phases {
        let p = ph.scene_path.trim().replace('\\', "/");
        if !p.is_empty()
            && let Some(root) = project_root
            && !root.join(&p).is_file()
            && !missing_files.contains(&p)
        {
            missing_files.push(p);
        }
    }

    let start = graph.start_scene.trim().replace('\\', "/");
    if start.is_empty() {
        blockers.push(String::from("progression_graph.start_scene is empty"));
        return (Vec::new(), missing_files, graph.victory_flags.clone());
    }
    if let Some(root) = project_root
        && !root.join(&start).is_file()
        && !missing_files.contains(&start)
    {
        missing_files.push(start.clone());
    }

    if !node_map.contains_key(&start) {
        blockers.push(format!("Unknown progression start scene '{start}'"));
    }
    for (path, node) in &node_map {
        for next in &node.next_scenes {
            if !node_map.contains_key(&next.trim().replace('\\', "/")) {
                blockers.push(format!("Unknown progression link '{path}' -> '{next}'"));
            }
        }
    }

    // A route may revisit a scene with new keys, but cannot borrow keys from another route.
    let victory: BTreeSet<_> = graph.victory_flags.iter().map(|s| s.trim())
        .filter(|s| !s.is_empty()).collect();
    let relevant: HashSet<_> = node_map.values().flat_map(|n| &n.requires_flags)
        .map(|s| s.trim()).chain(victory.iter().copied()).collect();
    let mut reachable = BTreeSet::new();
    let mut collected = BTreeSet::new();
    let mut won = victory.is_empty();
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([(start, BTreeSet::new())]);
    while let Some((path, mut flags)) = queue.pop_front() {
        let Some(node) = node_map.get(&path) else { continue };
        if node.requires_flags.iter().any(|f| !flags.contains(f.trim())) {
            continue;
        }
        flags.extend(node.grants_flags.iter().map(|s| s.trim())
            .filter(|s| !s.is_empty() && relevant.contains(s)));
        if !seen.insert((path.clone(), flags.clone())) {
            continue;
        }
        if seen.len() > 32_768 {
            blockers.push("Progression analysis incomplete: exceeded 32768 scene/flag states".into());
            return (Vec::new(), missing_files, Vec::new());
        }
        reachable.insert(path);
        collected.extend(flags.iter().copied());
        won |= victory.is_subset(&flags);
        if won && reachable.len() == node_map.len() {
            break;
        }
        for next in &node.next_scenes {
            queue.push_back((next.trim().replace('\\', "/"), flags.clone()));
        }
    }

    let unreachable: Vec<String> = node_map
        .keys()
        .filter(|k| !reachable.contains(*k))
        .cloned()
        .collect();
    if !unreachable.is_empty() {
        blockers.push(format!(
            "Unreachable scenes in progression_graph (check requires_flags/next_scenes): {}",
            unreachable.join(", ")
        ));
    }

    let missing_victory: Vec<String> = graph
        .victory_flags
        .iter()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty() && !collected.contains(f.as_str()))
        .collect();
    if !missing_victory.is_empty() {
        blockers.push(format!(
            "Victory flags cannot be reached in progression_graph: {}",
            missing_victory.join(", ")
        ));
    } else if !won {
        blockers.push("Victory flags cannot be collected together on any one route".into());
    }
    if !missing_files.is_empty() {
        warnings.push(format!(
            "Referenced scene files not yet created on disk: {}",
            missing_files.join(", ")
        ));
    }

    (unreachable, missing_files, missing_victory)
}

pub(crate) fn analyze_pacing_spec(
    spec: &PacingSpec,
    project_root: Option<&Path>,
    runs: usize,
) -> PacingAnalysis {
    let mut warnings = Vec::new();
    let mut blockers = Vec::new();
    let target = spec.target_playtime_minutes.max(0.1);

    let mut verbs = HashSet::new();
    let mut min_t = f32::INFINITY;
    let mut max_t = 0.0_f32;
    let mut phase_sum = 0.0_f32;
    let mut rule_breakers = 0usize;
    for ph in &spec.phases {
        let v = ph.primary_verb.trim().to_lowercase();
        if !v.is_empty() {
            verbs.insert(v);
        }
        let t = ph.tension.clamp(0.0, 1.0);
        min_t = min_t.min(t);
        max_t = max_t.max(t);
        phase_sum += ph.target_minutes.max(0.0);
        if !ph.rule_breaker.trim().is_empty() {
            rule_breakers += 1;
        }
    }
    let tension_spread = if spec.phases.is_empty() {
        0.0
    } else {
        (max_t - min_t).max(0.0)
    };
    if target >= 8.0 && spec.phases.len() < 3 {
        warnings.push(format!(
            "Target playtime {:.1}m has only {} phase(s); structure >= 3 phases to sustain pacing",
            target,
            spec.phases.len()
        ));
    }
    if spec.phases.len() >= 3 && tension_spread < 0.20 {
        warnings.push(format!(
            "Flat tension-release curve (spread {:.2} < 0.20): alternate peaks and recovery valleys",
            tension_spread
        ));
    }
    if target >= 8.0 && verbs.len() < 2 {
        warnings.push(String::from(
            "Single-verb gameplay loop: introduce >= 2 distinct primary_verb modes across phases",
        ));
    }
    if target >= 10.0 && rule_breakers == 0 {
        warnings.push(String::from(
            "Zero rule_breaker shifts across phases: later minutes risk becoming repetitive",
        ));
    }
    if !spec.phases.is_empty() && (phase_sum < target * 0.65 || phase_sum > target * 1.45) {
        warnings.push(format!(
            "Sum of phase target_minutes ({phase_sum:.1}m) diverges from target_playtime_minutes ({target:.1}m)"
        ));
    }

    let walk = spec.traversal.move_speed.max(0.01);
    let sprint = spec.traversal.sprint_speed.max(walk);
    let span = spec.traversal.playable_span.max(0.0);
    let cross_map_seconds = span / walk;
    let total_traversal_minutes =
        (cross_map_seconds * spec.traversal.expected_traversals.max(0.5)) / 60.0;
    if target >= 10.0 && cross_map_seconds < 12.0 {
        warnings.push(format!(
            "Tiny traversal scale: playable_span {span:.1} at move_speed {walk:.1} crosses in {cross_map_seconds:.1}s (high risk of 40m -> 4m collapse)"
        ));
    }

    let mut enemy_ttk_breakdown = Vec::new();
    let mut base_combat_seconds = 0.0_f32;
    if let Some(combat) = &spec.combat {
        let dps = combat.player_dps.max(0.01);
        for e in &combat.enemies {
            let ttk = e.hp.max(0.0) / dps;
            let total_e = ttk * e.count_in_run as f32;
            base_combat_seconds += total_e;
            if !e.is_boss && ttk < 0.75 {
                warnings.push(format!(
                    "Enemy '{}' dies in {ttk:.2}s (< 0.75s): encounters will evaporate instantly",
                    e.name
                ));
            } else if e.is_boss && ttk < 4.0 {
                warnings.push(format!(
                    "Boss '{}' TTK is only {ttk:.1}s (< 4.0s): boss encounter lacks tension",
                    e.name
                ));
            } else if !e.is_boss && ttk > 25.0 {
                warnings.push(format!(
                    "Enemy '{}' TTK is {ttk:.1}s (> 25s): bullet-sponge monotony risk",
                    e.name
                ));
            }
            enemy_ttk_breakdown.push(json!({
                "name": e.name,
                "hp": e.hp,
                "count_in_run": e.count_in_run,
                "is_boss": e.is_boss,
                "ttk_seconds": (ttk * 100.0).round() / 100.0,
                "total_seconds": (total_e * 100.0).round() / 100.0,
            }));
        }
    }
    let total_combat_minutes = base_combat_seconds / 60.0;

    let mut economy_breakdown = Vec::new();
    let mut max_econ_minutes = 0.0_f32;
    if let Some(econ) = &spec.economy {
        for cur in &econ.currencies {
            let earn = cur.earn_per_minute.max(0.001);
            let min_to_first = (cur.first_sink_cost - cur.start_amount).max(0.0) / earn;
            let min_to_cap = (cur.total_sink_cost - cur.start_amount).max(0.0) / earn;
            max_econ_minutes = max_econ_minutes.max(min_to_cap + cur.hard_gate_minutes.max(0.0));
            if cur.first_sink_cost > 0.0 && cur.start_amount >= cur.first_sink_cost {
                warnings.push(format!(
                    "Currency '{}' starts with {} >= first_sink_cost {}: player buys upgrades before gameplay",
                    cur.name, cur.start_amount, cur.first_sink_cost
                ));
            }
            if cur.total_sink_cost > 0.0 && min_to_cap < target * 0.35 && target >= 6.0 {
                warnings.push(format!(
                    "Currency '{}' caps all sinks in ~{min_to_cap:.1}m (< 35% of {target:.1}m target): late game loses reward tension",
                    cur.name
                ));
            }
            economy_breakdown.push(json!({
                "name": cur.name,
                "minutes_to_first_sink": (min_to_first * 100.0).round() / 100.0,
                "minutes_to_cap": (min_to_cap * 100.0).round() / 100.0,
                "hard_gate_minutes": cur.hard_gate_minutes,
            }));
        }
    }

    let sample_runs = runs.max(30);
    let mut rng_state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut speedrun_samples = Vec::with_capacity(sample_runs);
    let mut avg_samples = Vec::with_capacity(sample_runs);
    let mut cautious_samples = Vec::with_capacity(sample_runs);
    let sprint_ratio = (walk / sprint).clamp(0.45, 1.0);

    for _ in 0..sample_runs {
        let jitter_a = 0.85 + lcg_next(&mut rng_state) * 0.30;
        let jitter_b = 0.85 + lcg_next(&mut rng_state) * 0.30;
        let trav_base = total_traversal_minutes;
        let comb_base = total_combat_minutes;
        let non_combat_phase = (phase_sum - trav_base - comb_base).max(0.0) * 0.65;

        let sp_trav = trav_base * (sprint_ratio * 0.75 + 0.15) * jitter_a;
        let sp_comb = comb_base * 0.68 * jitter_b;
        let sp_econ = max_econ_minutes * 0.65;
        let sp_total = (sp_trav + sp_comb + non_combat_phase * 0.55).max(sp_econ.min(target * 0.75));
        speedrun_samples.push(sp_total);

        let av_trav = trav_base * (0.70 + 0.30 * sprint_ratio) * jitter_a;
        let av_comb = comb_base * 1.05 * jitter_b;
        let av_total = (av_trav + av_comb + non_combat_phase).max(max_econ_minutes * 0.85);
        avg_samples.push(av_total);

        let ca_trav = trav_base * 1.28 * jitter_a;
        let ca_comb = comb_base * 1.45 * jitter_b;
        let ca_total = (ca_trav + ca_comb + non_combat_phase * 1.25).max(max_econ_minutes);
        cautious_samples.push(ca_total);
    }

    speedrun_samples.sort_by(|a, b| a.total_cmp(b));
    avg_samples.sort_by(|a, b| a.total_cmp(b));
    cautious_samples.sort_by(|a, b| a.total_cmp(b));
    let median = |s: &[f32]| s[s.len() / 2];

    let estimated_speedrun_minutes = median(&speedrun_samples);
    let estimated_median_minutes = median(&avg_samples);
    let estimated_cautious_minutes = median(&cautious_samples);
    let collapse_ratio = estimated_median_minutes / target;

    if target >= 8.0 && collapse_ratio < 0.45 {
        warnings.push(format!(
            "Pacing collapse detected: target {target:.1}m simulates to ~{estimated_median_minutes:.1}m median (~{estimated_speedrun_minutes:.1}m speedrun; ratio {collapse_ratio:.2})"
        ));
    } else if target >= 5.0 && collapse_ratio > 1.85 {
        warnings.push(format!(
            "Grind bloat risk: target {target:.1}m simulates to ~{estimated_median_minutes:.1}m median"
        ));
    }

    let (unreachable_scenes, missing_scene_files, missing_victory_flags) =
        if let Some(graph) = &spec.progression_graph {
            analyze_progression_graph(
                graph,
                &spec.phases,
                project_root,
                &mut blockers,
                &mut warnings,
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

    PacingAnalysis {
        warnings,
        blockers,
        cross_map_seconds,
        total_traversal_minutes,
        total_combat_minutes,
        estimated_median_minutes,
        estimated_speedrun_minutes,
        estimated_cautious_minutes,
        collapse_ratio,
        distinct_verbs: verbs.len(),
        tension_spread,
        unreachable_scenes,
        missing_scene_files,
        missing_victory_flags,
        enemy_ttk_breakdown,
        economy_breakdown,
    }
}

pub(crate) fn execute_set_pacing_spec(
    runtime: &EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let root = runtime
        .world
        .project_root
        .as_ref()
        .ok_or_else(|| String::from("No project loaded"))?;

    let spec: PacingSpec = serde_json::from_value(args.clone())
        .map_err(|e| format!("Invalid pacing_spec: {e}"))?;
    if spec.target_playtime_minutes <= 0.0 {
        return Err(String::from("target_playtime_minutes must be > 0.0"));
    }

    let analysis = analyze_pacing_spec(&spec, Some(root), 150);
    if !analysis.blockers.is_empty() {
        return Err(analysis.blockers.join("; "));
    }

    let ron_text = ron::ser::to_string_pretty(&spec, Default::default())
        .map_err(|e| format!("Failed to serialize pacing_spec.ron: {e}"))?;
    let out_path = root.join("pacing_spec.ron");
    fs::write(&out_path, ron_text).map_err(|e| e.to_string())?;

    Ok((
        json!({
            "saved_path": out_path.display().to_string(),
            "pacing_spec": spec,
            "analysis": analysis,
        }),
        None,
    ))
}

fn compute_world_span(world: &EngineWorld) -> f32 {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;
    let mut any = false;

    for (meta, sp, tm, mesh, ter) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&Sprite2D>,
            Option<&TileMap2D>,
            Option<&Mesh3D>,
            Option<&Terrain3D>,
        )>()
        .iter()
    {
        if sp.is_none() && tm.is_none() && mesh.is_none() && ter.is_none() {
            continue;
        }
        let pos = world.world_transform(meta.id).position;
        if let Some(t) = ter {
            let hw = t.width * 0.5;
            let hd = t.depth * 0.5;
            min_x = min_x.min(pos[0] - hw);
            max_x = max_x.max(pos[0] + hw);
            min_z = min_z.min(pos[2] - hd);
            max_z = max_z.max(pos[2] + hd);
            any = true;
        } else if let Some(tilemap) = tm {
            for &(tx, ty) in tilemap.tiles.keys() {
                let wx = pos[0] + tx as f32 * tilemap.tile_size[0];
                let wy = pos[1] + ty as f32 * tilemap.tile_size[1];
                min_x = min_x.min(wx);
                max_x = max_x.max(wx + tilemap.tile_size[0]);
                min_z = min_z.min(wy);
                max_z = max_z.max(wy + tilemap.tile_size[1]);
                any = true;
            }
        } else {
            min_x = min_x.min(pos[0]);
            max_x = max_x.max(pos[0]);
            let second = if mesh.is_some() { pos[2] } else { pos[1] };
            min_z = min_z.min(second);
            max_z = max_z.max(second);
            any = true;
        }
    }
    if !any {
        return 0.0;
    }
    ((max_x - min_x).powi(2) + (max_z - min_z).powi(2)).sqrt()
}

pub(crate) fn collect_script_metrics(root: &Path) -> (usize, usize, Vec<Value>) {
    let scripts_dir = root.join("scripts");
    if !scripts_dir.is_dir() {
        return (0, 0, Vec::new());
    }
    let mut stack = vec![scripts_dir];
    let mut max_lines = 0usize;
    let mut monoliths = 0usize;
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|s| s.to_str()) == Some("rhai")
                && let Ok(src) = fs::read_to_string(&p)
            {
                let lines = src.lines().count();
                max_lines = max_lines.max(lines);
                if lines > 750 {
                    monoliths += 1;
                }
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push(json!({ "path": rel, "lines": lines, "monolithic": lines > 750 }));
            }
        }
    }
    (max_lines, monoliths, files)
}

pub(crate) fn execute_simulate_pacing(
    runtime: &mut EngineRuntime,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let spec: PacingSpec = if let Some(inline) = args.get("pacing_spec") {
        serde_json::from_value(inline.clone())
            .map_err(|e| format!("Invalid inline pacing_spec: {e}"))?
    } else if let Some(root) = &runtime.world.project_root
        && root.join("pacing_spec.ron").is_file()
    {
        let raw = fs::read_to_string(root.join("pacing_spec.ron")).map_err(|e| e.to_string())?;
        ron::from_str(&raw).map_err(|e| format!("Failed to parse pacing_spec.ron: {e}"))?
    } else {
        return Err(String::from(
            "Missing pacing_spec.ron: call set_pacing_spec first or pass 'pacing_spec'",
        ));
    };

    let runs = args.get("runs").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
    let analysis = analyze_pacing_spec(&spec, runtime.world.project_root.as_deref(), runs);
    let actual_world_span = compute_world_span(&runtime.world);

    let (max_script_lines, monolithic_scripts, script_files) = runtime
        .world
        .project_root
        .as_deref()
        .map(collect_script_metrics)
        .unwrap_or((0, 0, Vec::new()));

    let mut chain_results = Vec::new();
    let mut chain_passed = true;
    if let Some(chain) = args.get("multi_scene_chain").and_then(|v| v.as_array()) {
        if runtime.world.playing {
            runtime.stop_play();
        }
        let saved_scene = runtime.world.to_scene_data();
        let saved_path = runtime.world.active_scene_path.clone();
        let dt = args.get("dt").and_then(|v| v.as_f64()).unwrap_or(1.0 / 60.0) as f32;

        let run = chain.iter().enumerate().try_for_each(|(idx, leg)| -> Result<(), String> {
            let scene_rel = leg
                .get("scene_path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("multi_scene_chain[{idx}] missing 'scene_path'"))?;
            let full = runtime.resolve_project_path(scene_rel)?;
            runtime
                .world
                .load_scene_file(full)
                .map_err(|e| e.to_string())?;
            let errors_before = runtime.world.logged_error_count();
            runtime.scripts.reset_runtime();
            runtime.scripts.reload_if_changed(&mut runtime.world);
            runtime.start_play();
            let start_pos = snapshot_positions(&runtime.world);
            let mut tracker = PhaseTracker::default();

            let mut total_frames: u64 = 0;
            let mut active_events: u64 = 0;
            if let Some(steps) = leg.get("steps").and_then(|v| v.as_array()) {
                for step in steps {
                    apply_input_step(&mut runtime.world, step);
                    let f = step
                        .get("frames")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1)
                        .min(18_000_u64.saturating_sub(total_frames));
                    for _ in 0..f {
                        step_and_track(runtime, 1, dt, &mut tracker);
                        if !runtime.world.pending_events.is_empty()
                            || !runtime.world.trigger_enter_events.is_empty()
                            || !runtime.world.trigger_enter_events_3d.is_empty()
                        {
                            active_events += 1;
                        }
                    }
                    total_frames += f;
                }
            } else {
                let f = leg.get("frames").and_then(|v| v.as_u64()).unwrap_or(120).min(18_000);
                for _ in 0..f {
                    step_and_track(runtime, 1, dt, &mut tracker);
                    if !runtime.world.pending_events.is_empty()
                        || !runtime.world.trigger_enter_events.is_empty()
                        || !runtime.world.trigger_enter_events_3d.is_empty()
                    {
                        active_events += 1;
                    }
                }
                total_frames += f;
            }

            let mut leg_failures = Vec::new();
            if let Some(assns) = leg.get("assertions").and_then(|v| v.as_array()) {
                for a in assns {
                    if let Err(err) = eval_single_assertion(
                        runtime,
                        a,
                        &start_pos,
                        &start_pos,
                        &tracker,
                        errors_before,
                    ) {
                        leg_failures.push(err);
                    }
                }
            }
            if runtime.world.logged_error_count() > errors_before
                && !leg_failures.iter().any(|e| e.starts_with("no_error_logs:"))
            {
                leg_failures.push(format!("Runtime error while checking '{scene_rel}'"));
            }
            if !leg_failures.is_empty() {
                chain_passed = false;
            }
            chain_results.push(json!({
                "scene_path": scene_rel,
                "frames": total_frames,
                "simulated_seconds": (total_frames as f32 * dt * 100.0).round() / 100.0,
                "active_events": active_events,
                "passed": leg_failures.is_empty(),
                "failures": leg_failures,
            }));
            runtime.stop_play();
            Ok(())
        });
        runtime.world.load_scene_data(&saved_scene);
        runtime.world.active_scene_path = saved_path;
        runtime.scripts.reset_runtime();
        runtime.scripts.reload_if_changed(&mut runtime.world);
        run?;
    }

    let passed = analysis.blockers.is_empty() && chain_passed;
    Ok((
        json!({
            "passed": passed,
            "target_playtime_minutes": spec.target_playtime_minutes,
            "estimated_median_minutes": (analysis.estimated_median_minutes * 100.0).round() / 100.0,
            "estimated_speedrun_minutes": (analysis.estimated_speedrun_minutes * 100.0).round() / 100.0,
            "estimated_cautious_minutes": (analysis.estimated_cautious_minutes * 100.0).round() / 100.0,
            "collapse_ratio": (analysis.collapse_ratio * 100.0).round() / 100.0,
            "actual_scene_world_span": (actual_world_span * 100.0).round() / 100.0,
            "max_script_lines": max_script_lines,
            "monolithic_scripts": monolithic_scripts,
            "script_files": script_files,
            "analysis": analysis,
            "chain_mode": "independent_scenes",
            "multi_scene_chain": chain_results,
        }),
        None,
    ))
}

#[derive(Default)]
pub(crate) struct DesignAuditMetrics {
    pub story_outcomes: usize,
    pub story_acts: usize,
    pub has_story_bible: bool,
    pub has_pacing_spec: bool,
    pub max_script_lines: usize,
    pub monolithic_scripts: usize,
    pub verbose_dialogue_nodes: usize,
    pub scene_files_count: usize,
    pub pacing_median_minutes: Option<f32>,
    pub progression_unreachable_scenes: usize,
    pub broken_scene_transitions: usize,
}

fn collect_broken_scene_transitions(root: &Path) -> Vec<String> {
    let scripts_dir = root.join("scripts");
    if !scripts_dir.is_dir() {
        return Vec::new();
    }
    let mut stack = vec![scripts_dir];
    let mut broken = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if p.extension().and_then(|s| s.to_str()) != Some("rhai") {
                continue;
            }
            let Ok(src) = fs::read_to_string(&p) else {
                continue;
            };
            let script_rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            for callee in ["transition_to_scene(", "load_scene("] {
                let mut rest = src.as_str();
                while let Some(idx) = rest.find(callee) {
                    let after = rest[idx + callee.len()..].trim_start();
                    if let Some(after_q) = after.strip_prefix('"')
                        && let Some(end_q) = after_q.find('"')
                    {
                        let target = after_q[..end_q].trim();
                        if !target.is_empty() && !target.contains('{') {
                            let ok = root.join(target).is_file()
                                || root.join("scenes").join(target).is_file()
                                || (!target.ends_with(".ron")
                                    && (root.join(format!("{target}.ron")).is_file()
                                        || root
                                            .join("scenes")
                                            .join(format!("{target}.ron"))
                                            .is_file()));
                            if !ok {
                                broken.push(format!("{script_rel} -> {target}"));
                            }
                        }
                    }
                    rest = &rest[idx + callee.len()..];
                }
            }
        }
    }
    broken
}

pub(crate) fn audit_design_and_narrative(
    world: &EngineWorld,
    blockers: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> DesignAuditMetrics {
    let mut m = DesignAuditMetrics::default();

    let mut max_words_by_speaker: HashMap<String, usize> = HashMap::new();
    let Some(root) = &world.project_root else {
        return m;
    };

    let sb_path = root.join("story_bible.ron");
    if sb_path.is_file() {
        m.has_story_bible = true;
        match fs::read_to_string(&sb_path)
            .ok()
            .and_then(|s| ron::from_str::<StoryBibleSpec>(&s).ok())
        {
            Some(sb) => {
                let (sb_errs, sb_warns) = validate_story_bible(&sb);
                blockers.extend(sb_errs);
                warnings.extend(sb_warns);
                m.story_acts = sb.acts.len();
                m.story_outcomes = sb.acts.iter().map(|a| a.outcomes.len()).sum();
                if sb.acts.iter().any(|a| a.outcomes.len() >= 2)
                    && world.ecs.query::<&Dialogue>().iter().next().is_none()
                {
                    warnings.push(String::from(
                        "story_bible.ron defines branching act outcomes, but the scene has zero Dialogue components: wire native Dialogue + dialogue_start/dialogue_choose instead of ad-hoc UI text",
                    ));
                }
                story::audit_dialogues(world, &sb, blockers, warnings);
                for ch in sb.characters {
                    max_words_by_speaker.insert(ch.name.trim().to_lowercase(), ch.max_words.max(1));
                }
            }
            None => blockers.push(String::from("story_bible.ron exists but failed to parse")),
        }
    }

    let ps_path = root.join("pacing_spec.ron");
    if ps_path.is_file() {
        m.has_pacing_spec = true;
        match fs::read_to_string(&ps_path)
            .ok()
            .and_then(|s| ron::from_str::<PacingSpec>(&s).ok())
        {
            Some(ps) => {
                let analysis = analyze_pacing_spec(&ps, Some(root), 120);
                m.pacing_median_minutes = Some((analysis.estimated_median_minutes * 100.0).round() / 100.0);
                m.progression_unreachable_scenes = analysis.unreachable_scenes.len();
                blockers.extend(analysis.blockers);
                warnings.extend(analysis.warnings);
            }
            None => blockers.push(String::from("pacing_spec.ron exists but failed to parse")),
        }
    }

    let (max_lines, monoliths, _) = collect_script_metrics(root);
    m.max_script_lines = max_lines;
    m.monolithic_scripts = monoliths;

    let broken_transitions = collect_broken_scene_transitions(root);
    m.broken_scene_transitions = broken_transitions.len();
    for bt in broken_transitions {
        blockers.push(format!("Broken scene transition target in Rhai script: {bt}"));
    }

    let scenes_dir = root.join("scenes");
    if scenes_dir.is_dir()
        && let Ok(rd) = fs::read_dir(&scenes_dir)
    {
        m.scene_files_count = rd
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("ron"))
            .count();
    }

    for (_meta, dlg) in world.ecs.query::<(&EntityMeta, &Dialogue)>().iter() {
        for node in &dlg.nodes {
            let words = node.text.split_whitespace().count();
            let cap = max_words_by_speaker
                .get(&node.speaker.trim().to_lowercase())
                .copied()
                .unwrap_or(40);
            if words > cap {
                m.verbose_dialogue_nodes += 1;
            }
        }
    }

    m
}

pub(crate) fn tool_definition_set_story_bible() -> Value {
    json!({
        "name": "set_story_bible",
        "description": "For story games, connect the player's actions to consequences. Pick a title from five distinct ideas or preserve a user's explicit title. Include the ending and three distinct physical details.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "title_from_user": { "type": "boolean", "description": "True only when the user explicitly supplied this exact title. No alternatives needed." },
                "title_candidates": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string" },
                            "typicality": { "type": "string" },
                            "note": { "type": "string", "description": "Which playable moment gives this title meaning?" }
                        },
                        "required": ["title"]
                    }
                },
                "genre_tone": { "type": "string" },
                "premise": { "type": "string" },
                "ending_hook": { "type": "string" },
                "central_conflict": { "type": "string" },
                "grounded_details": { "type": "array", "items": { "type": "string" } },
                "acts": story::act_schema(),
                "characters": { "type": "array", "items": { "type": "object", "properties": {
                    "name": {"type":"string"}, "role": {"type":"string"}, "voice_rules": {"type":"string"},
                    "subtext": {"type":"string"}, "max_words": {"type":"integer","minimum":1}
                }}},
                "forbidden_cliches": { "type": "array", "items": { "type": "string" } },
                "sync_project_name": { "type": "boolean" }
            },
            "required": ["title", "ending_hook", "grounded_details"]
        }
    })
}

pub(crate) fn tool_definition_set_pacing_spec() -> Value {
    json!({
        "name": "set_pacing_spec",
        "description": "Define and validate pacing_spec.ron: target_playtime_minutes, multi-phase tension/verb/rule-breaker arc, traversal speed-to-span math, combat TTK archetypes, Sources/Sinks economy, and multi-scene progression_graph reachability.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "target_playtime_minutes": { "type": "number" },
                "phases": { "type": "array", "items": { "type": "object" } },
                "traversal": { "type": "object" },
                "combat": { "type": "object" },
                "economy": { "type": "object" },
                "progression_graph": { "type": "object" }
            },
            "required": ["target_playtime_minutes", "phases", "traversal"]
        }
    })
}

pub(crate) fn tool_definition_simulate_pacing() -> Value {
    json!({
        "name": "simulate_pacing",
        "description": "Run headless Monte-Carlo pacing/combat/economy simulation (speedrunner/average/cautious personas), progression graph reachability, actual scene world-span vs speed check, script modularity audit, and optional multi_scene_chain playtest.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "pacing_spec": { "type": "object" },
                "runs": { "type": "integer" },
                "dt": { "type": "number" },
                "multi_scene_chain": { "type": "array", "items": { "type": "object" }, "description": "Each scene starts independently. Use verify_playtest with scene_is assertions to test real transitions and state carried between scenes." }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::{DialogueNode, EntityData, SceneData};

    fn temp_project_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("flopr_design_{tag}_{nanos}"));
        fs::create_dir_all(dir.join("scenes")).unwrap();
        fs::create_dir_all(dir.join("scripts")).unwrap();
        dir
    }

    #[test]
    fn story_bible_enforces_verbalized_sampling_and_rejects_cliches() {
        let dir = temp_project_dir("sb");
        let mut rt = EngineRuntime::new();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "TempProj" }),
                None,
            )
            .ok
        );

        let bad_vs = json!({
            "title": "Rust & Salt",
            "title_candidates": [
                { "title": "Rust & Salt", "typicality": "low" },
                { "title": "Lockbox Pier", "typicality": "low" }
            ],
            "ending_hook": "Flood the lower lock to save the harbor.",
            "grounded_details": ["brass pressure gauge", "tarred dock pilings", "brine stain"]
        });
        let err = execute_set_story_bible(&mut rt, &bad_vs).unwrap_err();
        assert!(err.contains("at least 5"), "unexpected err: {err}");

        let bad_cliche = json!({
            "title": "Echoes of Aetheria",
            "title_candidates": [
                { "title": "Echoes of Aetheria" },
                { "title": "Tide Gauge 04" },
                { "title": "Saltwater Fuse" },
                { "title": "Lockkeeper's Key" },
                { "title": "Dockside Valve" }
            ],
            "ending_hook": "Lower the floodgate before dawn.",
            "grounded_details": ["cracked sightglass", "grease-stained rag", "iron bollard"],
            "characters": [{ "name": "Elara", "voice_rules": "curt" }]
        });
        let err_cliche = execute_set_story_bible(&mut rt, &bad_cliche).unwrap_err();
        assert!(err_cliche.contains("cliché") || err_cliche.contains("stock AI name"));

        let good = json!({
            "title": "Tide Gauge 04",
            "title_candidates": [
                { "title": "The Brass Valve", "typicality": "high" },
                { "title": "Pier Six Shift", "typicality": "medium" },
                { "title": "Brine & Rivets", "typicality": "medium" },
                { "title": "Tide Gauge 04", "typicality": "low" },
                { "title": "Drydock Switchboard", "typicality": "low" }
            ],
            "genre_tone": "gritty maritime clockwork",
            "ending_hook": "Manual crank seals Sector C while leaving the outer tugboat adrift.",
            "central_conflict": "Keep pumps online with half the fuses blown.",
            "grounded_details": ["salt crust on brass relays", "oil slick under gantry 2", "stamped dock pass #19"],
            "characters": [{ "name": "Marek Holt", "voice_rules": "clipped shift-log jargon", "max_words": 20 }]
        });
        let (res, _) = execute_set_story_bible(&mut rt, &good).unwrap();
        assert_eq!(res["story_bible"]["title"], "Tide Gauge 04");
        assert!(dir.join("story_bible.ron").is_file());
        assert_eq!(
            rt.world.project_config.as_ref().unwrap().name,
            "Tide Gauge 04"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pacing_spec_catches_collapse_ttk_economy_and_unreachable_scenes() {
        let dir = temp_project_dir("pace");
        fs::write(dir.join("scenes/hub.ron"), "(name:\"Hub\",entities:[])").unwrap();
        fs::write(dir.join("scenes/vault.ron"), "(name:\"Vault\",entities:[])").unwrap();

        let mut rt = EngineRuntime::new();
        rt.world.project_root = Some(dir.clone());

        let args = json!({
            "target_playtime_minutes": 40.0,
            "phases": [
                {
                    "name": "OnlyPhase",
                    "scene_path": "scenes/hub.ron",
                    "primary_verb": "walk",
                    "tension": 0.5,
                    "target_minutes": 5.0
                }
            ],
            "traversal": {
                "move_speed": 10.0,
                "sprint_speed": 14.0,
                "playable_span": 50.0,
                "expected_traversals": 1.0
            },
            "combat": {
                "player_hp": 100.0,
                "player_dps": 40.0,
                "enemies": [
                    { "name": "Drone", "hp": 10.0, "dps": 2.0, "count_in_run": 6, "is_boss": false },
                    { "name": "Boss", "hp": 40.0, "dps": 8.0, "count_in_run": 1, "is_boss": true }
                ]
            },
            "economy": {
                "currencies": [{
                    "name": "Scrap",
                    "start_amount": 20.0,
                    "earn_per_minute": 25.0,
                    "first_sink_cost": 15.0,
                    "total_sink_cost": 100.0
                }]
            },
            "progression_graph": {
                "start_scene": "scenes/hub.ron",
                "victory_flags": ["generator_lit"],
                "scenes": [
                    { "path": "scenes/hub.ron", "next_scenes": ["scenes/vault.ron"] },
                    { "path": "scenes/vault.ron", "requires_flags": ["missing_key"], "grants_flags": ["generator_lit"] }
                ]
            }
        });

        let err = execute_set_pacing_spec(&rt, &args).unwrap_err();
        assert!(err.contains("Unreachable"), "{err}");
        assert!(err.contains("Victory flags"), "{err}");

        let reachable_args = json!({
            "target_playtime_minutes": 40.0,
            "phases": args["phases"],
            "traversal": args["traversal"],
            "combat": args["combat"],
            "economy": args["economy"],
            "progression_graph": {
                "start_scene": "scenes/hub.ron",
                "victory_flags": ["generator_lit"],
                "scenes": [
                    { "path": "scenes/hub.ron", "grants_flags": ["vault_key"], "next_scenes": ["scenes/vault.ron"] },
                    { "path": "scenes/vault.ron", "requires_flags": ["vault_key"], "grants_flags": ["generator_lit"] }
                ]
            }
        });
        let (out, _) = execute_set_pacing_spec(&rt, &reachable_args).unwrap();
        let warnings = out["analysis"]["warnings"].as_array().unwrap();
        let joined: String = warnings
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("Tiny traversal scale"), "{joined}");
        assert!(joined.contains("evaporate instantly"), "{joined}");
        assert!(joined.contains("Pacing collapse detected"), "{joined}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn simulate_pacing_runs_personas_and_multi_scene_chain() {
        let dir = temp_project_dir("sim");
        let s1 = SceneData {
            name: String::from("Dock"),
            entities: vec![EntityData::new_empty(1, "Spawner")],
            ..Default::default()
        };
        let s2 = SceneData {
            name: String::from("Lock"),
            entities: vec![EntityData::new_empty(2, "Valve")],
            ..Default::default()
        };
        fs::write(dir.join("scenes/dock.ron"), ron::ser::to_string_pretty(&s1, Default::default()).unwrap()).unwrap();
        fs::write(dir.join("scenes/lock.ron"), ron::ser::to_string_pretty(&s2, Default::default()).unwrap()).unwrap();

        let mut rt = EngineRuntime::new();
        rt.world.project_root = Some(dir.clone());
        rt.world.load_scene_data(&s1);

        let args = json!({
            "pacing_spec": {
                "target_playtime_minutes": 12.0,
                "phases": [
                    { "name": "Arrival", "scene_path": "scenes/dock.ron", "primary_verb": "scout", "tension": 0.2, "target_minutes": 4.0 },
                    { "name": "Infiltration", "scene_path": "scenes/dock.ron", "primary_verb": "repair", "tension": 0.6, "target_minutes": 4.0, "rule_breaker": "flood_rising" },
                    { "name": "Lockdown", "scene_path": "scenes/lock.ron", "primary_verb": "escape", "tension": 0.9, "target_minutes": 4.0 }
                ],
                "traversal": { "move_speed": 4.0, "sprint_speed": 6.0, "playable_span": 160.0, "expected_traversals": 3.0 }
            },
            "runs": 60,
            "multi_scene_chain": [
                { "scene_path": "scenes/dock.ron", "frames": 10, "assertions": [{ "type": "exists", "entity": "Spawner", "expected": true }, { "type": "no_error_logs" }] },
                { "scene_path": "scenes/lock.ron", "frames": 10, "assertions": [{ "type": "exists", "entity": "Valve", "expected": true }, { "type": "no_error_logs" }] }
            ]
        });

        let (res, _) = execute_simulate_pacing(&mut rt, &args).unwrap();
        assert_eq!(res["passed"], true);
        let sp = res["estimated_speedrun_minutes"].as_f64().unwrap();
        let md = res["estimated_median_minutes"].as_f64().unwrap();
        let ca = res["estimated_cautious_minutes"].as_f64().unwrap();
        assert!(sp <= md && md <= ca, "persona ordering broken: {sp} <= {md} <= {ca}");
        assert_eq!(res["multi_scene_chain"].as_array().unwrap().len(), 2);
        assert!(rt.world.find_id_by_name("Spawner").is_some(), "original scene should be restored");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_design_flags_monoliths_verbose_dialogue_and_broken_transitions() {
        let dir = temp_project_dir("audit");
        fs::write(dir.join("scenes/main.ron"), "(name:\"Main\",entities:[])").unwrap();
        let long_script: String = (0..780).map(|i| format!("let x{i} = {i};\n")).collect();
        fs::write(dir.join("scripts/monolith.rhai"), format!("{long_script}\nfn go() {{ transition_to_scene(\"scenes/ghost_level.ron\", 0.3); }}\n")).unwrap();
        let mut rt = EngineRuntime::new();
        rt.world.project_root = Some(dir.clone());
        let mut npc = EntityData::new_empty(0, "Dockmaster");
        let long_line = (0..55).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ");
        npc.dialogue = Some(Dialogue {
            start_node: String::from("n0"),
            nodes: vec![DialogueNode { id: String::from("n0"), speaker: String::from("Dockmaster"), text: long_line, ..Default::default() }],
            ..Default::default()
        });
        rt.world.spawn_from_data(npc);

        let mut blockers = Vec::new();
        let mut warnings = Vec::new();
        let m = audit_design_and_narrative(&rt.world, &mut blockers, &mut warnings);
        assert_eq!(m.monolithic_scripts, 1);
        assert_eq!(m.verbose_dialogue_nodes, 1);
        assert_eq!(m.broken_scene_transitions, 1);
        assert!(blockers.iter().any(|b| b.contains("ghost_level.ron")));
        assert!(!warnings.iter().any(|w| w.contains("monolithic")));
        assert!(!warnings.iter().any(|w| w.contains("Verbose dialogue node")));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_design_flags_branching_outcomes_without_dialogue_component() {
        let dir = temp_project_dir("branch_no_dialogue");
        let mut rt = EngineRuntime::new_headless();
        rt.world.project_root = Some(dir.clone());
        let sb_args = json!({
            "title": "Одно место",
            "title_candidates": [
                { "title": "Одно место", "note": "В лодке помещается только один пассажир" },
                { "title": "Врач или скрипач", "note": "Выбор у причала" },
                { "title": "До рассвета", "note": "Врач должен успеть до рассвета" },
                { "title": "Пустой причал", "note": "Оставшийся смотрит вслед" },
                { "title": "Фонарь на корме", "note": "Лодка уходит в темноту" }
            ],
            "central_conflict": "В лодке одно место",
            "ending_hook": "Уехавший спасает село или играет бал",
            "grounded_details": ["мокрый канат", "одно весло", "красная корма"],
            "acts": [{
                "name": "Переправа",
                "goal": "Перевезти пассажира",
                "obstacle": "В лодке одно место",
                "cost": "Второй останется на берегу",
                "core_verb": "Выбрать",
                "world_change": "Лодка отчаливает к другому берегу",
                "outcomes": [
                    { "id": "doc", "checks": [{ "type": "global_equals", "key": "choice", "value": 1 }] },
                    { "id": "fiddler", "checks": [{ "type": "global_equals", "key": "choice", "value": 2 }] }
                ]
            }]
        });
        execute_set_story_bible(&mut rt, &sb_args).unwrap();

        let mut blockers = Vec::new();
        let mut warnings = Vec::new();
        audit_design_and_narrative(&rt.world, &mut blockers, &mut warnings);
        assert!(
            warnings.iter().any(|w| w.contains("zero Dialogue components")),
            "expected warning for missing Dialogue component, got {warnings:?}"
        );

        let mut npc = EntityData::new_empty(0, "Boatman");
        npc.dialogue = Some(Dialogue {
            start_node: String::from("ask"),
            nodes: vec![DialogueNode {
                id: String::from("ask"),
                speaker: String::from("Лодочник"),
                text: String::from("Кого везём?"),
                ..Default::default()
            }],
            ..Default::default()
        });
        rt.world.spawn_from_data(npc);

        blockers.clear();
        warnings.clear();
        audit_design_and_narrative(&rt.world, &mut blockers, &mut warnings);
        assert!(
            !warnings.iter().any(|w| w.contains("zero Dialogue components")),
            "unexpected missing-Dialogue warning once Dialogue exists: {warnings:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
