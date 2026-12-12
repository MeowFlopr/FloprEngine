---
name: flopr-engine-dev
description: Develop, debug, test, and package the Flopr Rust workspace itself across core ECS/physics/UI, wgpu renderer, Rhai script runtime, audio/asset generators, MCP server, egui editor, and standalone player. Use when modifying Flopr engine source code in crates/ or skills/, not when merely building a game inside a project via MCP (use flopr-engine for building games).
---

# Flopr Developer Guide

Guide for modifying the Flopr Rust workspace (`edition = "2024"`, `resolver = "2"`).

## Workspace Crates

- `crates/flopr_core`: `EngineWorld`, `hecs` components (`components.rs`), serialization (`ProjectConfig`, `SceneData`, `PrefabData`, `EntityData`), 2D physics/UI step/picking (`physics.rs`), UI layout & world helpers (`world.rs`), built-in controllers (`controllers/`), narrative/dialogue/quests (`narrative/`), cinematics (`cinematics.rs`), 3D scene/terrain/bridge (`scene3d/`), tilemap tools, input state, `.fpk` asset pack.
- `crates/flopr_physics3d`: pure-Rust + `glam` 3D rigidbody & character physics (`Box`/OBB, `Sphere`, `Capsule`, `Cylinder`, `TriMeshBvh`, GJK/EPA, PGS solver, CCD, `CharacterController3D`, raycast/overlap queries).
- `crates/flopr_render`: `wgpu` 30 renderer (`lib.rs`), `OffscreenTarget` (`types.rs`), 2D batching (`batch2d.rs`), 3D PBR/Toon/Clay/CSM/GTAO/Sky/Terrain/Instancing (`render3d/`), 2D lightmap & post-processing (`postprocess.rs`), bitmap & `ab_glyph` TTF font atlases (`font.rs`), UI pass (`ui_pass.rs`), texture & custom WGSL shader caches (`texture.rs`, `pipeline.rs`), chunked tilemaps (`tilemap_mesh.rs`).
- `crates/flopr_script`: Rhai host (`lib.rs`), registered script functions & `rhai_api_reference()` (`api.rs`, `api3d.rs`, `api_cinematics.rs`, `api_gameplay.rs`), immutable per-tick `SceneSnapshot` (`snapshot.rs`), `SharedScriptFrame` & deferred mutation queues (`state.rs`), module loader (`module_resolver.rs`), value conversions (`convert.rs`).
- `crates/flopr_audio`: `rodio` playback, 2D/3D spatial panning, ambient channels, music crossfade, `.sfx.ron` / `.music.ron` resolution.
- `crates/flopr_sfx`, `crates/flopr_music`, `crates/flopr_pixel`, `crates/flopr_art`, `crates/flopr_mesh`: procedural SFX, tracker music, pixel-art, SDF/vector 2D art, and `.model3d.rhai`/SDF 3D `.glb` generators.
- `crates/flopr_mcp`: headless & JSON-RPC stdio MCP server (`EngineRuntime`, `apply_entity_patch`, `build_scene_blueprint`, `build_ui_screen`, `verify_playtest`, `audit_slop`, `mcp_tool_definitions`, `.fpk`/WASM/Android export).
- `crates/flopr_editor`: `egui` 0.37 / `winit` desktop IDE (`main.rs`, `theme.rs`, `glass.rs`, `locale.rs`, `updates.rs`, `viewport.rs`, `editor3d/`, `inspector.rs`, `hierarchy.rs`, `templates.rs`, `undo.rs`, `sprite_editor.rs`, `sfx_editor.rs`, `bin/flopr_setup.rs`).
- `crates/flopr_installer`: self-extracting GPU Liquid Glass Windows installer & uninstaller (`wizard.rs`, `install.rs`, `bundle.rs`).
- `crates/flopr_player`: standalone desktop/Android game runner (`winit` window, F11 fullscreen sync, `EngineWorld` + `ScriptHost` + `SceneRenderer` + `AudioEngine`).

## Hard Engine Invariants

1. **Color Space & `egui` Linear-Framebuffer Discipline:**
   - Stored component/UI/lighting colors (`[f32; 4]` / `[f32; 3]`) are **sRGB** in `[0.0..1.0]`.
   - glTF 2.0 wire contract: `.glb` stores `baseColorFactor`, `emissiveFactor`, and vertex `COLOR_0` (including baked vertex AO) in **linear** space per glTF 2.0 spec (`flopr_mesh::glb_export` converts sRGB -> linear on export; `flopr_core::scene3d::gltf_io` converts `baseColorFactor`/`emissiveFactor` linear -> sRGB on import while keeping `COLOR_0` linear and `extras.flopr_rim_color` in sRGB; `flopr_render::render3d::mesh_cache` uploads `COLOR_0` linear without double-gamma).
   - Swapchain and offscreen scene targets use `Rgba8UnormSrgb` (GPU decodes sampled sRGB textures automatically and encodes output on write). Convert all CPU-uploaded vertex/clear/UI colors via `srgb_to_linear` / `srgb_rgba_to_linear` **once** before GPU upload.
   - `egui-wgpu` applies its own gamma transform assuming non-sRGB textures: always register `OffscreenTarget.unorm_view` (`Rgba8Unorm`) with `egui`, never the `Rgba8UnormSrgb` `view`.
   - In `flopr_editor`, always use `edit_srgb_rgba` / `edit_srgb_rgb` (`color_edit_button_srgba` / `color_edit_button_srgb`), never `color_edit_button_rgba_unmultiplied` / `color_edit_button_rgb`.

2. **RON Schema Backward Compatibility:**
   - Every new field added to serialized structs/enums (`Sprite2D`, `Camera`, `UiElement`, `UiKind`, `ProjectConfig`, etc.) MUST have `#[serde(default ...)]` (and `skip_serializing_if` where appropriate) plus a RON backward-compatibility test deserializing legacy scenes without the new fields.

3. **Camera Aspect & Pivot Parity Across Crates:**
   - `CameraAspectMode::{Expand, Fit, Cover}`, `virtual_width`, `virtual_height`, and `Sprite2D.pivot` math MUST match across `flopr_core::world::compute_camera_viewport_rect`, `flopr_core::physics::{screen_to_world_2d, pick_entity_2d, pick_entities_in_rect_2d}`, and `flopr_render::{ortho2d_half_extents, compute_camera, world_rect_to_scissor, batch2d}`.
   - UI layout resolves inside `compute_camera_viewport_rect(w, h)`, and `Fit` letterbox/pillarbox clears the full target to pure black before restricting viewport + scissor across scene, lightmap, and postprocess passes.

4. **Multi-Layer Feature Parity:**
   - New entity/component fields must be wired end-to-end across: `flopr_core` -> `flopr_render` / `flopr_script` -> `flopr_editor` (`inspector.rs`, `hierarchy.rs`, `templates.rs`) -> `flopr_mcp` (`get_engine_api`, `apply_entity_patch`, `mcp_tool_definitions` if tool added) -> `skills/flopr-engine/` + synced global skill folders.

5. **Execution & Test Discipline:**
   - `ScriptHost::step_world` runs `run_update -> step_physics -> dispatch_physics_callbacks`; `step_ui_buttons` populates hover/click state during `step_physics`.
   - Keep Rust files free of emojis and obvious "what" comments (`no-comments-no-emoji` convention); add concise `//!` / `///` module/API docs and `// INVARIANT:` / `// WHY:` comments for cross-crate contracts, coordinate/color spaces, non-obvious ordering, and tricky math.
   - Keep `flopr_render` tests headless-safe (`let Ok(...) = SceneRenderer::new_headless() else { return; };`).

6. **3D Architecture & File Size Discipline:**
   - Read `docs/3D_ARCHITECTURE.md` before modifying or extending 3D subsystems.
   - Keep every new `.rs` and `.wgsl` file strictly `<= 1,500` lines (target 300-900 lines) inside dedicated crates/submodules (`flopr_physics3d`, `flopr_mesh`, `scene3d/`, `render3d/`, `editor3d/`) rather than growing legacy monoliths.
   - Keep 2D and 3D render spaces strictly isolated (`Mode3D` never renders pixel-space `Sprite2D`/`TileMap2D`/`ParticleEmitter2D`).
   - Implement all 3D physics in pure Rust + `glam` (`flopr_physics3d`) with zero external physics crates.

## Motion and 3D quality checks

- Read `docs/AI_QUALITY_ROADMAP.ru.md` before changing the quality workflow. Keep `playtest/motion.rs` aligned with actual rendered glTF node evaluation and scene loads. Exercise interrupted crossfades, parented cameras, repeated requests and player skips at 30 and 60 fps. Keep the optional motion contract backward compatible.
- Keep `model_review.rs`, `character_quality.rs`, `tools3d/schema.rs` and `get_engine_api` consistent. Preserve `flopr_single_primitive` and `flopr_character` in glTF extras. For the silhouette comparison exclude the mesh only in the comparison pass. Preserve the active viewport and scene. Verify behavior with and without a GPU.
- Run `cargo test --locked -p flopr_mcp --lib playtest_regressions` and `cargo test --locked -p flopr_mcp --lib model_review`. When benchmarking, freeze the previous MCP and instructions before building and keep blind reviewer files separate from the key.

## Verification & Release Commands

- Run all workspace unit tests: `cargo test --workspace`
- Build & package release (`target\release\` + `dist\Flopr\`): `.\scripts\build_release.ps1`
- Sync engine skills after updating `skills\`: copy `skills\flopr-engine` and `skills\flopr-engine-dev` to `%USERPROFILE%\.codex\skills\` and `%USERPROFILE%\.gemini\config\skills\`, then verify SHA-256 parity.

## References

- Read `references/architecture.md` for crate/module boundaries, render pass flow, script snapshot/mutation queues, and editor/MCP structure.
- Read `references/checklists.md` for step-by-step modification checklists (components, Rhai APIs, MCP tools, rendering, release builds).
