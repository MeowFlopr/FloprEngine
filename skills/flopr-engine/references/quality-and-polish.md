# Technical Craft & Verification Reference

Practical guidelines for clean geometry, spatial alignment, camera framing, and runtime testing without prescribing any fixed UI layout, genre template, or narrative formula.

## 1. 3D Model Craft & Modular Assembly (`generate_model3d`)

- **Modular `.model3d.ron` / `.model3d.rhai` workflow:** For complex characters or multi-part hero props, split sources cleanly or use `spec_files` (ordered RON fragments sharing `materials`, `skeleton`, `parts`, and `animations`) or `import` in `.model3d.rhai`.
- **Coordinate alignment:** Use `world_coords: true` and `anchor_to_ground: true` (or `model_anchor_to_ground(true)`) so bottoms rest at `Y = 0.0`, or attach parts declaratively via `attach: { Surface: ... }` / `attach: { Socket: ... }`. Check returned `aabb_min`, `aabb_max`, `size`, and `warnings`.
- **Tool selection:**
  - `.model3d.rhai` (`subdiv_cube.deform`, `loft`, `branch_loft`, `shell`, `ribbon`, `sweep`, `extrude_2d`, `bevel_box`, `bevel_cylinder`, `project_poly`/`project_stroke`) for characters, creatures, garments, and parametric props.
  - `BevelBox`, `BevelCylinder`, `PanelFrame`, `OpticLens` + `Bevel` modifier for crisp hard-surface props.
  - `Sdf` (`SmoothUnion`, `ChamferUnion`, `CappedCone`, `SplineTube`, `MaterialZone`, `PaintZone`) for seamless organic volumes.
  - Procedural PBR surface maps (`Fabric`, `Leather`, `Fur`, `Wood`, `Stone`, `Brick`, `BrushedMetal`, `Noise`) or `decals` (`FrontSpherical` / `Front`) for texture detail.
- **Materials & shading:**
  - Stylized/cel: `toon_steps` (`2..4`) + tinted `shadow_color` + `outline_width` (`0.004..0.010`).
  - Soft clay/vinyl: `toon_steps: 0` or `1`, `diffuse_wrap: 0.45..0.75`, `outline_width: 0.0`, gentle `rim_strength`.
  - Contact AO (`ao_mode: "Auto" | "Fast" | "Quality"`) computes cross-part crevice shading at export.
- **Skeletal skinning:** Author `skeleton` joints (`Hip` -> `Knee` -> `Ankle` -> `Foot` for bipeds), bind with `AutoSmooth` (`bind_weights(|p| #{...})`) isolating mirrored limbs across `X = 0`, and drive blending via `crossfade_anim_3d` / `play_anim_3d_layer` / `set_bone_rotation_3d`.
- **Visual inspection:** Use `generate_model3d` `preview: true` (`turnaround`, `character_sheet`, `closeup`, `anim_strip`, `anim_strip_dual`), then `inspect_models` from the gameplay camera to check screen bounds, surface contact, and active clips.

## 2. Spatial Alignment & 2D/3D Placement

- Define room/level metrics before placing architecture so walls, floors, and doorways align cleanly without unintended gaps or blocked corridors.
- Use `snap_to_surface: true` (with optional `surface_offset`) and `auto_collider3d: true` (`"box"` / `"cylinder"` / `"capsule"` / `"sphere"`) when placing 3D props on floors, tables, or `Terrain3D`.
- Use `scatter_entities` for deterministic prop/foliage distribution (`min_spacing`, `seed`, `avoid_overlap`, `snap_to_surface`).
- Run `inspect_scene_layout` when diagnosing floating/sunken props, collider mismatches, or `y_sort` issues; use `screenshot(show_grid: true, show_colliders: true)` to verify doorway clearance and trigger zones visually.

## 3. Top-Down 2D Depth Sorting (`y_sort`)

- Put top-down actors and tall props on the same `layer` with `y_sort: true`, `pivot: [0.5, 0.0]` (or `y_sort_offset` at the foot baseline).
- Give tall furniture/trees a lower-footprint static collider covering only the base so characters can walk cleanly behind upper halves.

## 4. Camera Framing & Multi-Aspect Ratios

- Set `virtual_height` (and `virtual_width` when targeting an exact aspect) on `Ortho2D` cameras; choose `"fit"` for framed pixel/room views or `"expand"` when surrounding terrain covers wider screens cleanly.
- Capture screenshots at both 16:9 (`1280x720`) and non-16:9 (`1600x720` or `1024x768`) to confirm HUD widgets and world framing behave cleanly.

## 5. Multi-Scene & Modular Project Organization

- Start with a playable vertical slice in one scene, then split larger games into `scenes/*.ron`, data tables in `data/*.ron` (`load_ron`), reusable `prefabs/*.ron`, and modular `.rhai` files (`import`).
- Use `transition_to_scene` for smooth fades or `load_scene` for instant cuts, whichever suits the game's pacing.
- Native `Interactable`, `Dialogue`, and `QuestTracker` components are available whenever a project needs interaction prompts, branching conversations, or tracked objectives.

## 6. Verification Loop

1. Inspect `screenshot` captures across key game states (title/menu, active gameplay, overlays/modals, and `show_colliders: true` when tuning physics).
2. Run `validate_project`, `inspect_ui_layout` (no unintended overlaps or clipped text), and `audit_slop` (technical asset/transition/overlap check).
3. Run `verify_playtest` with real input phases (`steps`, `click_ui`) and `get_logs` to confirm mechanics, scene transitions, and zero runtime errors.
