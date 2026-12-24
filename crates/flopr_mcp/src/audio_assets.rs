//! Extract complete literal references in one pass for project validation. Channel names are not assets.
#[derive(Clone, Copy, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Quoted(&'a str),
    Punct(u8),
}

fn tokens(src: &str) -> Vec<Token<'_>> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let start = i;
        let c = b[i];
        i += 1;
        match c {
            b'/' if b.get(i) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i) == Some(&b'*') => {
                i += 1;
                let mut depth = 1;
                while i < b.len() && depth > 0 {
                    if b[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'"' | b'\'' | b'`' => {
                while i < b.len() && b[i] != c {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                if i >= b.len() {
                    break;
                }
                i += 1;
                if c == b'"' {
                    out.push(Token::Quoted(&src[start..i]));
                } else {
                    out.push(Token::Punct(c));
                }
            }
            ch if ch.is_ascii_whitespace() => {}
            ch if ch.is_ascii_alphanumeric() || ch == b'_' || !ch.is_ascii() => {
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || !b[i].is_ascii())
                {
                    i += 1;
                }
                out.push(Token::Word(&src[start..i]));
            }
            _ => out.push(Token::Punct(c)),
        }
    }
    out
}

pub(super) fn references(src: &str) -> Vec<(&str, String)> {
    use Token::*;
    let stream = tokens(src);
    let mut matches = Vec::new();
    let mut stack = Vec::new();
    for (i, &token) in stream.iter().enumerate() {
        match token {
            Punct(b'(' | b'[' | b'{') => {
                let name = if i > 0 && token == Punct(b'(') {
                    stream[i - 1]
                } else {
                    Punct(0)
                };
                stack.push((name, 0, i + 1));
            }
            Punct(b')' | b']' | b'}') => {
                stack.pop();
            }
            Punct(b',') => {
                if let Some((_, index, start)) = stack.last_mut() {
                    *index += 1;
                    *start = i + 1;
                }
            }
            Quoted(raw) => {
                if i > 0
                    && stream[i - 1] == Word("import")
                    && matches!(stream.get(i + 1), Some(Word("as") | Punct(b';')) | None)
                    && let Ok(path) = serde_json::from_str::<String>(raw)
                    && path.starts_with("plugin:")
                {
                    matches.push(("import", path));
                    continue;
                }
                let Some(&(Word(name), index, start)) = stack.last() else {
                    continue;
                };
                let asset_index = match name {
                    "play_ambient" | "play_loop_3d" => 1,
                    "play_sfx"
                    | "play_sfx_at"
                    | "play_sfx_spatial_3d"
                    | "play_music"
                    | "crossfade_music"
                    | "spawn_prefab"
                    | "load_scene"
                    | "load_scene_additive"
                    | "transition_to_scene"
                    | "find_id"
                    | "find_by_name"
                    | "set_ui_text"
                    | "set_ui_visible"
                    | "set_ui_group_visible" => 0,
                    _ => continue,
                };
                if index == asset_index
                    && i == start
                    && matches!(stream.get(i + 1), Some(Punct(b',' | b')')))
                    && let Ok(path) = serde_json::from_str::<String>(raw)
                    && !path.is_empty()
                {
                    matches.push((name, path));
                }
            }
            _ => {}
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_references_skip_comments_examples_and_dynamic_expressions() {
        let src = r#"
            // import "plugin:ghost/utils" as tools;
            import "plugin:kit/util" /* alias */ as tools;
            import "scripts/util" as local;
            /* load_scene("ghost.ron"); /* nested */ */
            load_scene("scenes/" + level);
            spawn_prefab("prefabs/" + name, 0, 0);
            let example = "find_by_name(\"ignored\")";
            find_id /* actor */ ("Игрок");
            set_ui_visible("T\"itle", true);
            transition_to_scene("scenes\\next.ron", 0.1);
            load_scene_additive("scenes/menu.ron");
        "#;
        assert_eq!(
            references(src),
            vec![
                ("import", "plugin:kit/util".into()),
                ("find_id", "Игрок".into()),
                ("set_ui_visible", "T\"itle".into()),
                ("transition_to_scene", "scenes\\next.ron".into()),
                ("load_scene_additive", "scenes/menu.ron".into()),
            ]
        );
    }

    #[test]
    fn audio_assets_check_files_not_channels_or_expressions() {
        let src = r#"
            play_ambient("room", "assets/room.wav", 0.8, true);
            play_loop_3d(pick("vent", 3), /* clip */ "assets/fan.wav", 1.0, x, y, z, 8.0);
            play_sfx_spatial_3d("assets/creak.wav", 1.0, 1.0, x, y, z, 8.0);
            play_sfx("assets/" + clip);
            play_music("folder\\music.wav", 0.4, true);
            // play_sfx("comment.wav");
            /* play_sfx_at("no.wav", x, y, 0.6, 8.0); */
            let example="play_sfx(\"example.wav\")";
            play_ambient("rain", variable, 1.0, true);
            play_loop_3d("duct", "dynamic/" + name, 1.0, x, y, z, 8.0);
        "#;
        assert_eq!(
            references(src),
            vec![
                ("play_ambient", "assets/room.wav".into()),
                ("play_loop_3d", "assets/fan.wav".into()),
                ("play_sfx_spatial_3d", "assets/creak.wav".into()),
                ("play_music", "folder\\music.wav".into()),
            ]
        );
    }
}
