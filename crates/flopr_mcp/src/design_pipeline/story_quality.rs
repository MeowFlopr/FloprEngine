use super::{StoryBibleSpec, contains_banned_title};
use std::collections::HashSet;

fn words(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn idea(text: &str) -> String {
    let mut tokens: Vec<_> = text.split_whitespace().collect();
    if let Some(last) = tokens.last_mut() {
        *last = last.trim_end_matches(char::is_numeric);
    }
    tokens.retain(|s| !s.is_empty());
    tokens.sort_unstable();
    tokens.join(" ")
}

fn has_content(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
        && !matches!(
            words(text).as_str(),
            "todo" | "tbd" | "placeholder" | "заглушка"
        )
}

pub(super) fn validate(
    spec: &StoryBibleSpec,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let title = words(&spec.title);
    if title.is_empty() {
        errors.push("story_bible.title must contain a word or number".into());
    }
    if !spec.title_from_user {
        if let Some(pat) = contains_banned_title(&spec.title) {
            errors.push(format!(
                "Title '{}' matches cliché/placeholder '{pat}'",
                spec.title
            ));
        }
        let ideas: HashSet<_> = spec
            .title_candidates
            .iter()
            .map(|c| idea(&words(&c.title)))
            .filter(|s| !s.is_empty())
            .collect();
        if ideas.len() < 5 {
            errors.push(format!(
                "Provide at least 5 distinct title_candidates (got {} ideas). Try an action, a line of dialogue, an object, a rule and a consequence. Renumbering or reordering is not a new idea.",
                ideas.len()
            ));
        }
        match spec
            .title_candidates
            .iter()
            .find(|c| words(&c.title) == title)
        {
            None => errors.push("Choose the title from title_candidates".into()),
            Some(c) if c.note.trim().is_empty() => warnings.push(
                "Explain in the chosen title's note which playable moment gives it meaning".into(),
            ),
            _ => {}
        }
    }

    let padded = format!(" {title} ");
    for banned in &spec.forbidden_cliches {
        let phrase = words(banned);
        if !phrase.is_empty() && padded.contains(&format!(" {phrase} ")) {
            let issue = format!("Title contains project forbidden_cliches entry '{banned}'");
            if spec.title_from_user {
                warnings.push(issue);
            } else {
                errors.push(issue);
            }
        }
    }
    if !has_content(&spec.ending_hook) {
        errors.push(
            "story_bible.ending_hook must describe the final action and its consequence".into(),
        );
    }
    let details: HashSet<_> = spec
        .grounded_details
        .iter()
        .filter(|s| has_content(s))
        .map(|s| idea(&words(s)))
        .collect();
    if details.len() < 3 {
        errors.push(
            "story_bible.grounded_details requires at least 3 distinct physical details".into(),
        );
    }
    if !has_content(&spec.central_conflict) {
        warnings.push("story_bible.central_conflict is missing. What prevents the player from reaching their goal?".into());
    }
    if spec.acts.is_empty() {
        warnings.push(
            "No story acts. Describe what the player does and how it changes the world.".into(),
        );
    }
    for (index, act) in spec.acts.iter().enumerate() {
        if !has_content(&act.core_verb) || !has_content(&act.world_change) {
            warnings.push(format!(
                "acts[{index}] needs a core_verb and an observable world_change"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_pipeline::validate_story_bible;
    use serde_json::json;

    #[test]
    fn rejects_numbered_variants_and_repeated_details() {
        let spec = serde_json::from_value(json!({
            "title":"Game 42", "ending_hook":".", "grounded_details":["x","X!"," x "],
            "title_candidates":[{"title":"Game 0"},{"title":"Game 1"},{"title":"Game 2"},
                                {"title":"Game 3"},{"title":"Game 4"}]
        }))
        .unwrap();
        let errors = validate_story_bible(&spec).0.join(" ");
        for field in [
            "title_candidates",
            "ending_hook",
            "grounded_details",
            "Choose",
        ] {
            assert!(errors.contains(field), "{errors}");
        }
    }

    #[test]
    fn respects_user_title_and_checks_project_bans_on_word_boundaries() {
        let mut spec: StoryBibleSpec = serde_json::from_value(json!({
            "title":"Поверх голоса", "ending_hook":"Стереть запись для вызова дрезины",
            "grounded_details":["треснувшая пломба","катушка с лентой","лист отправлений"],
            "title_candidates":[{"title":"Поверх голоса"},{"title":"До первого звонка"},
                {"title":"Не стирай"},{"title":"Обратный ход"},{"title":"Вторая сторона"}],
            "forbidden_cliches":["верх"]
        }))
        .unwrap();
        assert!(validate_story_bible(&spec).0.is_empty());
        spec.forbidden_cliches.push("ПОВЕРХ — голоса".into());
        assert!(
            validate_story_bible(&spec)
                .0
                .iter()
                .any(|e| e.contains("forbidden_cliches"))
        );
        spec.title_from_user = true;
        spec.title_candidates.clear();
        let (errors, warnings) = validate_story_bible(&spec);
        assert!(errors.is_empty());
        assert!(warnings.iter().any(|w| w.contains("forbidden_cliches")));
        let legacy: StoryBibleSpec = ron::from_str("(title:\"Manual\")").unwrap();
        assert!(!legacy.title_from_user);
    }
}
