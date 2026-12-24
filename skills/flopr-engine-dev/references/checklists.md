# Flopr Developer Checklists

## 1. Adding or Modifying a Component Field

1. Add the field in `crates/flopr_core/src/components.rs` with `#[serde(default ...)]` (and `skip_serializing_if` if `Option`) so old `.ron` scenes and prefabs keep loading.
2. Update any `Default` impl, helper methods (`world.rs`, `physics.rs`), and picking/bounds math in `flopr_core`.
3. Update all struct literals (no missing field errors) across:
   - `crates/flopr_core/src/lib.rs` (tests)
   - `crates/flopr_editor/src/{hierarchy.rs, templates.rs, inspector.rs}`
   - `crates/flopr_render/src/lib.rs` (tests)
   - `crates/flopr_script/src/lib.rs` (tests)
   - `crates/flopr_mcp/src/lib.rs` (tests)
4. Wire rendering in `crates/flopr_render` (`batch2d.rs`, `ui_pass.rs`, `lib.rs`, converting any `[f32; 4]` sRGB colors once via `types::srgb_rgba_to_linear`).
5. Expose the field in `crates/flopr_editor/src/inspector.rs` (using `edit_srgb_rgba` / `edit_srgb_rgb` for colors, `self.track_inspector_edit(&resp)` on drag values, `undo_needed = true` on discrete toggles).
6. Update `crates/flopr_mcp/src/lib.rs`:
   - `get_engine_api` component schema JSON
   - `apply_entity_patch` (both variant creation AND existing variant update arms for `UiKind`)
   - `set_project_settings` / `set_scene_settings` if workspace/scene-level.
7. Update `skills/flopr-engine/` docs (`SKILL.md`, `references/scene-and-physics.md`).
8. Add unit tests (including RON backward-compatibility in `flopr_core`).

## 2. Adding a Rhai API Function

1. If read-only from world state: copy it into `SceneSnapshot` (`snapshot.rs`) or `SharedScriptFrame` in `prepare_frame` (`flopr_script/src/lib.rs`).
2. If mutating world/UI state: add a helper on `EngineWorld` (`flopr_core/src/world.rs`), push a deferred enum variant onto `SharedScriptFrame` (`flopr_script/src/state.rs`), and apply it in `apply_frame_results` (`flopr_script/src/lib.rs`).
3. Register both `foo(name, ...)` and `foo_by_id(id, ...)` where applicable in `crates/flopr_script/src/api.rs`. Remember Rhai distinguishes `f64` and `i64` in script parameters.
4. Add the signature to `rhai_api_reference()` in `crates/flopr_script/src/api.rs` so `get_engine_api` returns it accurately.
5. Document in `skills/flopr-engine/references/rhai-and-testing.md` and add a test in `crates/flopr_script/src/lib.rs` (remember `ScriptHost::step_world` runs `run_update` before `step_physics`).

## 3. Adding or Updating an MCP Tool

1. Implement the dispatch arm in `EngineRuntime::execute_tool` (`crates/flopr_mcp/src/lib.rs`).
2. Add the JSON Schema entry in `mcp_tool_definitions()` (`crates/flopr_mcp/src/lib.rs`).
3. Update `skills/flopr-engine/` if agents should call the tool.
4. Add a unit test in `flopr_mcp/src/lib.rs` AND verify `target\release\flopr_mcp.exe --headless` lists the tool on `tools/list`.

## 4. Modifying Rendering, Colors, UI Pass, or Camera Fit

1. Colors in vertex buffers, clear colors, and UI geometry MUST pass through `srgb_to_linear` / `srgb_rgba_to_linear` before writing to `Rgba8UnormSrgb` targets. Do NOT apply `srgb_to_linear` to `egui` inspector inputs or PNG textures sampled via sRGB views.
2. Keep `OffscreenTarget.unorm_view` registered with `egui-wgpu` in `crates/flopr_editor/src/main.rs` on both initial creation and resize.
3. For `CameraAspectMode::Fit`: preserve clear pure-black (`wgpu::Color::BLACK`) on `rpass`, draw `letterbox_clear` quad inside frustum when `is_letterboxed`, constrain `rpass` + `postprocess::render_lightmap_and_composite` + `world_rect_to_scissor` to `vp`, and anchor UI inside `world.compute_camera_viewport_rect`.
4. Always write headless-safe render tests (`let Ok(...) = SceneRenderer::new_headless() else { return; };`) verifying pixel output where behavior affects framing or colors.

## 5. Testing, Release Build, and Skill Sync

1. Note on Windows: `target\release\flopr_editor.exe` or `dist\Flopr\flopr_mcp.exe` may be locked while an editor/MCP session is running; close `Flopr.exe` (`flopr_editor.exe`) before building release binaries (`scripts/build_release.ps1` automatically moves locked `dist\Flopr\*.exe` aside to `*.old.*`).
2. Keep Rust files (`crates/`) free of emojis and obvious "what" comments; add concise `//!`/`///` docs and `// INVARIANT:`/`// WHY:` comments for cross-crate contracts, coordinate/color spaces, and non-obvious math or ordering.
3. Run:
   - `cargo test --locked --workspace`
   - `.\scripts\build_release.ps1` (NOTE: overwrites `dist\Flopr\`; stage to a separate portable folder when testing locally without altering an installed bundle)
   - Sync skills (`skills\flopr-engine` and `skills\flopr-engine-dev` -> `%USERPROFILE%\.codex\skills\` and `%USERPROFILE%\.gemini\config\skills\`) only when requested or cutting a release, confirming identical SHA-256 hashes.
