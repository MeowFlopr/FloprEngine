---
name: flopr-engine
description: Build, script, test, and export 2D and 3D games in Flopr using the flopr_engine MCP server, Rhai scripts, and asset generation skills. Use when creating or editing a Flopr game project, scenes, prefabs, tilemaps, UI, 3D models, or Rhai gameplay scripts.
---

# Flopr

Technical reference for building 2D, 2.5D, and 3D games through `flopr_engine` MCP tools without guessing component schemas or Rhai APIs.

Check `tools/list` on the active MCP server before using newer features (`--toolset core|full` defaults to `core`, ~18.8 KB, excluding optional tools like `set_story_bible`, `set_pacing_spec`, `simulate_pacing`, `list_env_kit`, `spawn_env_kit_piece`, `list_surface_presets`). On native `export_game`, verify `status == "standalone"`, `player_bundled`, `exe_name`, and `player_sha256` (`data_only` means only `game.fpk` was exported; report `player_message`). For background smoke-testing of exported builds without opening a window, run `<GameName>.exe --headless-smoke --steps 30 --screenshot shot.png`.

## Standalone Assets, Sequences & Video Export (No Project Required)

All 5 procedural generators (`generate_pixel_sprite`, `generate_art`, `generate_model3d` including `spec_files`/`texture_path`/`decals`/`import` with `save_spec: false` by default, `generate_sfx`, `generate_music`), `inspect_models` (with direct `path`), `plan_floorplan_3d`, and timeline/video tools (`create_sequence`, `evaluate_sequence`, `export_video`) work standalone without `open_project`:
- Pass an absolute `path`, an optional `output_dir` with a relative `path`, or omit `output_dir` to write under `<FLOPR_EXPORT_DIR>` / `~/Documents/FloprExports/<category>/`.
- `create_sequence` / `evaluate_sequence` / `export_video` support `.seq.ron` and the Rhai DSL (`sequence()`, `track_pos()`, `track_prop()`, `env_track()`, `text_stagger()`, `camera_cut()`, `spline_camera()`, `skeletal_clip()`, `audio_clip()`), exporting `mp4`, `webm`, `gif`, or `png_sequence`.

## Workflow

1. Call `open_project` or `create_project` with a real, distinct game `name` (never leave generic names like `"NewFloprGame"` or `"FloprGame"`). `flopr_mcp` starts isolated in Headless by default and only attaches to a live `Flopr.exe` when the exact same `project_root` is open (or `--attach` is passed), enabling parallel multi-game authoring. Call `get_engine_api(section: "overview")` first, then load only needed sections (`"2d"`, `"3d"`, `"rhai"`, `"model3d"`, `"ui"`, `"materials"`, `"floorplan"`, `"video"`, or `"all"`). Batch repetitive calls with `run_batch`.
2. Design freely for the requested genre, camera, and visual style (2D, 2.5D, 3D, stylized, minimal, diegetic, retro, or experimental). For game UI, read `references/game-ui-atlas.md` and prefer genre-authentic `build_ui_screen` presets (`diegetic_prompt`, `tactical_visor`, `analog_terminal`, `editorial_dialogue`, `minimal_action_hud`, `cozy_parchment_menu`, `roguelike_card_bar`) with native `Keycap`, `tabular_nums`, `text_shadow`, `text_outline`, `letter_spacing`, slanted segmented `ProgressBar` (`trail_value`), and `world_anchor_3d`/`world_anchor_entity` instead of baking static UI PNGs.
3. For 3D interiors and multi-room locations, design **top-down first**: call `plan_floorplan_3d` to validate walls, doorway openings, prop clearance, and BFS reachability on a 2D PNG blueprint before calling `build_floorplan_3d` (which compiles deduplicated walls, colliders, props, lights, and `NavGrid3D` queried via Rhai `nav_find_path_3d`/`nav_is_walkable_3d`/`nav_nearest_point_3d`).
4. Author or import assets, including a dedicated game icon (`assets/textures/app_icon.png`):
   - 2D pixel sprites/atlases via `generate_pixel_sprite` (pass `preview_scale` to inspect).
   - Vector/SDF 2D art, props, and 9-slice UI frames via `generate_art` (set `pixel_art: false` on `Sprite2D`/`UiNode`).
   - **Game branding & icon:** generate a square icon (`assets/textures/app_icon.png`, e.g. `256x256` via `generate_art` or `64x64` via `generate_pixel_sprite`) matching the game's theme/protagonist, then register it with `set_project_settings` (`name`, `icon_path: "assets/textures/app_icon.png"`, optional `startup: { "logo_mode": "custom_image", "custom_logo_path": "assets/textures/app_icon.png", "animation_style": "MorphingEmblem" | "MinimalSweep" | "CinematicFade" | "None" }`, and `android: { "package_id": "com.studio.<gamename>", "orientation": "landscape" | "portrait" | "sensor", "icon_path": "assets/textures/app_icon.png" }`) so builds never ship with the default Flopr icon or `flopr_player.exe` filename.
   - 3D `.glb` models via `generate_model3d` using `.model3d.rhai` (`script`/`script_file`), JSON/RON `parts`/`Sdf`, or `spec_files`, or import external `.glb` assets directly into `assets/models/`. For runtime procedural 3D worlds in Rhai, use `spawn_primitive_3d`, `spawn_proc_mesh_3d`, `set_material_3d`, and `set_shader_params_3d`. See `references/model3d-craft.md` for DSL signatures.
   - Procedural SFX and looping music via `generate_sfx` and `generate_music` (or import `.wav`/`.ogg`).
5. Assemble scenes directly (`spawn_entity`, `spawn_entities`, `update_entity`, `set_tiles`, `set_scene_settings`, `write_script`, `save_prefab`, `run_batch`) or use accelerators (`build_floorplan_3d`, `build_scene_blueprint`, `build_ui_screen`, built-in `platformer2d`/`topdown2d`/`third_person3d`/`interactable`/`dialogue`/`quest_tracker`, `joint3d` constraints, `ConvexHull`/`Compound` colliders).
   - For 3D lighting & lookdev: use `material3d.wetness`, `env3d.ssr_enabled`/`ssr_intensity`, `env3d.contact_shadows`, `env3d.fxaa_enabled`, `env3d.lighting_preset` (`stormy_night`, `warm_interior`, `golden_hour`, `neon_rain`, `alpine_day`, `horror_fluorescent`), `reflection_probe3d` (box-projected indoor IBL), `decal3d` (zero Z-fighting puddles/graffiti/wear), `terrain3d`, `compare_lighting` (returns `clipped_white_pct`/`crushed_black_pct`/`mean_luma`), and `set_fog_3d`.
   - Keep multi-scene games organized into `scenes/*.ron`, `data/*.ron` (`load_ron`), and modular `.rhai` scripts (`import`).
6. Save and verify: call `save_scene` before entering play mode, inspect `screenshot` from the player's camera (`show_grid` / `show_colliders` when debugging), and run `validate_project`, `inspect_ui_layout`, `verify_playtest` (with real input phases), and `get_logs` (zero errors). Run `audit_slop` for technical checks (UI overlaps, missing files, broken scene transitions).
7. Export when requested via `export_game` (`target: "native"` with `pack_assets: true`, `"wasm"`, or `"android"` with `build_apk: true`). Confirm project `name` and `icon_path` are set first so native exports produce `<ProjectName>.exe` with the custom icon, Web exports include `favicon.png` + `flopr_player.js` + `.wasm`, and Android exports use the custom launcher icon and `package_id`. Verify native exports silently with `<ProjectName>.exe --headless-smoke --steps 30`.

## Core Technical Rules

- **Coordinates:** Y-up in both modes. 2D uses pixels (`1 world unit = 1 px` at zoom `1.0`, default gravity `[0.0, -920.0]`). 3D is right-handed meters (`+Y` up, `+Z` front, default `gravity_3d: [0.0, -9.81, 0.0]`).
- **Colors:** All `[r, g, b, a]` values across components, UI, and lighting are sRGB in `[0.0..1.0]`.
- **2D vs 3D Isolation:** In `Mode3D` (`set_view_mode("3d")`), use 3D meshes, `Billboard3D` (for 2.5D sprites/standees/cards as well as particles), `ParticleEmitter3D`, `Light3D`, `env3d`, and screen-space `UiElement`; pixel-space `Sprite2D`/`TileMap2D`/`ParticleEmitter2D` are ignored in `Mode3D`.
- **Camera:** Every rendered scene needs an active `Camera` (`mode: "ortho2d"` in 2D, `mode: "perspective3d"` or `"ortho3d"` with `ortho_height` in 3D/2.5D). Secondary cameras with `render_target` render offscreen to virtual texture `"rt:<name>"`. Configure `virtual_height`/`virtual_width` and `aspect_mode` (`"fit"`, `"expand"`, `"cover"`) deliberately for multi-aspect 2D framing.
- **3D Materials on GLB & Custom Shaders:** Specify explicit `material3d.mode: "tint" | "override" | "replace"` (or `slot_overrides`) rather than relying on legacy auto-replacement; set `material3d.tile_size_m` for metric tiling on scaled architecture (leave `null` for unwrapped UV atlases) and inspect channels via `inspect_materials`. Custom 3D shaders use `material3d.shader` (`"builtin:hologram|water|crt|paper"` or a project `.wgsl`) with `material3d.shader_params: [x, y, z, w]`.
- **2D Physics & Depth:** Moving bodies need `velocity`, `collider2d`, and `rigidbody2d` (`gravity_scale: 0.0` for top-down; `drag: 0.0` when setting velocity directly every frame). For top-down `y_sort: true`, share one gameplay `layer`, set `pivot: [0.5, 0.0]` or `y_sort_offset`, and use lower-footprint colliders on tall props.
- **Project Hygiene:** Keep all asset paths project-relative (`"assets/textures/..."`, `"scripts/..."`), use built-in MCP generators instead of writing external Python/Node asset generator scripts when covered, always `save_scene` before play mode, and never leave script or audio errors in `get_logs`.

## References

- `references/model3d-craft.md` — `.model3d.rhai` DSL signatures, primitive selection, rigging/skinning, and material finish recipes.
- `references/quality-and-polish.md` — Technical craft notes for 3D assembly, `y_sort`, multi-aspect cameras, and verification workflows.
- `references/scene-and-physics.md` — Camera, 2D layers/lighting, physics, built-in controllers, narrative components, `Terrain3D`, and UI layout.
- `references/game-ui-atlas.md` — Non-AI-slop genre UI reference atlas (6 genre families, landmark games, FloprEngine palettes/recipes, `Keycap`/slanted bars/world anchors).
- `references/rhai-and-testing.md` — Rhai callbacks, full API patterns, `verify_playtest` phases/assertions, and export checks.
