# Flopr Architecture Map

## 1. Crate Dependency Graph

```text
flopr_physics3d ──► flopr_core  <── flopr_audio, flopr_render, flopr_script
                                       │             │             │
                                       └──────┬──────┴──────┬──────┘
                                              ▼             ▼
                                         flopr_player   flopr_mcp   flopr_editor
                                                          ▲   ▲          ▲
                                      flopr_pixel ────────┘   │          │
                                      flopr_art   ────────────┘          │
                                      flopr_mesh  ────────────┘          │
                                      flopr_sfx   ───────────────────────┘
                                      flopr_music ───────────────────────┘
```

- Keep domain/ECS/math/physics logic in `flopr_core` and `flopr_physics3d`; keep both free of `wgpu`, `egui`, `rhai`, and `rodio`.
- Generators (`flopr_sfx`, `flopr_music`, `flopr_pixel`, `flopr_art`, `flopr_mesh`) are standalone crates consumed by `flopr_mcp` and `flopr_editor`.

## 2. Module Responsibilities

- **`crates/flopr_physics3d/src/`**
  - Pure-Rust + `glam` 3D rigidbody & character physics (`shapes.rs`, `bvh.rs`, `gjk_epa.rs`, `narrowphase.rs`, `broadphase.rs`, `solver.rs`, `character.rs`, `queries.rs`) supporting OBB/Sphere/Capsule/Cylinder/TriMesh BVH, PGS/XPBD contacts, CCD substeps, `move_and_slide_3d`, `raycast_3d`, and `overlap_sphere_3d`.

- **`crates/flopr_mesh/src/`**
  - `section_loft.rs` builds anatomical cross-sections through the subdivision mesh builder. `gait.rs` emits phased walk and run tracks with optional ankle counter-rotation. `flopr_mcp/src/tools3d/model_sources.rs` assembles the base spec and ordered RON fragments from `generate_model3d` into one `Model3DSpec` before mesh compilation. `generate_model3d` and `audit_slop` share the exported character inspection in `flopr_mcp/src/character_quality.rs`. An explicit character marker round-trips through glTF root extras.
  - Procedural 3D model generator (`spec.rs`, `sdf3d.rs`, `sdf_eval.rs`, `sdf_split.rs`, `surface_nets.rs`, `decimate.rs`, `branch_loft.rs`, `builders.rs`, `stylized.rs`, `stylized_face.rs`, `attach.rs`, `subd.rs`, `uv_ao.rs`, `pbr_maps.rs`, `decal.rs`, `rig_skin.rs`, `glb_export.rs`, `lib.rs`): isotropic narrow-band Surface Nets SDF + QEF sharp features + sub-voxel `Material`/`Paint` splitting, `BranchLoft` continuous branching quad-cage subdivision with topological bone weighting, stylized character builders (`StylizedHead`, `HairLayer`, `HairLock`, `PleatedSkirt`, `AnimalEar`, `EarTuft`, `EyePair`, `StylizedMuzzle`), declarative `attach`, Catmull-Clark `SubdMesh`, Taubin/QEM decimation, solidified `Lathe`, beveled `Extrude`, Catmull-Rom `Loft`, `SubdivBox`, seam-split UVs + tangents, cosine-weighted contact AO, 1024px directional `decals`, procedural albedo/normal/metallic-roughness PBR maps (`Fabric`, `Leather`, `Fur`, etc.), `AutoSmooth` lateral/allowlist skinning, `world_coords` hierarchy, and glTF 2.0 `.glb` export.

- **`crates/flopr_core/src/`**
  - `components.rs`: POD/serde component schemas (`Transform`, `Sprite2D`, `SpriteAnimation`, `AnimationPlayer`, `TileMap2D`, `ParticleEmitter2D`, `UiElement`, `UiKind`, `UiAlign`, `UiAnchor`, `UiTextAlign`, `Mesh3D`, `Collider2D`, `RigidBody2D`, `Camera`, `CameraMode`, `CameraAspectMode`, `PointLight2D`, `PostProcessSettings`, `ProjectConfig`, `SceneData`, `EntityData`).
  - `controllers/{mod.rs, step.rs}`: built-in gameplay movement controllers (`PlatformerController2D`, `TopDownController2D`, `ThirdPersonController3D`) stepped inside `EngineWorld`.
  - `narrative/{mod.rs, runner.rs}`: built-in `Interactable`, `Dialogue` / `DialogueRunner`, and `QuestTracker` runtime evaluation, condition/effect execution, event emission, and UI sync.
  - `scene3d/`: 3D components (`Material3D`, `MaterialPattern3D`, `Terrain3D`, `Light3D`, `Environment3D`, `Billboard3D`, `ParticleEmitter3D`), procedural `terrain3d.rs` generator + `TriMeshBvh` caching, procedural PBR maps, skeletal animation (`skeleton.rs`), glTF 2.0 loader (`gltf_io.rs`), 3D editor picking (`picking3d.rs`), and 3D physics integration (`physics3d_bridge.rs`).
  - `world.rs`: `EngineWorld`, hierarchy (`world_matrix`, `world_transform`), camera helpers (`active_camera`, `camera_target_aspect`, `compute_camera_viewport_rect`), UI layout resolver (`resolve_all_ui_rects` anchored inside `compute_camera_viewport_rect`), UI/entity mutation helpers (`set_ui_color_by_*`, `set_ui_offset_by_*`, `set_ui_size_by_*`), `open_project`, `save_project_config`, scene/prefab I/O.
  - `physics.rs`: fixed-dt 2D physics, moving-platform carry, 3D emitter/animator/physics stepping, triggers/collisions, spatial queries (`raycast`, `overlap_*`), 2D editor picking (`pick_entity_2d`, `pick_entities_in_rect_2d`, `screen_to_world_2d`), UI hit-testing & interaction (`step_ui_buttons`).
  - `pack.rs`: `.fpk` binary asset pack reader/writer; `tilemap_tools.rs`: A* pathfinding, autotiling (`apply_autotile_9slice`) & tile helpers; `input.rs`: keyboard/mouse/gamepad/touch state.

- **`crates/flopr_render/src/`**
  - `types.rs`: `Vertex`, `CameraUniform`, `srgb_to_linear`, `srgb_rgba_to_linear`, `OffscreenTarget` (`texture`, `view` in `Rgba8UnormSrgb`, `unorm_view` in `Rgba8Unorm`), `RenderOptions`.
  - `render3d/`: modular 4x MSAA PBR/toon forward+ renderer (`pbr.wgsl` with `diffuse_wrap` clay/vinyl, warm terminator wrap, studio/sky IBL lobes, 12-tap Poisson PCF shadows, and `shadow_color`, `gtao.rs`/`gtao.wgsl`/`depth_prepass.wgsl` half-res GTAO + bilateral blur, CPU sRGB/normal mipmaps in `material_gpu.rs`, `outline.rs`/`outline.wgsl` inverted-hull ink contour, `shadow.wgsl` 3-cascade CSM, `sky.wgsl`, `grid3d.wgsl` `fwidth` infinite grid, `tonemap.wgsl` ACES/Reinhard + Bloom, `debug3d.wgsl`, `billboard3d.wgsl`), GPU mesh/material caches, frustum culling, strictly isolated from 2D sprite pass.
  - `lib.rs`: `SceneRenderer`, `ortho2d_half_extents`, `compute_camera` (returns `(view_proj, clear_color, is_3d, cam_center, frustum, vp)`), `world_rect_to_scissor`, `build_scene_geometry` (`letterbox_clear` backdrop quad, `y_sort` with `y_sort_offset`, selection outlines; 2D passes skipped in `Mode3D`), `render_world`, `render_to_png`.
  - `batch2d.rs` & `mesh3d.rs`: CPU vertex builders; `push_quad_uv_params` and `push_pyramid` apply `srgb_rgba_to_linear`. Sprite quads & `push_selection_rect_2d` offset around `sprite.pivot`.
  - `postprocess.rs`: `render_lightmap_and_composite` (`light2d.wgsl` + `postprocess.wgsl`), applies `vp` viewport & scissor so `Fit` letterbox bars stay untouched black.
  - `ui_pass.rs`: `build_ui_geometry` renders screen-space UI inside orthographic `[0..w, 0..h]`, converting UI colors via `srgb_rgba_to_linear`.

- **`crates/flopr_script/src/`**
  - `snapshot.rs`: thread-safe read snapshot built before script callbacks (includes `bodies_3d` for lock-free 3D raycasts/overlaps and `Animator3D` clip/playing state).
  - `state.rs`: `SharedScriptFrame` (per-frame readable inputs, `is_grounded_3d`, plus deferred mutation queues).
  - `api.rs`, `api3d.rs` & `api_gameplay.rs`: registers math stdlib, 2D/3D Rhai functions, and dialogue/interactable/quest APIs (`start_dialogue`, `start_quest`, `advance_quest`, etc.) and exposes `rhai_api_reference()`.
  - `lib.rs`: `ScriptHost` (`step_world`: `run_update` -> `world.step_physics` -> `dispatch_physics_callbacks` for 2D & 3D).

- **`crates/flopr_editor/src/`**
  - `main.rs`: `EditorApp`, `egui-wgpu` viewport texture registration (uses `viewport_target.unorm_view`).
  - `viewport.rs` & `editor3d/`: 2D and 3D viewports (`Fly/Orbit`, 3D ray picking, 3D Move/Rotate/Scale gizmos, `inspector3d.rs`, `templates3d.rs`).
  - `inspector.rs`: `draw_inspector` & `draw_scene_inspector`; `edit_srgb_rgba` / `edit_srgb_rgb` helpers; delegates 3D components & `env3d` to `editor3d::inspector3d`.
  - `hierarchy.rs` & `templates.rs`: entity creation presets and starter project templates.
  - `undo.rs`, `assets.rs`, `sprite_editor.rs`, `sfx_editor.rs`, `script_editor.rs`, `profiler.rs`, `settings_ui.rs`, `hub.rs`, `project_files.rs`.

- **`crates/flopr_mcp/src/`, `crates/flopr_installer/src/` & `crates/flopr_player/src/`**
  - `flopr_mcp/src/{lib.rs, tools3d.rs, tools3d/schema.rs, tools3d/model_sources.rs, gameplay.rs, composite.rs, playtest.rs, sim_seq.rs, preview3d.rs, spatial.rs, anti_slop.rs, design_pipeline.rs, activity.rs}`: `EngineRuntime`, `execute_tool`, `get_engine_api`, `apply_entity_patch`, `build_ui_screen`, `build_scene_blueprint`, `set_story_bible`, `set_pacing_spec`, `simulate_pacing`, `verify_playtest`, `run_input_sequence`, `generate_model3d`, `inspect_scene_layout`, `audit_slop`, `mcp_tool_definitions`, headless/stdio JSON-RPC loop, WASM & `.fpk` export.
  - `flopr_mcp/src/android_export.rs`: Gradle/Android export scaffolding.
  - `flopr_installer/src/{main.rs, wizard.rs, install.rs, bundle.rs, glass_gpu.rs, system.rs}`: self-extracting GPU Liquid Glass Windows setup/uninstaller and MCP client/skill installer (`flopr_setup.rs`).
  - `flopr_player/src/lib.rs`: desktop/Android runtime window loop, F11 fullscreen toggle syncing `self.world.fullscreen`, audio/script/render stepping.

## 3. Data Flow Per Runtime Frame

1. Window events update `world.input` (`flopr_player` / `flopr_mcp::simulate_input`).
2. `ScriptHost::step_world(&mut world, dt)`:
   - `run_update`: builds `SceneSnapshot`, populates `SharedScriptFrame` (`hovered_ui_*`, `clicked_ui_*`, etc.), executes `on_update(dt)`, applies deferred mutations (`UiMutation`, `EntityMutation`, spawns/despawns).
   - `world.step_physics(dt)`: steps bodies/colliders, particles, timers/tweens, and `step_ui_buttons` (computes new `hovered_ui_*`, `clicked_ui_*`, `focused_ui_id`, UI events).
   - `dispatch_physics_callbacks`: fires `on_collision*` / `on_trigger*`.
3. `SceneRenderer::render_world`: clears target (pure black if letterboxed), draws world + lightmap + postprocess constrained to `vp`, then draws screen-space UI (`ui_pass`) inside orthographic `[0..w, 0..h]` using `resolve_all_ui_rects` (already anchored inside `vp`).
