//! Project plugin discovery and explicit prefab instantiation via MCP.
use super::{parse_vec3, require_str};
use flopr_core::EngineWorld;
use flopr_core::plugins::{
    PLUGIN_API_VERSION, PluginRegistry, discover_packed_plugins, discover_plugins,
};
use serde_json::{Value, json};

pub(super) fn registry(world: &EngineWorld) -> Result<PluginRegistry, String> {
    if let Some(pack) = world.asset_pack.as_deref() {
        return Ok(discover_packed_plugins(pack));
    }
    world
        .project_root
        .as_deref()
        .map(discover_plugins)
        .ok_or_else(|| "No project loaded".into())
}

pub(super) fn list(world: &EngineWorld) -> Result<Value, String> {
    let registry = registry(world)?;
    let imports: Vec<String> = registry
        .plugins
        .iter()
        .filter(|plugin| plugin.active)
        .flat_map(|plugin| {
            plugin
                .modules
                .keys()
                .map(move |key| format!("plugin:{}/{key}", plugin.id))
        })
        .collect();
    Ok(json!({
        "api_version": PLUGIN_API_VERSION,
        "plugins": registry.plugins,
        "load_order": registry.load_order,
        "diagnostics": registry.diagnostics,
        "module_imports": imports,
    }))
}

pub(super) fn spawn(world: &mut EngineWorld, args: &Value) -> Result<Value, String> {
    let plugin = require_str(args, "plugin")?;
    let key = require_str(args, "key")?;
    let pos = args
        .get("position")
        .map(|v| {
            parse_vec3(v)
                .filter(|p| {
                    v.as_array().is_some_and(|a| a.len() <= 3) && p.iter().all(|n| n.is_finite())
                })
                .ok_or("position must be [x, y] or [x, y, z] with finite coordinates")
        })
        .transpose()?;
    let name = args
        .get("name")
        .map(|v| v.as_str().map(str::to_owned).ok_or("name must be a string"))
        .transpose()?;
    // Re-resolve on each request: the editor may have disabled a plugin since list_plugins.
    let registry = registry(world)?;
    let path = registry.prefab_path(plugin, key)?;
    let id = world
        .spawn_prefab(path, pos, name)
        .map_err(|e| format!("Failed to spawn {plugin}/{key} from {path}: {e}"))?;
    Ok(json!({
        "id": id, "entity": world.get_entity_data(id),
        "plugin": plugin, "key": key, "path": path
    }))
}

pub(super) fn api() -> Value {
    json!({
        "plugins": {
            "api_version": PLUGIN_API_VERSION,
            "discovery": "list_plugins: inspect plugins/<id>/plugin.ron, enabled state, dependency order, diagnostics, prefab keys and module_imports. Activation is opt-in via the editor or plugins/enabled.ron.",
            "prefabs": "spawn_plugin_prefab {plugin, key, position?: [x,y,z], name?} inserts an active export into the current scene without saving it.",
            "modules": "Use an active module_imports entry in Rhai: import \"plugin:<id>/<key>\" as tools;",
            "validation": "validate_project checks active plugin prefabs, modules and literal plugin imports."
        }
    })
}

pub(super) fn list_tool() -> Value {
    json!({
        "name": "list_plugins",
        "description": "List project plugins, exports, and diagnostics (read-only).",
        "inputSchema": {"type": "object", "properties": {}}
    })
}

pub(super) fn spawn_tool() -> Value {
    json!({
        "name": "spawn_plugin_prefab",
        "description": "Spawn a prefab exported by an active plugin.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "plugin": {"type": "string"},
                "key": {"type": "string"},
                "position": {"type": "array"},
                "name": {"type": "string"}
            },
            "required": ["plugin", "key"]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EngineRuntime, mcp_tool_definitions};
    use std::{fs, path::PathBuf, time::SystemTime};

    struct Project(PathBuf);
    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn call(rt: &mut EngineRuntime, name: &str, args: Value) -> Value {
        let r = rt.execute_tool(name, &args, None);
        assert!(r.ok, "{name}: {:?}", r.error);
        r.result
    }

    fn fixture() -> (Project, EngineRuntime) {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("flopr-plugins-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let temp = Project(path);
        let mut rt = EngineRuntime::new_headless();
        call(&mut rt, "create_project", json!({"path": temp.0}));
        let spawned = call(&mut rt, "spawn_entity", json!({"name":"Crate"}));
        call(
            &mut rt,
            "save_prefab",
            json!({"id":spawned["id"], "path":"plugins/kit/box.ron"}),
        );
        fs::write(
            temp.0.join("plugins/kit/plugin.ron"),
            r#"(api_version:1, id:"kit", prefabs:{"box":"box.ron"}, modules:{"util":"util.rhai"})"#,
        )
        .unwrap();
        fs::write(temp.0.join("plugins/kit/util.rhai"), "fn size() { 8 }").unwrap();
        (temp, rt)
    }

    #[test]
    fn tools_are_discoverable_and_need_a_project() {
        let mut rt = EngineRuntime::new_headless();
        let definitions = mcp_tool_definitions();
        for name in ["list_plugins", "spawn_plugin_prefab"] {
            assert_eq!(
                definitions
                    .iter()
                    .filter(|d| d["name"] == name)
                    .count(),
                1
            );
            assert!(
                !rt.execute_tool(name, &json!({"plugin":"kit","key":"box"}), None)
                    .ok
            );
        }
        let api = call(&mut rt, "get_engine_api", json!({ "section": "all" }));
        assert_eq!(api["plugins"]["api_version"], PLUGIN_API_VERSION);
    }

    #[test]
    fn discovery_is_read_only_and_spawn_checks_current_activation() {
        let (temp, mut rt) = fixture();
        let selection = temp.0.join("plugins/enabled.ron");
        let before = rt.world.id_to_entity.len();
        let off = call(&mut rt, "list_plugins", json!({}));
        assert!(!selection.exists());
        assert_eq!(off["plugins"][0]["active"], false);
        assert_eq!(off["module_imports"], json!([]));
        fs::write(&selection, r#"["kit"]"#).unwrap();
        let on = call(&mut rt, "list_plugins", json!({}));
        assert_eq!(on["load_order"], json!(["kit"]));
        assert_eq!(on["module_imports"], json!(["plugin:kit/util"]));
        for args in [
            json!({"plugin":"kit","key":"bad"}),
            json!({"plugin":"kit","key":"box","position":[1]}),
            json!({"plugin":"kit","key":"box","position":[1.0,1e100]}),
        ] {
            assert!(!rt.execute_tool("spawn_plugin_prefab", &args, None).ok);
        }
        assert_eq!(rt.world.id_to_entity.len(), before);
        let args = json!({"plugin":"kit","key":"box","position":[3,4],"name":"Second"});
        let spawned = call(&mut rt, "spawn_plugin_prefab", args.clone());
        assert_eq!(spawned["entity"]["name"], "Second");
        assert_eq!(
            spawned["entity"]["transform"]["position"],
            json!([3.0, 4.0, 0.0])
        );
        assert_eq!(spawned["path"], "plugins/kit/box.ron");
        fs::write(&selection, "[]").unwrap();
        assert!(!rt.execute_tool("spawn_plugin_prefab", &args, None).ok);
        assert_eq!(rt.world.id_to_entity.len(), before + 1);
    }

    #[test]
    fn validation_checks_only_active_exports_and_literal_references() {
        let (temp, mut rt) = fixture();
        fs::write(
            temp.0.join("scripts/game.rhai"),
            r#"
                import "plugin:kit/util" as helpers;
                // load_scene("missing.ron");
                /* spawn_prefab("missing.ron", 0.0, 0.0); */
                fn load(level) { load_scene("levels/" + level); }
            "#,
        )
        .unwrap();
        let disabled = call(&mut rt, "validate_project", json!({}));
        assert_eq!(disabled["error_count"], 1, "{disabled}");
        assert!(
            disabled["errors"][0]
                .as_str()
                .unwrap()
                .contains("plugin:kit/util")
        );
        assert_eq!(disabled["stats"]["prefabs_checked"], 0);
        fs::write(temp.0.join("plugins/enabled.ron"), r#"["kit"]"#).unwrap();
        let clean = call(&mut rt, "validate_project", json!({}));
        assert_eq!(clean["ok"], true, "{clean}");
        assert_eq!(clean["stats"]["scripts_checked"], 2);
        assert_eq!(clean["stats"]["prefabs_checked"], 1);
        assert_eq!(clean["stats"]["active_plugins"], 1);
        fs::write(temp.0.join("plugins/kit/util.rhai"), "fn broken( {").unwrap();
        fs::write(temp.0.join("plugins/kit/box.ron"), "(bad").unwrap();
        fs::write(
            temp.0.join("scripts/game.rhai"),
            r#"load_scene("scenes/missing.ron"); spawn_prefab("missing.ron", 1.0, 2.0);"#,
        )
        .unwrap();
        let broken = call(&mut rt, "validate_project", json!({}));
        let errors = broken["errors"].to_string();
        for expected in [
            "plugins/kit/box.ron",
            "plugins/kit/util.rhai",
            "missing scene",
            "missing prefab",
        ] {
            assert!(errors.contains(expected), "{errors}");
        }
    }
}
