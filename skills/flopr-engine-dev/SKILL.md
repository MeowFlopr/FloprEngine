---
name: flopr-engine-dev
description: Develop, debug, test, and package the Flopr Rust workspace itself across core ECS/physics/UI, wgpu renderer, Rhai script runtime, audio/asset generators, MCP server, egui editor, and standalone player. Use when modifying Flopr engine source code in crates/ or skills/, not when merely building a game inside a project via MCP (use flopr-engine for building games).
---

# Flopr Developer Guide

Guide for modifying the Flopr Rust workspace (`edition = "2024"`, `resolver = "2"`).

## Workspace Crates

- `crates/flopr_core`: `EngineWorld`, `hecs` components (`components.rs`), serialization (`ProjectConfig`, `SceneData`, `PrefabData`, `EntityData`), 2D physics/UI step/picking (`physics.rs`), UI layout & world helpers (`world.rs`), tilemap tools, input state, `.fpk` asset pack.
- `crates/flopr_render`: `wgpu` 30 renderer (`lib.rs`), `OffscreenTarget` (`types.rs`), 2D batching (`batch2d.rs`), 3D meshes (`mesh3d.rs`), 2D lightmap & post-processing (`postprocess.rs`), bitmap & `ab_glyph` TTF font atlases (`font.rs`), UI pass (`ui_pass.rs`), texture & custom WGSL shader caches (`texture.rs`, `pipeline.rs`), chunked tilemaps (`tilemap_mesh.rs`).
- `crates/flopr_script`: Rhai host (`lib.rs`), registered script functions & `rhai_api_reference()` (`api.rs`), immutable per-tick `SceneSnapshot` (`snapshot.rs`), `SharedScriptFrame` & deferred mutation queues (`state.rs`), module loader (`module_resolver.rs`), value conversions (`convert.rs`).
- `crates/flopr_audio`: `rodio` playback, spatial panning, ambient channels, music crossfade, `.sfx.ron` / `.music.ron` resolution.
- `crates/flopr_sfx`, `crates/flopr_music`, `crates/flopr_pixel`, `crates/flopr_art`: procedural SFX, tracker music, pixel-art, and SDF/vector 2D art generators.
- `crates/flopr_mcp`: headless & JSON-RPC stdio MCP server (`EngineRuntime`, `apply_entity_patch`, `mcp_tool_definitions`, `.fpk`/WASM/Android export).
- `crates/flopr_editor`: `egui` 0.37 / `winit` desktop IDE (`main.rs`, `viewport.rs`, `inspector.rs`, `hierarchy.rs`, `templates.rs`, `undo.rs`, `sprite_editor.rs`, `sfx_editor.rs`, etc.).
- `crates/flopr_player`: standalone desktop/Android game runner (`winit` window, F11 fullscreen sync, `EngineWorld` + `ScriptHost` + `SceneRenderer` + `AudioEngine`).

## Hard Engine Invariants

1. **Color Space & `egui` Linear-Framebuffer Discipline:**
   - Stored component/UI/lighting colors (`[f32; 4]` / `[f32; 3]`) are **sRGB** in `[0.0..1.0]`.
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
   - Keep Rust files clean and self-documenting without comments or emojis (`no-comments-no-emoji` convention).
   - Keep `flopr_render` tests headless-safe (`let Ok(...) = SceneRenderer::new_headless() else { return; };`).

## Verification & Release Commands

- Run all workspace unit tests: `cargo test --workspace`
- Build & package release (`target\release\` + `dist\Flopr\`): `.\scripts\build_release.ps1`
- Sync engine skills after updating `skills\`: copy `skills\flopr-engine` and `skills\flopr-engine-dev` to both `C:\Users\flopercin\.codex\skills\` and `C:\Users\flopercin\.gemini\config\skills\` and verify SHA-256 parity.

## References

- Read `references/architecture.md` for crate/module boundaries, render pass flow, script snapshot/mutation queues, and editor/MCP structure.
- Read `references/checklists.md` for step-by-step modification checklists (components, Rhai APIs, MCP tools, rendering, release builds).
