# Scene, Physics, and UI

## Camera and Coordinates

- World space is Y-up with origin `[0.0, 0.0]` at the center of the initial camera view.
- Use `Camera` with `mode: "ortho2d"`, `zoom: 1.0`, and `active: true`.
- Set `virtual_height` (e.g. `360.0`) and optional `virtual_width` on `Camera` for resolution-independent 2D scaling across window sizes, and choose `aspect_mode`: `"expand"` (fills window, default), `"fit"` (preserves exact target aspect with pure-black letterbox/pillarbox bars and anchors UI cleanly inside the safe `fit` rect), or `"cover"` (scales to fill and crops overflow).
- Set `follow_target` to the player entity name, `follow_smooth` (default `8.0`), `bounds_min` / `bounds_max` to clamp camera movement, and `clear_color` (sRGB `[0.0..1.0]`) for the backdrop.

## Sprites, Pixel Art, Layers, and Animation

- Use `generate_pixel_sprite` to create procedural PNGs and spritesheets with built-in palettes (`edg32`, `pico8`, `db16`, `sweetie16`, `db32`, `gameboy`), `ramps`, `ops`, `frames`, `auto_outline`, and `preview_scale` (for crisp upscaled preview inspection).
- All `[r, g, b, a]` colors on sprites, lights, particles, and UI are sRGB values in `[0.0..1.0]`.
- `layer: i32` draws low to high. Put backgrounds on negative layers, gameplay on `0..10`, foreground on higher layers.
- Set `pixel_art: true` for crisp nearest-neighbor filtering and `sheet_grid: [cols, rows]` with 0-based `frame`.
- `Sprite2D` supports `pivot` (`[0.5, 0.5]` center default, or `[0.5, 0.0]` bottom-center for top-down characters/furniture/props), `y_sort: true` (top-down depth sorting by Y), `y_sort_offset` (local Y foot baseline added to `position.y` during Y-sorting), `nine_slice: [l, t, r, b]`, `clip_rect: [x, y, w, h]`, and custom WGSL `shader` + `shader_params: [x, y, z, w]`.
- `SpriteAnimation` supports `clips: { name: { start_frame, end_frame, fps, looping } }` and `current_clip` (falls back to `start_frame..=end_frame` if `clips` is empty).
- `AnimationPlayer` (`anim_player`) drives keyframe timelines (`Position`, `RotationZ`, `Scale`, `SpriteColor`, `SpriteFrame`, `LightIntensity`) with clip events and `crossfade_anim_player`.
- Use `blend_mode: "additive"` on sprites or particles for glow, fire, and magic effects, and `parallax_factor` below `[1.0, 1.0]` for parallax backgrounds.
- `ParticleEmitter2D` supports continuous `rate` or `one_shot` bursts triggered from script via `emit_particles` or `emit_particles_on`.

## 2D Lighting and Post-Processing

- Configure scene-wide `light2d_ambient: [r, g, b, a]` (or `null` to disable) and `post_process` (`bloom_intensity`, `bloom_threshold`, `vignette`, `chromatic_aberration`, `tint`) via `set_scene_settings`.
- Attach `light2d` (`PointLight2D`: `color`, `intensity`, `radius`, `enabled`) to entities; update dynamically from Rhai via `set_light`, `set_light_enabled`, and `set_entity_light`.

## 2D Physics

- Shapes: `box` (`half_extents: [hw, hh]`) and `circle` (`radius`). Box colliders are axis-aligned (AABB, not rotated).
- Top-down characters: place `collider2d.offset` at the character's feet (for example `[0.0, -sprite_h * 0.25]` with smaller `half_extents`) so heads/torsos can overlap upper walls naturally without getting snagged.
- Flags: `is_static: true` for walls and floors, `is_trigger: true` for pickups and zones (fires trigger callbacks without physical push), `is_one_way: true` for jump-through platforms, `ccd: true` for fast bullets or high-speed bodies.
- Filtering: use bitmasks `layer` and `mask` to control which groups collide.
- Platformer setup: `gravity_scale: 1.0`; check `is_grounded()` before jumping.
- Top-down setup: `gravity_scale: 0.0`; keep `drag: 0.0` if script overwrites `set_velocity` each frame.

## TileMap2D

- Use `set_tiles` to paint tiles as `tiles: [[col, row, tile_id]]`, `fill_rect: { x0, y0, x1, y1, tile }`, or `clear`.
- When `solid: true` and `solid_tiles` is empty, every placed tile is solid. Populate `solid_tiles` to mix decorative and solid tiles in one map.
- Built-in A* grid pathfinding is available via `find_path(tilemap_name, sx, sy, gx, gy, allow_diagonal)`.

## Batch Scene Building, Prefabs, and Hierarchy

- Use `spawn_entities` and `update_entities` to create or modify multiple entities in one MCP call.
- Organize scenes with logical folder groups (`tag: "group"`, `active: true`, `position: [0.0, 0.0, 0.0]`, e.g., `Systems`, `Rooms`/`World`, `Characters`, `Props`, `Projectiles`, `UI`) instead of leaving dozens of entities flat at the root.
- Set `parent` to attach child entities (weapons, hitboxes, visual attachments, UI children) or place entities inside folders. `parent` in `spawn_entity`, `spawn_entities`, `update_entity`, and `update_entities` accepts a numeric ID, an entity name string (including group entities created earlier in the same `spawn_entities` batch), or `null` to unparent.
- Parenting screen-anchored `ui` entities under a non-UI `tag: "group"` folder keeps their HUD/UI anchor layout unchanged.
- Set `persistent: true` to survive `load_scene(...)` transitions.
- `save_prefab` saves the root entity and its children. `spawn_prefab` instantiates the full hierarchy at `(x, y)`.

## UI Layout

- `create_project` defaults `ui_reference_size` to `[1280.0, 720.0]` for consistent HUD scaling across window sizes; update `ui_reference_size` or `default_font` anytime via `set_project_settings`.
- Position UI with `anchor` (`top_left`, `center`, `bottom_right`, etc.), `offset`, and `size`. Optionally toggle `show_focus_ring` (`true` default) and `focus_color`.
- `Panel` supports `corner_radius`, `texture`, `pixel_art`, `nine_slice`, `shadow_color`, and `shadow_offset`.
- `Label` supports rich text tags (`[color=#RRGGBB]...[/color]` or named colors like `red`, `gold`, `cyan`), `align` (`"left"`, `"center"`, `"right"`), `wrap: true` (wraps to `size[0]`), `visible_chars` (UTF-8 char count for typewriter text), `shadow_color`, and `shadow_offset`.
- Use `HBox`, `VBox`, `Margin`, `ScrollContainer`, and `GridContainer` parent entities to lay out child UI elements cleanly with `spacing` and `padding`.
- `Button` supports `corner_radius`, `border_color`, `border_width`, `pressed_color`, `texture`, and `nine_slice` (also supported on `Image`) and fires its `event` string (`on_event` or `is_ui_button_clicked`). Interactive widgets `Slider`, `Toggle`, and `TextInput` work with `get_ui_value` / `set_ui_value` and `get_focused_ui` / `set_focused_ui`.
- Fade or restyle any `UiElement` (`Panel`, `Label`, `Image`, `Button`, `ProgressBar`, containers) using `set_ui_alpha`, `set_ui_color`, `set_ui_offset`, `set_ui_size`, or `tween_entity(id, "alpha", target, duration, easing)`.
- Custom TTF/OTF fonts are supported via `font` on labels/buttons or `default_font` in `project.ron` (configurable via `set_project_settings`).
