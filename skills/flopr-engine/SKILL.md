---
name: flopr-engine
description: Build, script, test, and export 2D games in Flopr using the flopr_engine MCP server, Rhai scripts, and asset generation skills. Use when creating or editing a Flopr game project, scenes, prefabs, tilemaps, UI, or Rhai gameplay scripts.
---

# Flopr

Build complete 2D games through `flopr_engine` MCP tools without guessing component schemas or Rhai APIs.

## Workflow

1. Call `open_project` or `create_project` (creates `project.ron` with `ui_reference_size: [1280.0, 720.0]`, `scenes/main.ron`, `scripts/`, `prefabs/`, `assets/textures/`, `assets/audio/`).
2. Call `get_engine_api` once to load the exact component schemas, default input map, and Rhai function list. Do not guess API names.
3. Generate 2D visual and audio assets directly into the project:
   - Pixel-art sprites or spritesheets via `generate_pixel_sprite` (pass `preview_scale: 4` or `8` and inspect the returned preview image or saved `preview_path` PNG; supports `selective_outline`, `dither_gradient`, `noise_texture`, `shaded_polygon`, `capsule`, `bezier`, `layer`).
   - Stylized non-pixel HD 2D sprites, props, UI cards, or spritesheets via `generate_art` (2D SDFs + smooth-union CSG, cel/soft-bevel/metallic shading, surface textures, tinted outlines, SSAA, hierarchical `parent`/`pivot` layers, and `animation` keyframes; set `pixel_art: false` on `Sprite2D` / `UiNode`).
   - Sound effects via `generate_sfx` (or `floprsfx`) into `assets/audio/`, and seamless looping procedural music via `generate_music` (`.wav` or `.music.ron`) into `assets/audio/`.
4. Build the scene via MCP (`spawn_entity` or batch `spawn_entities`, `update_entity` or batch `update_entities`, `set_tiles`, `set_scene_settings`, `set_project_settings` for `default_font`/`window_size`/`fullscreen`/`ui_reference_size`/`startup`, `save_prefab`, `write_script`), then call `save_scene`.
5. Verify gameplay via `set_play_state` (`true`), `simulate_input`, `step_simulation`, `get_logs`, and `screenshot` (inspect the returned PNG or saved image file with your image-viewing tool), then `set_play_state` (`false`).
6. Export when requested via `export_game` (`target: "native"` with `pack_assets: true` for a single `game.fpk` bundle, `"wasm"`, or `"android"`).

## Core Rules

- 2D world is Y-up; 1 world unit equals 1 pixel at camera zoom `1.0`. Default gravity is `[0.0, -920.0]`.
- All `[r, g, b, a]` colors across components, UI, and lighting are sRGB values in `[0.0..1.0]`.
- For top-down characters and props with depth sorting, set `pivot: [0.5, 0.0]` (bottom-center), `y_sort: true`, and `y_sort_offset` (local Y foot baseline relative to pivot).
- A moving physics body needs `velocity`, `collider2d`, and `rigidbody2d`. For top-down games, set `gravity_scale: 0.0`.
- Always include an active `Camera` entity (`mode: "ortho2d"`) or nothing renders as expected.
- Always organize scenes with more than ~5 entities into logical `tag: "group"` folder entities (such as `Systems`, `World` or `Rooms`, `Characters`, `Projectiles`, `UI`, `Lighting`) at `[0.0, 0.0, 0.0]` with `active: true`, attaching children via `parent` (numeric ID or entity name string, including groups created earlier in the same `spawn_entities` batch). Never leave large scenes as a flat root list.
- All asset paths are relative to the project root (for example `"assets/textures/hero.png"`, `"assets/audio/jump.wav"`, `"scripts/player.rhai"`).
- Always call `save_scene` after scene edits and before entering play mode so stop restores the edited scene cleanly.
- Never leave script or audio errors in `get_logs`.

## Quality Bar & Anti-Shortcut Rules

- **No lazy placeholders or flat UI:** never leave unpainted solid rectangles, plain unstyled menus, or 1-frame sliding characters. Configure `default_font` and `ui_reference_size` with `set_project_settings`, use `Panel`/`Button`/`Label` styling (`corner_radius`, borders, `pressed_color`, shadows), and build multi-frame `idle`/`walk`/`action` clips + SFX/music.
- **Inspect every asset preview:** pass `preview_scale` to `generate_pixel_sprite` and visually inspect the returned preview image or saved `preview_path` PNG (and `generate_art` outputs) before placing sprites in scenes.
- **Verify spatial placement & occlusion visually:** put top-down props and characters on the same `layer` with `y_sort: true`, `pivot: [0.5, 0.0]` / `y_sort_offset`, and lower-footprint base colliders. Inspect `screenshot(show_grid: true, show_colliders: true)` for layout alignment AND clean runtime screenshots walking both **above** and **below** tall furniture.
- **Frame the camera deliberately:** configure `virtual_width`/`virtual_height` and `aspect_mode` (`"fit"` or `"expand"`) and inspect captures at both 16:9 and non-16:9 sizes so no void gaps or weird borders appear.

## References

- Read `references/quality-and-polish.md` before designing rooms, sprites, animations, menus, or HUD layouts.
- Read `references/scene-and-physics.md` for camera, layers, animation clips, physics, tilemaps, prefabs, and UI layout rules.
- Read `references/rhai-and-testing.md` for Rhai scripting patterns, globals, audio/UI helpers, and the MCP verification loop.
