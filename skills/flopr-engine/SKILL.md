---
name: flopr-engine
description: Build, script, test, and export 2D and 3D games in Flopr using the flopr_engine MCP server, Rhai scripts, and asset generation skills. Use when creating or editing a Flopr game project, scenes, prefabs, tilemaps, UI, 3D models, or Rhai gameplay scripts.
---

# Flopr

Build complete 2D and 3D games through `flopr_engine` MCP tools without guessing component schemas or Rhai APIs.

## Workflow

1. Call `open_project` or `create_project` (creates `project.ron` with `ui_reference_size: [1280.0, 720.0]`, `scenes/main.ron`, `scripts/`, `prefabs/`, `assets/textures/`, `assets/audio/`).
2. Call `get_engine_api` once to load the exact component schemas, default input map, and Rhai function list (2D & 3D). Do not guess API names.
3. Call `set_art_direction` to lock `art_direction.ron` (palette, typography, non-generic `ui_archetype`, motion budget, and forbidden slop patterns) BEFORE generating assets or UI.
4. For any full game (and every multi-minute/multi-scene project), call `set_story_bible` (`story_bible.ron` via Verbalized Sampling with `>= 5` `title_candidates`, teleological `ending_hook`, `>= 3` `grounded_details`, and character `voice_rules`/`max_words`) and `set_pacing_spec` (`pacing_spec.ron`: `target_playtime_minutes`, multi-phase tension/verb/`rule_breaker` arc, traversal `playable_span` vs `move_speed` math, combat TTK, Sources/Sinks economy, and `progression_graph`) BEFORE building scenes.
5. Generate 2D/3D visual and audio assets directly into the project:
   - Pixel-art sprites or spritesheets via `generate_pixel_sprite` (pass `preview_scale: 4` or `8` and inspect the returned preview image or saved `preview_path` PNG; supports `selective_outline`, `dither_gradient`, `noise_texture`, `shaded_polygon`, `capsule`, `bezier`, `layer`).
   - Stylized non-pixel HD 2D sprites, props, UI frames/9-slices, or spritesheets via `generate_art` (2D SDFs + smooth-union CSG, cel/soft-bevel/metallic shading, surface textures, tinted outlines, hierarchical `parent`/`pivot` layers, `animation` keyframes, deterministic `scatters`, and batch `variants`; set `pixel_art: false` on `Sprite2D` / `UiNode`).
   - Multi-part PBR/stylized/clay/cel 3D `.glb` models via `generate_model3d` (read `references/model3d-craft.md` before building characters or hero props):
     - **Programmable 3D Characters, Creatures & Hero Assets (`.model3d.rhai` — Primary Recommended Path)**: pass `script` or `script_file` using the native Rhai `bmesh`-style DSL (`v3`, `pow`/`min`/`max`/`atan2`/`smoothstep`/`catmull_rom`/`bezier3`/`superellipse`; `loft`, `shell`, `ribbon`, `sweep`, `branch_loft`, `subdiv_cube.deform`, `extrude_2d`, `bevel_box`, `bevel_cylinder`, `mesh_vf`/`mesh_vfu`; `.subdivide`/`.solidify`/`.crease_normals`/`.weld`/`.bend`/`.taper`; `.uv_planar`/`.uv_cylindrical`/`.uv_box`/`.uv_rect`; raycast `project_poly`/`project_stroke`; `cel_mat`/`clay_mat`/`ink_mat`/`mat` with `pixel_art: true` for PS1 textures; `add_bone` + analytical `bind_weights(|p| #{...})` + `add_anim`/`set_anim_interp`/`key_rot`/`key_pos`/`key_scale`).
     - **Hard-Surface Precision (JSON/RON or Rhai)**: crisp polygonal `BevelBox`/`bevel_box`, `BevelCylinder`/`bevel_cylinder`, `PanelFrame` (recessed louver panels), `OpticLens` (`Housing`/`Lens`), polygonal `Bevel` modifier, tileable `PanelLines`/`CarbonFiber`/`BrushedMetal` PBR maps, and curvature (`edge_wear`/`cavity_strength`).
     - **Seamless Organic SDF & Declarative Builders (JSON/RON)**: isotropic narrow-band Surface Nets `Sdf` supporting `Material`/`MaterialZone` and `Paint`/`PaintZone`, `CappedCone`, `Extrude2D`, `Revolve2D`, `ChamferUnion`, `ChamferSubtract`, `SmoothUnion`, `SplineTube`, `SectionLoft`, `SubdMesh`, `Lathe`, `Loft`, `HumanoidBody` + `Garment`.
     - Pass `anchor_to_ground: true` (and `reference_path` whenever a reference image exists), inspect `preview_mode: "head_sheet"` / `"character_sheet_full"` / `"character_sheet"` / `"turnaround"` / `"anim_strip_dual"`, check `proportions` and `part_triangles`, and fix every reported warning before spawning with `mesh: { kind: "asset", asset_path: "..." }`.
   - Sound effects via `generate_sfx` (or `floprsfx`) into `assets/audio/`, and seamless looping procedural music via `generate_music` (`.wav` or `.music.ron`) into `assets/audio/`.
6. Build a **1-scene Vertical Slice first** (movement, core interaction, win/lose, audio, UI, `verify_playtest`) before scaling into full content. For multi-stage or longer (`>= 10m`) games, split levels into `scenes/*.ron`, store item/wave/dialogue tables in `data/*.ron` loaded via `load_ron`, keep `.rhai` modules cohesive (`<= 500–750` lines max), and wire built-in gameplay/narrative components (`platformer2d`, `topdown2d`, `third_person3d`, `interactable`, `dialogue`, `quest_tracker`) before writing Rhai code.
   - Prefer `build_scene_blueprint` for constructing whole 2D/3D levels in one call (`view_mode`, `scene_settings`/`env3d`, `terrain3d` presets with `flatten_zones`, autotiled `tilemaps` via `fill_rects` + `autotile`, `groups` hierarchy with recursive `children`, `snap_to_surface: true`, `auto_collider3d`, `scatter_groups`, nested `ui`, layout check, and `save_scene`).
   - Prefer `build_ui_screen` to create complete themed UI trees (`preset: "hud_minimal" | "dialogue_box" | "quest_hud" | "title_menu" | "pause_modal"`, or custom nested `root` / `elements` with `children`), automatically inheriting palette and fonts from `art_direction.ron` and checking layout.
   - Attach built-in gameplay components (`platformer2d`, `topdown2d`, `third_person3d`, `interactable`, `dialogue`, `quest_tracker`) directly to player/NPC entities instead of writing hundreds of lines of Rhai boilerplate for coyote time, jump buffering, camera follow, prompts, dialogues, or quest state.
   - Use built-in procedural 3D PBR materials (`material3d.pattern`: `grass`, `stone`, `brick`, `wood`, `metal`, `sand`, `snow`, `cobble`, `grid`) and `terrain3d` (`flat`, `rolling_hills`, `alpine_valley`, `island`, `canyon`, `mesa`) before hand-authoring ground textures.
   - Use `spawn_entity` / `spawn_entities` / `update_entity` / `update_entities`, `scatter_entities`, `set_tiles`, `set_scene_settings`, `set_project_settings`, `save_prefab`, `write_script`, `query_entities(summary: true)`, then run `validate_project`, `inspect_ui_layout`, `inspect_scene_layout`, `audit_slop`, and `save_scene`.
7. Verify gameplay and pacing automatically via `verify_playtest` (ordered `phases` with `steps`, `click_ui`, `set_globals`, physics/grounded/peak/movement/narrative/quest/UI/layout/error-log `assertions`, clean `stop_play` restore, and failure/final screenshots) and `simulate_pacing` (`speedrun`/`median`/`cautious` Monte-Carlo estimates, progression graph BFS, and `multi_scene_chain` headless verification) alongside `audit_slop` and targeted `run_input_sequence` + `screenshot` inspections before calling any game done.
8. Export when requested via `export_game` (`target: "native"` with `pack_assets: true` for a single `game.fpk` bundle, `"wasm"`, or `"android"`).

## Core Rules

- 2D world is Y-up; 1 world unit equals 1 pixel at camera zoom `1.0`. Default 2D gravity is `[0.0, -920.0]`.
- 3D world is Y-up (right-handed, meters); default 3D gravity (`gravity_3d`) is `[0.0, -9.81, 0.0]`. Use `set_view_mode("3d")` and an active `Camera` with `mode: "perspective3d"`, plus optional `material3d`, `light3d`, `billboard3d`, `particles3d`, `animator3d`, `collider3d`, `rigidbody3d`, `character3d`, and scene `env3d` (procedural sky, directional sun + CSM shadows, IBL, fog, AgX/ACES/Neutral/Reinhard tonemapping, `preset: "studio"|"daylight"|"stylized"|"scifi"`).
- All `[r, g, b, a]` colors across components, UI, and lighting are sRGB values in `[0.0..1.0]`.
- Keep 2D and 3D entities decoupled per scene view mode: `Mode3D` renders only 3D meshes, billboards, 3D particles, sky/grid, and screen-space UI (pixel-space `Sprite2D`/`TileMap2D`/`ParticleEmitter2D` are excluded in `Mode3D`).
- **Never write external Python/Node/shell asset generators** (no `geometry.py`, `models.py`, or custom `.glb`/`.png`/`.wav` scripts) and never grep `FloprEngine` engine source code as a workaround. Always use the built-in MCP generators (`generate_model3d`, `generate_art`, `generate_pixel_sprite`, `generate_sfx`, `generate_music`). If `generate_model3d` is missing from your active MCP tool list, stop immediately and ask the user to restart the `flopr_engine` MCP server.
- For top-down characters and props with depth sorting, set `pivot: [0.5, 0.0]` (bottom-center), `y_sort: true`, and `y_sort_offset` (local Y foot baseline relative to pivot).
- A moving physics body needs `velocity`, `collider2d`, and `rigidbody2d`. For top-down games, set `gravity_scale: 0.0`.
- Always include an active `Camera` entity (`mode: "ortho2d"`) or nothing renders as expected.
- Always organize scenes with more than ~5 entities into logical `tag: "group"` folder entities (such as `Systems`, `World` or `Rooms`, `Characters`, `Projectiles`, `UI`, `Lighting`) via `build_scene_blueprint` (`groups`) or `parent` (`numeric ID` or entity name string). Never leave large scenes as a flat root list.
- Avoid writing manual Rhai physics/movement/dialogue boilerplate when `platformer2d`, `topdown2d`, `third_person3d`, `interactable`, `dialogue`, or `quest_tracker` cover the mechanic natively; reserve Rhai scripts for game-specific rules, hazards, pickups, and win/loss flow.
- All asset paths are relative to the project root (for example `"assets/textures/hero.png"`, `"assets/audio/jump.wav"`, `"scripts/player.rhai"`).
- Always call `save_scene` after scene edits and before entering play mode so stop restores the edited scene cleanly.
- Never leave script or audio errors in `get_logs`.

## Quality Bar & Anti-Shortcut Rules

- For playable 3D characters and featured NPCs, prefer `generate_model3d` with `script` or `script_file` (`.model3d.rhai`) using shared joint variables, `subdiv_cube.deform` heads/hands, cohesive `shell` + `ribbon` hair, raycast `project_poly`/`project_stroke` eyes/mouths (consolidated into `eye_sclera`, `eye_pupils`, `face_ink`), and analytical `bind_weights` instead of standalone JSON macro tubes. Keep character triangle counts lean (~4k–15k tris), inspect `character_quality`, `character_sheet`, and `anim_strip_dual` across all angles, and compare front/profile/gameplay renders against the reference. See [3D craft and modular character workflow](references/quality-and-polish.md#2-3d-craft-stylization-decals--turnaround-verification).
- Use `SectionLoft` for shaped volumes, `detail_weight` on silhouette-critical parts when using a triangle budget, and ankle pivots on boots below the shins. Inspect the exported `character_quality`, the front/side walk strip and the character at play speed. A hero with several clip names can still move as a single rigid object.

- **No AI-slop UI or placeholders:** never reuse the generic dark translucent rounded card + 1px border + eyebrow + 2-line title template across games, and never leave unpainted rectangles or 1-frame sliding characters. Configure `art_direction.ron` (`set_art_direction`), `default_font`, and `ui_reference_size`, craft genre-fitting UI (9-slice frames, full-bleed diegetic, editorial, or terminal layouts), animate UI & characters (`tween_*`, `SpriteAnimation` / `Animator3D`), and require `audit_slop` (`passed: true`).
- **Inspect every asset preview:** pass `preview_scale` to `generate_pixel_sprite` and visually inspect the returned preview image or saved `preview_path` PNG (and `generate_art` outputs) before placing sprites in scenes.
- **Verify spatial placement & occlusion visually:** put top-down props and characters on the same `layer` with `y_sort: true`, `pivot: [0.5, 0.0]` / `y_sort_offset`, and lower-footprint base colliders. Inspect `screenshot(show_grid: true, show_colliders: true)` for layout alignment AND clean runtime screenshots walking both **above** and **below** tall furniture.
- **Frame the camera deliberately:** configure `virtual_width`/`virtual_height` and `aspect_mode` (`"fit"` or `"expand"`) and inspect captures at both 16:9 and non-16:9 sizes so no void gaps or weird borders appear.

## References

- Read `references/model3d-craft.md` for the 3D primitive selection matrix, hard-surface/humanoid recipes, and PBR material/tonemap rules.
- Read `references/quality-and-polish.md` before designing rooms, sprites, animations, menus, or HUD layouts.
- Read `references/scene-and-physics.md` for camera, layers, animation clips, physics, tilemaps, prefabs, and UI layout rules.
- Read `references/rhai-and-testing.md` for Rhai scripting patterns, globals, audio/UI helpers, and the MCP verification loop.
