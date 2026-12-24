//! Smoke test the actual JSON-RPC endpoint and then reopen its export without loose files.
use flopr_mcp::EngineRuntime;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::SystemTime;

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn plugin_stdio_and_packed_runtime() {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("flopr-stdio-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let fixture = Fixture(dir);
    let project = fixture.0.join("game");
    let export = fixture.0.join("build");
    let mut setup = EngineRuntime::new_headless();
    let created = setup.execute_tool("create_project", &json!({"path":project}), None);
    assert!(created.ok, "{:?}", created.error);
    let spawned = setup.execute_tool("spawn_entity", &json!({"name":"Coin"}), None);
    assert!(spawned.ok, "{:?}", spawned.error);
    let saved = setup.execute_tool(
        "save_prefab",
        &json!({"id":spawned.result["id"], "path":"plugins/items/coin.ron"}),
        None,
    );
    assert!(saved.ok, "{:?}", saved.error);
    fs::write(
        project.join("plugins/items/plugin.ron"),
        r#"(api_version:1, id:"items", prefabs:{"coin":"coin.ron"}, modules:{"rules":"rules.rhai"})"#,
    )
    .unwrap();
    fs::write(project.join("plugins/items/rules.rhai"), "fn value() { 1 }").unwrap();
    fs::write(project.join("plugins/enabled.ron"), r#"["items"]"#).unwrap();
    fs::write(
        project.join("scripts/main.rhai"),
        r#"import "plugin:items/rules" as rules;"#,
    )
    .unwrap();

    fs::create_dir_all(project.join("assets/models/props")).unwrap();
    fs::write(
        project.join("assets/models/props/coin.gltf"),
        br#"{"asset":{"version":"2.0"}}"#,
    )
    .unwrap();
    fs::create_dir_all(project.join("data")).unwrap();
    fs::write(project.join("data/title.ron"), r#""Coin""#).unwrap();
    let inventory = setup.execute_tool("list_assets", &json!({}), None);
    assert_eq!(
        inventory.result["models"],
        json!(["assets/models/props/coin.gltf"])
    );
    assert_eq!(inventory.result["data"], json!(["data/title.ron"]));

    let mut server = Command::new(env!("CARGO_BIN_EXE_flopr_mcp"))
        .arg("--headless")
        .arg("--project")
        .arg(&project)
        .env("APPDATA", fixture.0.join("sessions"))
        .current_dir(&fixture.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = server.stdin.take().unwrap();
    let spawn = json!({"plugin":"items", "key":"coin", "name":"NewCoin", "position":[4,8]});
    let requests = [
        ("tools/list", json!({})),
        ("tools/call", json!({"name":"list_plugins"})),
        (
            "tools/call",
            json!({"name":"spawn_plugin_prefab","arguments":spawn}),
        ),
        ("tools/call", json!({"name":"validate_project"})),
        (
            "tools/call",
            json!({"name":"export_game","arguments":{
                "output_dir": export, "pack_assets":true, "bundle_player":false
            }}),
        ),
    ];
    for (id, (method, params)) in requests.iter().enumerate() {
        let msg = json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
        writeln!(stdin, "{msg}").unwrap();
    }
    drop(stdin);
    let out = server.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let replies: Vec<Value> = std::str::from_utf8(&out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), requests.len());
    let tools = replies[0]["result"]["tools"].as_array().unwrap();
    for name in ["list_plugins", "spawn_plugin_prefab"] {
        assert!(tools.iter().any(|t| t["name"] == name));
    }
    let result = |i: usize| {
        assert_eq!(replies[i]["id"], i);
        let r = &replies[i]["result"];
        assert_eq!(r["isError"], false, "{r}");
        serde_json::from_str::<Value>(r["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    assert_eq!(result(1)["module_imports"], json!(["plugin:items/rules"]));
    assert_eq!(result(2)["entity"]["name"], "NewCoin");
    assert_eq!(result(3)["ok"], true);
    assert_eq!(result(4)["packed"], true);

    let bytes = fs::read(export.join("game.fpk")).unwrap();
    let mut packed = EngineRuntime::new_headless();
    packed.world.open_pack_bytes(&bytes).unwrap();
    assert!(packed.world.project_root.is_none());
    let from_pack = packed.execute_tool("list_files", &json!({}), None);
    assert_eq!(from_pack.result, inventory.result);
    let list = packed.execute_tool("list_plugins", &json!({}), None);
    assert_eq!(list.result["load_order"], json!(["items"]));
    let spawned = packed.execute_tool("spawn_plugin_prefab", &spawn, None);
    assert!(spawned.ok, "{:?}", spawned.error);
    let check = packed.execute_tool("validate_project", &json!({}), None);
    assert_eq!(check.result["ok"], true, "{:?}", check);
    assert_eq!(check.result["stats"]["scripts_checked"], 2);
    assert_eq!(check.result["stats"]["prefabs_checked"], 1);
}
