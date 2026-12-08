#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::json;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table, value};

const SKILLS: [&str; 2] = ["flopr-engine", "flopr-engine-dev"];
const SERVER: &str = "flopr_engine";

type SetupResult<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(report) = args.next().map(PathBuf::from) else {
        return std::process::ExitCode::FAILURE;
    };
    match configure(args.collect()) {
        Ok(running) => {
            if fs::write(report, running).is_ok() {
                std::process::ExitCode::SUCCESS
            } else {
                std::process::ExitCode::FAILURE
            }
        }
        Err(err) => {
            let _ = fs::write(report, err.to_string());
            std::process::ExitCode::FAILURE
        }
    }
}

fn configure(args: Vec<OsString>) -> SetupResult<&'static str> {
    let [client, install, extra @ ..] = args.as_slice() else {
        return Err("Usage: flopr_setup REPORT CLIENT INSTALL_DIR [CONFIG SKILLS_DIR]".into());
    };
    let install = fs::canonicalize(install)?;
    let command = install.join("flopr_mcp.exe");
    if !command.is_file() {
        return Err("flopr_mcp.exe is missing from the installation".into());
    }
    // Windows canonical paths use a verbatim prefix unsuited to some client launchers.
    let command = command
        .to_str()
        .ok_or("The installation path is not valid Unicode")?;
    let command = if let Some(unc) = command.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        command.strip_prefix(r"\\?\").unwrap_or(command).to_owned()
    };

    let home = env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .ok_or("The user profile directory is unavailable")?;
    let (config, skills, format, processes): (_, _, _, &[_]) = match (client.to_str(), extra) {
        (Some("codex"), []) => (
            env_path("CODEX_HOME")
                .unwrap_or_else(|| home.join(".codex"))
                .join("config.toml"),
            home.join(".agents/skills"),
            Format::Toml,
            &["codex.exe", "codex-windows-x86_64.exe", "chatgpt.exe"],
        ),
        (Some("claude"), []) => {
            let settings = env_path("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude"));
            let config = env_path("CLAUDE_CONFIG_DIR")
                .map_or_else(|| home.join(".claude.json"), |dir| dir.join(".claude.json"));
            (
                config,
                settings.join("skills"),
                Format::Claude,
                &["claude.exe", "claude-code.exe"],
            )
        }
        (Some("antigravity"), []) => (
            home.join(".gemini/config/mcp_config.json"),
            home.join(".gemini/config/skills"),
            Format::Generic,
            &["antigravity.exe", "agy.exe", "agy-ide.exe"],
        ),
        (Some(client @ ("opencode" | "opencode-v1")), []) => {
            let root = env_path("XDG_CONFIG_HOME")
                .unwrap_or_else(|| home.join(".config"))
                .join("opencode");
            let config = env_path("OPENCODE_CONFIG").unwrap_or_else(|| {
                let json = root.join("opencode.json");
                let jsonc = root.join("opencode.jsonc");
                if jsonc.is_file() { jsonc } else { json }
            });
            (
                config,
                root.join("skills"),
                Format::OpenCode {
                    v1: client == "opencode-v1",
                },
                &["opencode.exe", "opencode-cli.exe", "opencode-desktop.exe"],
            )
        }
        (Some("custom"), [config, skills]) => (
            PathBuf::from(config),
            PathBuf::from(skills),
            Format::Generic,
            &[],
        ),
        _ => return Err("Unsupported client or missing paths".into()),
    };
    if !config.is_absolute() || !skills.is_absolute() {
        return Err("Configuration and skills paths must be absolute".into());
    }

    let original = read_optional(&config)?;
    let input = original
        .as_deref()
        .unwrap_or("")
        .trim_start_matches('\u{feff}');
    let edited = configure_server(input, format, &command)?;
    for skill in SKILLS {
        copy_skill(&install.join("skills").join(skill), &skills.join(skill))?;
    }
    if original.as_deref() != Some(&edited) {
        if read_optional(&config)? != original {
            return Err(
                "The client changed its configuration during setup. Close the client and retry."
                    .into(),
            );
        }
        if let Some(previous) = original {
            let backup = config.with_file_name(format!(
                "{}.flopr.bak",
                config.file_name().unwrap_or_default().to_string_lossy()
            ));
            atomic_write(&backup, previous.as_bytes())?;
        }
        atomic_write(&config, edited.as_bytes())?;
    }
    Ok(if client == "custom" || process_running(processes) {
        "restart"
    } else {
        ""
    })
}

#[derive(Clone, Copy)]
enum Format {
    Toml,
    Claude,
    Generic,
    OpenCode { v1: bool },
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn configure_server(input: &str, format: Format, command: &str) -> SetupResult<String> {
    if matches!(format, Format::Toml) {
        let mut document = input.parse::<DocumentMut>()?;
        let servers = document
            .entry("mcp_servers")
            .or_insert(Item::Table(Table::new()));
        let servers = servers
            .as_table_like_mut()
            .ok_or("mcp_servers must be a table")?;
        let server = servers.entry(SERVER).or_insert(Item::Table(Table::new()));
        let server = server
            .as_table_like_mut()
            .ok_or("flopr_engine must be a table")?;
        if server.contains_key("url") {
            return Err("flopr_engine already points to a remote MCP server".into());
        }
        if server.get("command").and_then(Item::as_str) != Some(command) {
            server.insert("command", value(command));
        }
        return Ok(document.to_string());
    }

    let root = CstRootNode::parse(
        if input.trim().is_empty() { "{}" } else { input },
        &ParseOptions::default(),
    )?;
    let object = root
        .object_value()
        .ok_or("The client config must be a JSON object")?;
    let (servers, settings) = match format {
        Format::OpenCode { v1 } => {
            let mcp = child_object(&object, "mcp")?;
            let has_v1_servers = mcp.properties().into_iter().any(|prop| {
                prop.object_value()
                    .is_some_and(|node| node.get("type").is_some())
            });
            let servers = if mcp.get("servers").is_some() || (!v1 && !has_v1_servers) {
                child_object(&mcp, "servers")?
            } else {
                mcp
            };
            (servers, json!({ "type": "local", "command": [command] }))
        }
        Format::Claude => (
            child_object(&object, "mcpServers")?,
            json!({ "type": "stdio", "command": command }),
        ),
        Format::Generic => (
            child_object(&object, "mcpServers")?,
            json!({ "command": command }),
        ),
        Format::Toml => unreachable!(),
    };
    if let Some(existing) = servers.get(SERVER) {
        let existing = existing
            .object_value()
            .ok_or("flopr_engine must be an object")?;
        if existing.get("url").is_some() {
            return Err("flopr_engine already points to a remote MCP server".into());
        }
        if let CstInputValue::Object(fields) = settings {
            for (key, field) in fields {
                set_property(&existing, &key, field);
            }
        }
    } else {
        servers.append(SERVER, settings);
    }
    let mut output = root.to_string();
    if !output.ends_with('\n') {
        output.push('\n');
    }
    Ok(output)
}

fn child_object(parent: &CstObject, key: &str) -> SetupResult<CstObject> {
    if parent.get(key).is_none() {
        parent.append(key, json!({}));
    }
    parent
        .object_value(key)
        .ok_or_else(|| format!("{key} must be an object").into())
}

fn set_property(object: &CstObject, key: &str, value: CstInputValue) {
    if let Some(property) = object.get(key) {
        property.set_value(value);
    } else {
        object.append(key, value);
    }
}

fn copy_skill(src: &Path, dst: &Path) -> SetupResult<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let destination = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_skill(&entry.path(), &destination)?;
        } else if entry.file_type()?.is_file() {
            let contents = fs::read(entry.path())?;
            if fs::read(&destination).ok().as_deref() != Some(&contents) {
                atomic_write(&destination, &contents)?;
            }
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing parent directory"))?;
    fs::create_dir_all(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(contents)?;
    staged.as_file().sync_all()?;
    staged.persist(path)?;
    Ok(())
}

fn process_running(names: &[&str]) -> bool {
    let Some(windows) = env_path("SystemRoot") else {
        return false;
    };
    let mut command = std::process::Command::new(windows.join("System32/tasklist.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .args(["/FO", "CSV", "/NH"])
        .output()
        .ok()
        .is_some_and(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|line| line.strip_prefix('"')?.split('"').next())
                .any(|name| {
                    names
                        .iter()
                        .any(|expected| expected.eq_ignore_ascii_case(name))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_other_servers_and_toml_comments() {
        let initial = "# Other tools\n[mcp_servers.existing]\ncommand = 'existing.exe'\n";
        let command = r"C:\Flopr Engine\flopr_mcp.exe";
        let edited = configure_server(initial, Format::Toml, command).unwrap();
        assert!(edited.starts_with(initial));
        let config = edited.parse::<DocumentMut>().unwrap();
        assert_eq!(
            config["mcp_servers"][SERVER]["command"].as_str(),
            Some(command)
        );
        assert_eq!(
            configure_server(&edited, Format::Toml, command).unwrap(),
            edited
        );
    }

    #[test]
    fn handles_both_opencode_formats_and_keeps_jsonc_comments() {
        let input = r#"{ "mcp": { // user comment
            "existing": { "type": "local", "command": ["tool"] },
        } }"#;
        let command = r"C:\Флоп р\flopr_mcp.exe";
        let edited = configure_server(input, Format::OpenCode { v1: false }, command).unwrap();
        assert!(edited.contains("// user comment"));
        let config = CstRootNode::parse(&edited, &ParseOptions::default()).unwrap();
        let mcp = config.object_value().unwrap().object_value("mcp").unwrap();
        assert!(mcp.object_value(SERVER).is_some());

        let edited = configure_server("{}", Format::OpenCode { v1: false }, command).unwrap();
        let config: serde_json::Value = serde_json::from_str(&edited).unwrap();
        assert_eq!(config["mcp"]["servers"][SERVER]["command"][0], command);

        let edited = configure_server("{}", Format::OpenCode { v1: true }, command).unwrap();
        let config: serde_json::Value = serde_json::from_str(&edited).unwrap();
        assert_eq!(config["mcp"][SERVER]["command"][0], command);
    }

    #[test]
    fn claude_and_custom_keep_user_configuration() {
        let input = r#"{ "mcpServers": {
            "other": {"command": "external.exe"},
            "flopr_engine": {"command": "old.exe", "args": ["--headless"]}
        }, "otherSetting": true }"#;
        for format in [Format::Claude, Format::Generic] {
            let edited = configure_server(input, format, "new.exe").unwrap();
            let config: serde_json::Value = serde_json::from_str(&edited).unwrap();
            assert_eq!(config["mcpServers"][SERVER]["command"], "new.exe");
            assert_eq!(config["mcpServers"][SERVER]["args"][0], "--headless");
            assert_eq!(config["mcpServers"]["other"]["command"], "external.exe");
            assert_eq!(config["otherSetting"], true);
        }
        assert!(configure_server(r#"{"mcpServers": "bad"}"#, Format::Generic, "new.exe").is_err());
    }
}
