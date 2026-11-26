---
name: flopr-engine
description: Build, script, test, and export 2D games in FloprEngine using the flopr_engine MCP server, Rhai scripts, and asset generation tools. Use when creating or editing a FloprEngine game project, scenes, prefabs, tilemaps, UI, or Rhai gameplay scripts.
---

# FloprEngine

Build complete 2D games through `flopr_engine` MCP tools without guessing component schemas or Rhai APIs.

> Note: 3D mode is currently an unimplemented placeholder. Build 2D games only (`ViewMode::Mode2D`, `CameraMode::Ortho2D`).

## Workflow

1. Call `open_project` or `create_project` (creates `project.ron` with `ui_reference_size: [1280.0, 720.0]`, `scenes/main.ron`, `scripts/`, `prefabs/`, `assets/textures/`, `assets/audio/`).
2. Call `get_engine_api` once to load the exact component schemas, default input map, and Rhai function list. Do not guess API names.
3. Generate pixel-art sprites or spritesheets directly via `generate_pixel_sprite` (pass `preview_scale: 4` or `8` to inspect an upscaled `preview_path`), and audio WAVs via `floprsfx` into `assets/audio/`.
4. Build or edit the scene via MCP (`spawn_entity` or batch `spawn_entities`, `update_entity` or batch `update_entities`, `set_tiles`, `set_scene_settings`, `save_prefab`, `write_script`), then call `save_scene`.
5. Verify gameplay via `set_play_state` (`true`), `simulate_input` (keyboard, mouse, or `touch_id` / `touch_phase` / `touch_pos`), `step_simulation`, `get_logs`, and `screenshot`, then `set_play_state` (`false`).
6. Export when requested via `export_game` (`target`: `"native"`, `"wasm"`, or `"android"`; `pack_assets: true` for a single `game.fpk` bundle).

## Core Rules

- 2D world is Y-up; 1 world unit equals 1 pixel at camera zoom `1.0`. Default gravity is `[0.0, -920.0]`.
- A moving physics body needs `velocity`, `collider2d`, and `rigidbody2d`. For top-down games, set `gravity_scale: 0.0`.
- Always include an active `Camera` entity (`mode: "ortho2d"`) or nothing renders as expected.
- All asset paths are relative to the project root (for example `"assets/textures/hero.png"`, `"assets/audio/jump.wav"`, `"scripts/player.rhai"`).
- Always call `save_scene` after scene edits and before entering play mode so stop restores the edited scene cleanly.
- Never leave script or audio errors in `get_logs`.

## References

- Read `references/scene-and-physics.md` for camera, layers, lighting, animation, physics, tilemaps, prefabs, and UI layout rules.
- Read `references/rhai-and-testing.md` for Rhai scripting patterns, multi-touch/gamepad/window APIs, globals, audio/UI helpers, and the MCP verification loop.
