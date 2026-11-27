# Flopr Architecture Map

## 1. Crate Dependency Graph

```text
flopr_core  <── flopr_audio, flopr_render, flopr_script
                  │             │             │
                  └──────┬──────┴──────┬──────┘
                         ▼             ▼
                    flopr_player   flopr_mcp   flopr_editor
                                     ▲   ▲          ▲
                 flopr_pixel ────────┘   │          │
                 flopr_art   ────────────┘          │
                 flopr_sfx   ───────────────────────┘
                 flopr_music ───────────────────────┘
```

- Keep domain/ECS/math/physics logic in `flopr_core`; keep `flopr_core` free of `wgpu`, `egui`, `rhai`, and `rodio`.
- Generators (`flopr_sfx`, `flopr_music`, `flopr_pixel`, `flopr_art`) are standalone crates consumed by `flopr_mcp` and `flopr_editor`.

## 2. Module Responsibilities

- **`crates/flopr_core/src/`**
  - `components.rs`: POD/serde component schemas (`Transform`, `Sprite2D`, `SpriteAnimation`, `AnimationPlayer`, `TileMap2D`, `ParticleEmitter2D`, `UiElement`, `UiKind`, `UiAnchor`, `UiTextAlign`, `Mesh3D`, `Collider2D`, `RigidBody2D`, `Camera`, `CameraMode`, `CameraAspectMode`, `PointLight2D`, `PostProcessSettings`, `ProjectConfig`, `SceneData`, `EntityData`).
  - `world.rs`: `EngineWorld`, hierarchy (`world_matrix`, `world_transform`), camera helpers (`active_camera`, `camera_target_aspect`, `compute_camera_viewport_rect`), UI layout resolver (`resolve_all_ui_rects` anchored inside `compute_camera_viewport_rect`), UI/entity mutation helpers (`set_ui_color_by_*`, `set_ui_offset_by_*`, `set_ui_size_by_*`), `open_project`, `save_project_config`, scene/prefab I/O.
  - `physics.rs`: fixed-dt 2D physics, triggers/collisions, spatial queries (`raycast`, `overlap_*`), 2D editor picking (`pick_entity_2d`, `pick_entities_in_rect_2d`, `screen_to_world_2d`), UI hit-testing & interaction (`step_ui_buttons`, populating `hovered_ui_elements`, `hovered_ui_ids`, `clicked_ui_buttons`, `focused_ui_id`).
  - `pack.rs`: `.fpk` binary asset pack reader/writer; `tilemap_tools.rs`: A* pathfinding & tile helpers; `input.rs`: keyboard/mouse/gamepad/touch state.

- **`crates/flopr_render/src/`**
  - `types.rs`: `Vertex`, `CameraUniform`, `srgb_to_linear`, `srgb_rgba_to_linear`, `OffscreenTarget` (`texture`, `view` in `Rgba8UnormSrgb`, `unorm_view` in `Rgba8Unorm`), `RenderOptions`.
  - `lib.rs`: `SceneRenderer`, `ortho2d_half_extents`, `compute_camera` (returns `(view_proj, clear_color, is_3d, cam_center, frustum, vp)`), `world_rect_to_scissor`, `build_scene_geometry` (`letterbox_clear` backdrop quad, `y_sort` with `y_sort_offset`, selection outlines), `render_world`, `render_to_png`.
  - `batch2d.rs` & `mesh3d.rs`: CPU vertex builders; `push_quad_uv_params` and `push_pyramid` apply `srgb_rgba_to_linear`. Sprite quads & `push_selection_rect_2d` offset around `sprite.pivot`.
  - `postprocess.rs`: `render_lightmap_and_composite` (`light2d.wgsl` + `postprocess.wgsl`), applies `vp` viewport & scissor so `Fit` letterbox bars stay untouched black.
  - `ui_pass.rs`: `build_ui_geometry` renders `Panel` (drop shadows, texture/nine-slice, `corner_radius`, borders), `Label` (rich/plain TTF & bitmap + drop shadow), `Button` (`hover_color`, `pressed_color`, `corner_radius`, borders, texture/nine-slice), `ProgressBar`, `Image`, `Slider`, `Toggle`, `TextInput`, containers, scroll scissor clipping, and focus rings (`show_focus_ring`, `focus_color`), converting UI colors via `srgb_rgba_to_linear`.

- **`crates/flopr_script/src/`**
  - `snapshot.rs`: thread-safe read snapshot built before script callbacks.
  - `state.rs`: `SharedScriptFrame` (per-frame readable inputs: `hovered_ui_elements`, `hovered_ui_ids`, `clicked_ui_buttons`, input, globals, snapshot; plus deferred mutation queues: `UiMutation`, `EntityMutation`, etc.).
  - `api.rs`: registers all Rhai functions on `rhai::Engine` and exposes `rhai_api_reference()`.
  - `lib.rs`: `ScriptHost` (`step_world`: `run_update` -> `world.step_physics` -> `dispatch_physics_callbacks`; `prepare_frame`, `apply_frame_results`, hot-reload cache).

- **`crates/flopr_editor/src/`**
  - `main.rs`: `EditorApp`, `egui-wgpu` viewport texture registration (uses `viewport_target.unorm_view`).
  - `viewport.rs`: gizmos, picking, camera pan/zoom (`EditorCameraOverride`), drag/box selection.
  - `inspector.rs`: `draw_inspector` & `draw_scene_inspector`; `edit_srgb_rgba` / `edit_srgb_rgb` helpers; edits all `Camera`, `Sprite2D`, `UiElement`, lighting, and post-process fields.
  - `hierarchy.rs` & `templates.rs`: entity creation presets and starter project templates.
  - `undo.rs`, `assets.rs`, `sprite_editor.rs`, `sfx_editor.rs`, `script_editor.rs`, `profiler.rs`, `settings_ui.rs`, `hub.rs`, `project_files.rs`.

- **`crates/flopr_mcp/src/` & `crates/flopr_player/src/`**
  - `flopr_mcp/src/lib.rs`: `EngineRuntime`, `execute_tool`, `get_engine_api`, `apply_entity_patch`, `mcp_tool_definitions`, headless/stdio JSON-RPC loop, WASM & `.fpk` export.
  - `flopr_mcp/src/android_export.rs`: Gradle/Android export scaffolding.
  - `flopr_player/src/lib.rs`: desktop/Android runtime window loop, F11 fullscreen toggle syncing `self.world.fullscreen`, audio/script/render stepping.

## 3. Data Flow Per Runtime Frame

1. Window events update `world.input` (`flopr_player` / `flopr_mcp::simulate_input`).
2. `ScriptHost::step_world(&mut world, dt)`:
   - `run_update`: builds `SceneSnapshot`, populates `SharedScriptFrame` (`hovered_ui_*`, `clicked_ui_*`, etc.), executes `on_update(dt)`, applies deferred mutations (`UiMutation`, `EntityMutation`, spawns/despawns).
   - `world.step_physics(dt)`: steps bodies/colliders, particles, timers/tweens, and `step_ui_buttons` (computes new `hovered_ui_*`, `clicked_ui_*`, `focused_ui_id`, UI events).
   - `dispatch_physics_callbacks`: fires `on_collision*` / `on_trigger*`.
3. `SceneRenderer::render_world`: clears target (pure black if letterboxed), draws world + lightmap + postprocess constrained to `vp`, then draws screen-space UI (`ui_pass`) inside orthographic `[0..w, 0..h]` using `resolve_all_ui_rects` (already anchored inside `vp`).
