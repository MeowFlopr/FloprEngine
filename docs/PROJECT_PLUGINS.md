# Project plugins

[Руководство на русском](PROJECT_PLUGINS.ru.md)

Project plugins are opt-in bundles of reusable prefabs and Rhai modules. They don't load native libraries or run scripts when you open the project or enable the plugin.

## Try the included example

1. Copy [`marker_tools`](../examples/project-plugins/marker_tools) into your project's `plugins/` folder. The resulting manifest should be at `plugins/marker_tools/plugin.ron`.
2. Open **Project → Project Plugins…** and enable **Marker Tools**.
3. In a 2D scene, insert the **waypoint** prefab. It becomes a normal scene entity that you can edit, save, or undo.
4. To use its Rhai utility, put this explicit import in a project script:

   ```rhai
   import "plugin:marker_tools/labels" as labels;
   let name = labels::waypoint_label(3); // "Waypoint 3"
   ```

## Create a plugin

Each plugin lives in its own folder in `plugins/`. Folder names must match the plugin ID. Use a lowercase ASCII letter first, followed by lowercase letters, digits, hyphens or underscores.

```ron
(
    api_version: 1,
    id: "marker_tools",
    name: "Marker Tools",
    version: "1.0.0",
    description: "Reusable waypoint tools",
    dependencies: [],
    prefabs: {"waypoint": "waypoint.ron"},
    modules: {"labels": "labels.rhai"},
)
```

- Prefab and module paths in the manifest are relative to the plugin's folder. Refer to textures and other engine assets *inside* a prefab by their usual project-relative paths.
- Dependency IDs refer to other project plugins. A plugin with an unavailable dependency cannot provide prefabs or modules until the dependency is available. The manager reports blocked plugins instead of running their code.
- The editor stores the project's enabled IDs in `plugins/enabled.ron`. Keep that file with the project if colleagues should see the same enabled plugins. Without it, plugins are disabled.
- A Rhai module runs only when a game script explicitly imports it. Import through `plugin:<id>/<key>`, not by raw path. Review any third-party prefab or script before using it: this feature is not a sandbox for untrusted code.
- Plugin code and assets belong to the game project, not to the Flopr installation. Existing projects without `plugins/` need no migration. Game export includes active plugin contributions.

For MCP workflows, inspect available plugins with `list_plugins` and insert an enabled prefab with `spawn_plugin_prefab`.
