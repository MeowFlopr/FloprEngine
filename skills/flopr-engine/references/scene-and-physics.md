# Scene, Physics, and UI

## Camera and Coordinates

- World space is Y-up with origin `[0.0, 0.0]` at the center of the initial camera view.
- Use `Camera` with `mode: "ortho2d"`, `zoom: 1.0`, `active: true`, and optional `virtual_height` for resolution-independent scaling.
- Set `follow_target` to the player entity name, `follow_smooth` (default `8.0`), `bounds_min` / `bounds_max` to clamp camera movement, and `clear_color` for the backdrop.

## Sprites, Pixel Art, Lighting, and Animation

- Use `generate_pixel_sprite` to create procedural PNGs and spritesheets with built-in palettes (`edg32`, `pico8`, `db16`, `sweetie16`, `db32`, `gameboy`), `ramps`, `ops`, `frames`, `auto_outline`, and `preview_scale`.
- `layer: i32` draws low to high. Put backgrounds on negative layers, gameplay on `0..10`, foreground on higher layers. Enable `y_sort: true` for top-down depth sorting by Y.
- Set `pixel_art: true` for crisp nearest-neighbor filtering, `sheet_grid: [cols, rows]` with 0-based `frame`, optional `nine_slice`, `clip_rect`, and custom WGSL `shader` + `shader_params`.
- `SpriteAnimation` supports `clips: { name: { start_frame, end_frame, fps, looping } }` and `current_clip`. `AnimationPlayer` supports keyframe tracks, events, and crossfade blending (`crossfade_anim_player`).
- Use `set_scene_settings` to configure `light2d_ambient` and `post_process` (bloom, vignette, chromatic aberration, tint), and attach `PointLight2D` components to entities.
- Use `blend_mode: "additive"` on sprites or particles for glow, fire, and magic effects, and `parallax_factor` below `[1.0, 1.0]` for parallax backgrounds.

## 2D Physics

- Shapes: `box` (`half_extents: [hw, hh]`, rotated OBB supported) and `circle` (`radius`).
- Top-down characters: place `collider2d.offset` at the character's feet (for example `[0.0, -sprite_h * 0.25]` with smaller `half_extents`) so heads/torsos can overlap upper walls naturally without getting snagged.
- Flags: `is_static: true` for walls and floors, `is_trigger: true` for pickups and zones, `is_one_way: true` for jump-through platforms, `ccd: true` for per-body continuous collision detection on fast bullets or high-speed bodies.
- RigidBody2D supports `gravity_scale`, `drag`, `max_speed`, `mass`, and `friction`; `restitution` is honored on both dynamic and static colliders.
- Filtering: use bitmasks `layer` and `mask` to control which groups collide.
- Platformer setup: `gravity_scale: 1.0`; check `is_grounded()` before jumping. Moving platforms automatically carry bodies resting on top.
- Top-down setup: `gravity_scale: 0.0`; keep `drag: 0.0` if script overwrites `set_velocity` each frame.

## TileMap2D

- Use `set_tiles` to paint tiles as `[col, row, tile_id]`.
- When `solid: true` and `solid_tiles` is empty, every placed tile is solid. Populate `solid_tiles` to mix decorative and solid tiles in one map.
- `find_path` / `find_path_by_id` run A* grid pathfinding honoring `is_tile_solid`, and `raycast` uses fast DDA traversal across tilemaps.

## Batch Scene Building, Prefabs, and Hierarchy

- Use `spawn_entities` and `update_entities` to create or modify multiple entities in one MCP call.
- Set `parent` to attach child entities (weapons, hitboxes, visual attachments, UI children) or organize groups (`tag: "group"`).
- `save_prefab` saves the root entity and its children. `spawn_prefab` instantiates the full hierarchy at `(x, y)` with optional `name` and parameter overrides.

## UI Layout

- `create_project` defaults `ui_reference_size` to `[1280.0, 720.0]` for consistent HUD scaling across window sizes and mobile screens.
- Position UI with `anchor` (`top_left`, `center`, `bottom_right`, etc.), `offset`, and `size`.
- `Label` supports `align` (`"left"`, `"center"`, `"right"`), `wrap: true`, `visible_chars` (typewriter effect), and `[color=...]` rich-text tags.
- `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, and `Margin` handle responsive containers, while `Slider`, `Toggle`, `TextInput`, and textured/nine-slice `Button` provide interactive controls with keyboard/gamepad focus navigation.
- Fade any `UiElement` using `set_ui_alpha` or `tween_entity(id, "alpha", target, duration, easing)`.
- Custom TTF/OTF fonts are supported via `font` on labels/buttons or `default_font` in `project.ron`.
