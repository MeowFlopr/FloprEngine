# FloprEngine 3D Architecture and Engineering Rules

This document defines the mandatory architectural rules, invariants, and phased roadmap for 3D support in FloprEngine.

## 1. Hard Engineering Rules

1. **File Size Cap (Mandatory):**
   - Target 300 to 900 lines per file.
   - Hard ceiling: **1,500 lines** per `.rs` or `.wgsl` file. If a module grows beyond this, split it into focused submodules immediately.
   - Do NOT bloat existing monoliths (`crates/flopr_core/src/components.rs`, `crates/flopr_core/src/physics.rs`, `crates/flopr_render/src/lib.rs`, `crates/flopr_editor/src/viewport.rs`, `crates/flopr_editor/src/inspector.rs`). Only add thin delegation hooks there; place all new 3D logic inside dedicated crates or `scene3d/`, `render3d/`, and `editor3d/` submodules.

2. **Code Style (`no-comments-no-emoji`):**
   - Zero comments in all Rust and WGSL source files (except compiler/linter attributes like `#[allow(...)]`).
   - Zero emojis in code, docs, logs, or responses (only country flags if denoting locales).

3. **Color Space and HDR Pipeline Contract:**
   - All serialized component, material, light, and environment colors (`[f32; 3]` / `[f32; 4]`) are stored in **sRGB** `[0.0..1.0]`.
   - Convert CPU-uploaded uniforms and vertex colors via `srgb_to_linear` / `srgb_rgba_to_linear` once before GPU upload.
   - Albedo and emissive textures use `Rgba8UnormSrgb`. Normal, metallic-roughness, and ambient occlusion maps use linear `Rgba8Unorm`.
   - 3D scene rendering targets an intermediate `Rgba16Float` HDR buffer -> HDR bloom -> ACES/Reinhard tonemapping -> `target_view` (`Rgba8UnormSrgb`).
   - `egui` continues to bind `OffscreenTarget.unorm_view` (`Rgba8Unorm`). Editor color pickers always use `edit_srgb_rgba` / `edit_srgb_rgb`.

4. **RON Schema Backward Compatibility:**
   - Every new field on `EntityData`, `SceneData`, `Mesh3D`, `Camera`, `ProjectConfig`, or other serialized structs MUST use `#[serde(default)]` (and `skip_serializing_if` where appropriate).
   - Legacy 2D scenes and [`projects/demo_3d_outpost/scenes/main.ron`](../projects/demo_3d_outpost/scenes/main.ron) must continue to deserialize and pass tests without migration.

5. **2D vs 3D Space Isolation:**
   - When `is_3d` is active (`ViewMode::Mode3D` or `CameraMode::Perspective3D`), NEVER render pixel-space `Sprite2D`, `TileMap2D`, or `ParticleEmitter2D` into the 3D perspective camera.
   - 3D mode renders only 3D components (`Mesh3D`, `Billboard3D`, `ParticleEmitter3D`, sky, infinite 3D grid, 3D debug gizmos/colliders) plus optional screen-space `UiElement` overlay.

6. **Zero External 3D Physics Dependencies:**
   - All 3D physics (`flopr_physics3d`) is implemented in pure Rust + `glam`, matching the self-contained philosophy of 2D physics.

7. **Multi-Layer Feature Parity:**
   - Every 3D component or capability is wired across `flopr_core` -> `flopr_render` / `flopr_script` -> `flopr_editor` -> `flopr_mcp` -> `skills/flopr-engine` and `skills/flopr-engine-dev`.

## 2. Crate and Module Layout

- `crates/flopr_physics3d/`: pure-Rust 3D physics (`shapes.rs`, `bvh.rs`, `broadphase.rs`, `gjk_epa.rs`, `narrowphase.rs`, `solver.rs`, `character.rs`, `queries.rs`).
- `crates/flopr_mesh/`: procedural AI-friendly 3D model generator (`spec.rs`, `sdf3d.rs`, `surface_nets.rs`, `decimate.rs`, `builders.rs`, `uv_ao.rs`, `glb_export.rs`).
- `crates/flopr_core/src/scene3d/`: `components3d.rs`, `mesh_data.rs`, `primitives3d.rs`, `skeleton.rs`, `gltf_io.rs`, `picking3d.rs`, `physics3d_bridge.rs`.
- `crates/flopr_render/src/render3d/`: `mod.rs`, `types.rs`, `culling.rs`, `mesh_cache.rs`, `material_gpu.rs`, `shadow_pass.rs`, `hdr_post.rs`, `debug_lines.rs`, plus `shaders3d/` (`pbr.wgsl`, `shadow.wgsl`, `sky.wgsl`, `grid3d.wgsl`, `tonemap.wgsl`, `debug3d.wgsl`, `billboard3d.wgsl`).
- `crates/flopr_editor/src/editor3d/`: `mod.rs`, `viewport3d.rs`, `gizmo3d.rs`, `picking3d.rs`, `inspector3d.rs`, `templates3d.rs`.
- `crates/flopr_script/src/api3d.rs`: 3D transform, physics, character, animation, material, light, and spatial audio bindings.
- `crates/flopr_mcp/src/tools3d.rs`: 3D entity patching, `get_engine_api` docs, and `generate_model3d`.

## 3. Phased Roadmap

### Wave 1: Core 3D, PBR Renderer, glTF 2.0, and 3D Editor
- Isolate 2D/3D spaces and add infinite anti-aliased `fwidth` 3D grid.
- Static GPU `Mesh3DCache`, glTF 2.0 / `.glb` loader, extended primitives (`Sphere`, `Capsule`, `Cylinder`, `Cone`, `Torus`).
- `Material3D` (PBR metallic-roughness, normal/AO/emissive maps, alpha modes, double-sided), `Light3D` (Directional, Point, Spot), `Environment3D` (procedural sky, hemisphere IBL, fog, exposure, ACES tonemap).
- 3-cascade CSM directional shadows + HDR `Rgba16Float` bloom + tonemap composite.
- `Billboard3D`, `ParticleEmitter3D`, `Animator3D` GPU linear-blend skinning.
- 3D editor viewport (Fly + Orbit + Pan + Frame), 3D raycast picking, 3D Move/Rotate/Scale gizmos, 3D inspector, and 3D PBR sandbox template.

### Wave 2: Pure-Rust 3D Physics, `flopr_mesh`, 3D Audio, Rhai, and MCP
- `crates/flopr_physics3d`: `Box`/OBB, `Sphere`, `Capsule`, `Cylinder`, `TriMesh` BVH, GJK/EPA, spatial hash broadphase, impulse solver + CCD, `CharacterController3D` (`move_and_slide`), raycast/sphere-cast/overlap queries.
- `crates/flopr_mesh`: `.model3d.ron` SDF + Surface Nets + QEM decimation + Lathe/Extrude/Loft/Subdiv + triplanar UV + AO bake + binary `.glb` export.
- `flopr_audio` 3D spatial sound (`PlaySfxSpatial3D`, `SetListener3D`), Rhai 3D API (`api3d.rs`), MCP 3D parity + `generate_model3d`.

### Waves 3-4: Depth Extensions (Implemented in v0.5.0 & Ongoing)
- **Implemented in v0.5.0**: half-res GTAO + bilateral blur, `Terrain3D` with presets & `flatten_zones` + `TriMeshBvh`, GPU instancing for opaque 3D meshes, procedural PBR surface maps (`MaterialPattern3D`), toon/cel quantization + `diffuse_wrap` + Fresnel rim + inverted-hull outlines, procedural sky clouds & horizon haze, `.model3d.rhai` programmable modeling DSL (`BranchLoft`, `SectionLoft`, raycast projection, analytical skinning, gait presets), PNG decals, `ThirdPersonController3D`, and 3D spatial audit/scatter tools.
- **Future Extensions**: Forward+/Clustered lighting, point/spot shadow atlas, SSR, reflection probes, custom 3D WGSL shaders, joints/ragdolls, physics islands/sleeping, IK, morph targets, NavMesh, LOD, and WASM/Android 3D adaptation.
