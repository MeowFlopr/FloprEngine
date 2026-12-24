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
- `Sprite2D` supports `pivot` (`[0.5, 0.5]` center default, or `[0.5, 0.0]` bottom-center for top-down characters/furniture/props), `y_sort: true` (top-down depth sorting by Y), `y_sort_offset` (local Y foot baseline added to `position.y` during Y-sorting), `nine_slice: [l, t, r, b]`, `clip_rect: [x, y, w, h]`, and custom WGSL `shader` (or built-ins `"builtin:flash"`, `"builtin:outline"`, `"builtin:palette_swap"`) + `shader_params: [x, y, z, w]`.
- `generate_art` also supports deterministic `scatters` (placed grass/stones/stars with `seed`, `count`, `region`, `min_distance`, `scale_range`, `rotation_range_deg`, `layers`) and batch `variants` (`suffix`, `palette`, `color_overrides`, `hide_layers`, `show_layers`) to emit `<name><suffix>.png` in one call.
- `SpriteAnimation` supports `clips: { name: { start_frame, end_frame, fps, looping } }` and `current_clip` (falls back to `start_frame..=end_frame` if `clips` is empty).
- `AnimationPlayer` (`anim_player`) drives keyframe timelines (`Position`, `RotationZ`, `Scale`, `SpriteColor`, `SpriteFrame`, `LightIntensity`) with clip events and `crossfade_anim_player`.
- Use `blend_mode: "additive"` on sprites or particles for glow, fire, and magic effects, and `parallax_factor` below `[1.0, 1.0]` for parallax backgrounds.
- `ParticleEmitter2D` supports continuous `rate` or `one_shot` bursts (`auto_despawn: true` removes the entity automatically when all particles expire) triggered from script via `emit_particles`, `emit_particles_on`, or `spawn_particle_burst`.

## 2D Lighting and Post-Processing

- Configure scene-wide `light2d_ambient: [r, g, b, a]` (or `null` to disable) and HDR `post_process` (multi-pass dual-filter bloom via `bloom_intensity`, `bloom_threshold`, plus `vignette`, `chromatic_aberration`, `tint`) via `set_scene_settings`.
- Attach `light2d` (`PointLight2D`: `color`, `intensity`, `radius`, `enabled`, plus optional spotlight fields `cone_angle_deg`, `direction_deg`, `cone_softness`) to entities; update dynamically from Rhai via `set_light`, `set_light_enabled`, `set_entity_light`, `set_light_cone`, and `set_entity_light_cone`.

## 2D Physics

- Shapes: `box` (`half_extents: [hw, hh]`) and `circle` (`radius`). Box colliders are axis-aligned (AABB, not rotated).
- Top-down characters: place `collider2d.offset` at the character's feet (for example `[0.0, -sprite_h * 0.25]` with smaller `half_extents`) so heads/torsos can overlap upper walls naturally without getting snagged.
- Flags: `is_static: true` for walls and floors, `is_trigger: true` for pickups and zones (fires trigger callbacks without physical push), `is_one_way: true` for jump-through platforms, `ccd: true` for fast bullets or high-speed bodies.
- Filtering: use bitmasks `layer` and `mask` to control which groups collide.
- Platformer setup: `gravity_scale: 1.0`; check `is_grounded()` before jumping.
- Top-down setup: `gravity_scale: 0.0`; keep `drag: 0.0` if script overwrites `set_velocity` each frame.

## Built-In Gameplay Controllers (2D & 3D)

Prefer native ECS controllers over custom Rhai movement boilerplate:

- **`platformer2d` (`PlatformerController2D`)**: smooth horizontal ground/air acceleration & deceleration, `coyote_time`, `jump_buffer_time`, variable jump cut (`jump_cut_multiplier`), optional multi-jump (`max_air_jumps`), downward drop-through on `is_one_way` platforms (`allow_drop_through`), moving-platform carry, `auto_flip_x`, `pause_during_dialogue`, and automatic `idle_clip`/`run_clip`/`jump_clip`/`fall_clip` switching on `SpriteAnimation`. Requires `collider2d` (auto-adds `velocity` and `rigidbody2d` if absent).
- **`topdown2d` (`TopDownController2D`)**: 8-directional smoothed movement (`acceleration`, `friction`), optional dash (`dash_enabled`, `dash_speed`, `dash_duration`, `dash_cooldown`, `dash_action`), `facing_mode` (`"none" | "flip_x" | "rotate_to_move"`), `pause_during_dialogue`, and automatic `idle_clip`/`move_clip`/`dash_clip` switching.
- **`third_person3d` (`ThirdPersonController3D`)**: camera-relative WASD + sprint movement (`sprint_action`), gravity, `coyote_time`, `jump_buffer_time`, smooth character yaw alignment (`turn_speed_deg`, `model_yaw_offset_deg`), optional orbit/follow camera (`camera_follow`, `camera_distance`, `camera_height`, `camera_look_height`, `camera_smooth`, `orbit_left_key`, `orbit_right_key`), `pause_during_dialogue`, and automatic `Animator3D` crossfading (`idle_clip`, `walk_clip`, `run_clip`, `jump_clip`).

## Built-In Narrative, Interaction & Quests

- **`interactable` (`Interactable`)**: proximity detection against `actor_tag` (`"player"` default; `radius: 0.0` auto-defaults to `64.0` in 2D / `2.8` in 3D), nearest-target selection, prompt syncing (`interact_prompt_ui`), optional `one_shot` & `cooldown`, action trigger (`action` default `"action"`), event emission (`interact`), and optional `auto_start_dialogue: true`.
- **`dialogue` (`Dialogue`)**: branching conversation graph (`start_node`, `nodes: [{ id, speaker, text, portrait?, next?, conditions?, effects?, choices? }]`), condition gating (`global_equals`, `global_at_least`, `global_flag`, `quest_status`, `quest_step_completed`), state effects (`set_global`, `add_global`, `start_quest`, `advance_quest`, `complete_quest`, `fail_quest`, `emit_event`), keyboard navigation (`up`/`down` + `action`/`jump`), and UI click integration.
- **`quest_tracker` (`QuestTracker`)**: multi-step quests (`id`, `title`, `description`, `status`, `auto_complete`, `steps: [{ id, description, target, current?, optional? }]`) synced into `EngineWorld.quests` on play start and queryable/mutable from both dialogue effects and Rhai.

## 3D & 2.5D Environment, Billboards, Terrain3D, and Procedural Materials

- **3D & 2.5D Cameras & RTT:** `Camera` in `Mode3D` supports `mode: "perspective3d"` (`fov_deg`, `target`) and `mode: "ortho3d"` (`ortho_height`, `target`) for isometric/orthographic 2.5D projections without perspective foreshortening. Setting `render_target: "name"` and `render_target_size: [w, h]` renders that camera live to virtual texture `"rt:name"` (usable on `Material3D.albedo_texture`, `Billboard3D.texture`, `Sprite2D.texture`, or `UiKind::Image`).
- **Custom 3D Shaders (`Material3D.shader`):** Supports built-ins `"builtin:hologram"`, `"builtin:water"`, `"builtin:crt"`, `"builtin:paper"`, or a project `.wgsl` file implementing `fn custom_fragment(in: CustomFragIn) -> vec4<f32>` (with `world_pos`, `world_normal`, `uv`, `color`, `view_dir`, `time`, and `mat.shader_params`) or full `@vertex`/`@fragment` entry points. Drive `shader_params` dynamically from Rhai via `set_shader_params` / `set_entity_shader_params`.
- **3D Navigation (`find_path_3d`):** Built-in 3D ground+clearance A* pathfinding across static `Collider3D` geometry and `Terrain3D` heightfields (available in Rust via `EngineWorld::find_path_3d` and in Rhai via `find_path_3d` / `find_path_3d_ex` / `is_walkable_3d`).
- **`Billboard3D` (2.5D Sprites & Standees):** Supports `facing` (`"spherical" | "cylindrical" | "fixed"`), `pivot` (`[0.5, 0.0]` places bottom edge on transform), `sheet_grid: [cols, rows]`, `frame`, `flip_x`, `flip_y`, `pixel_art`, `unlit` (set `false` for full PBR/toon lighting & shadows), `cast_shadows` (alpha-cutout shadows), `receive_shadows`, and `alpha_cutoff` (`0..1`; `0.0` uses `Blend` when no `Material3D` is attached). Attaching `SpriteAnimation` steps `Billboard3D.frame`, and Rhai `set_frame`/`set_flip_x`/`set_flip_y`/`set_color` + `set_entity_*` drive `Billboard3D` as well as `Sprite2D`.
- **`env3d`** (`set_scene_settings`): supports quick presets (`"studio" | "daylight" | "stylized" | "scifi"`), procedural sky with FBM clouds & horizon scattering (`sky_mode: "procedural"`, `cloud_coverage`, `cloud_speed`, `horizon_haze`), directional sun + 3-cascade CSM shadows (including alpha-cutout shadows on `AlphaMode3D::Mask`), half-res GTAO, ground-bounce/sky IBL (`ibl_intensity`), distance/exponential fog, and tonemapping (`agx`, `aces`, `neutral`, `reinhard`).
- **`terrain3d`** (`Terrain3D`): heightmap terrain with procedural presets (`flat`, `rolling_hills`, `alpine_valley`, `island`, `canyon`, `mesa`), smooth `flatten_zones: [{ center: [x, z], radius, height, blend }]` for courtyards/roads/buildings, slope/elevation biome vertex colors (`low_color`, `mid_color`, `slope_color`, `high_color`), and cached `TriMeshBvh` physics (`collider: true`).
- **`material3d.pattern`**: built-in seamless 256x256 procedural PBR surface maps (`none`, `grass`, `stone`, `brick`, `wood`, `metal`, `sand`, `snow`, `cobble`, `grid`) with `pattern_scale` and `pattern_strength` normal relief.

## TileMap2D

- Use `set_tiles` (or `build_scene_blueprint.tilemaps`) to paint `tiles: [[col, row, tile_id]]`, `fill_rect`, batch `fill_rects: [{ x0, y0, x1, y1, tile }]`, `clear`, and automatic bitmask/9-slice tiling via `autotile: { nine_slice?: [9 ids] | mapping?: [16 ids], match_tiles?: [ids] }`.
- When `solid: true` and `solid_tiles` is empty, every placed tile is solid. Populate `solid_tiles` to mix decorative and solid tiles in one map.
- Built-in A* grid pathfinding is available via `find_path(tilemap_name, sx, sy, gx, gy, allow_diagonal)`.

## Composite Scene Building, Prefabs, and Hierarchy

- Prefer **`build_scene_blueprint`** to assemble a complete 2D or 3D level in one call: `clear_scene`, `view_mode`, `scene_settings`, `terrain3d`, autotiled `tilemaps`, organized `groups` with recursive `children`, `entities` with `snap_to_surface` & `auto_collider3d`, `scatter_groups`, `ui`, layout check, and optional `save_scene`.
- Use `spawn_entities` and `update_entities` for follow-up batch creation or edits.
- Organize scenes with logical folder groups (`tag: "group"`, `active: true`, `position: [0.0, 0.0, 0.0]`, e.g., `Systems`, `Rooms`/`World`, `Characters`, `Props`, `Projectiles`, `UI`) instead of leaving dozens of entities flat at the root.
- Set `parent` to attach child entities (weapons, hitboxes, visual attachments, UI children) or place entities inside folders. `parent` in `spawn_entity`, `spawn_entities`, `update_entity`, and `update_entities` accepts a numeric ID, an entity name string (including group entities created earlier in the same `spawn_entities` batch), or `null` to unparent.
- Parenting screen-anchored `ui` entities under a non-UI `tag: "group"` folder keeps their HUD/UI anchor layout unchanged.
- Set `persistent: true` to survive `load_scene(...)` transitions.
- `save_prefab` saves the root entity and its children. `spawn_prefab` instantiates the full hierarchy at `(x, y)`.

## UI Layout & Composite Builder

- Prefer **`build_ui_screen`** to construct complete HUDs, dialogue boxes, quest trackers, title menus, or pause modals in one MCP call using either `preset` (`"hud_minimal"`, `"dialogue_box"`, `"quest_hud"`, `"title_menu"`, `"pause_modal"`) or custom nested `root` / `elements` trees with `children`. `build_ui_screen` adapts layout, borders, shadows, `heading_font` vs `body_font`, and WCAG-readable button colors + hover/pressed states directly from `art_direction.ron`'s `ui_archetype` (or `theme.ui_archetype` override) and runs `inspect_ui_layout` automatically.
- `Panel`, `Button`, `Image`, and `Sprite2D` `nine_slice: [l, t, r, b]` margins are measured in source texels of the texture/frame region (`(24x24)` frame with `[6, 6, 6, 6]` keeps exact 25% corners cleanly at any panel size).
- `create_project` defaults `ui_reference_size` to `[1280.0, 720.0]` for consistent HUD scaling across window sizes; update `ui_reference_size` or `default_font` anytime via `set_project_settings`.
- Position UI with `anchor` (`top_left`, `center`, `bottom_right`, etc.), `offset`, and `size`. Optionally toggle `show_focus_ring` (`true` default) and `focus_color`.
- `Panel` supports `corner_radius`, `chamfer` (octagonal bevels), `gradient_bottom_color`, `texture`, `pixel_art`, `nine_slice`, `shadow_color`, and `shadow_offset`.
- `Label` supports rich text tags (`[color=#RRGGBB]...[/color]` or named colors like `red`, `gold`, `cyan`), `align` (`"left"`, `"center"`, `"right"`), `wrap: true` (wraps to `size[0]`), `visible_chars` (UTF-8 char count for typewriter text), `shadow_color`, `shadow_offset`, `outline_color`, and `outline_width`.
- Use `HBox`, `VBox`, `Margin`, `ScrollContainer`, and `GridContainer` parent entities with `spacing` (supports `[sx, sy]` on `GridContainer`), `padding`, and `UiAlign` (`align`, `justify`: `"start" | "center" | "end" | "stretch"`) to lay out child UI elements cleanly.
- `Button` supports `corner_radius`, `border_color`, `border_width`, `pressed_color`, `texture`, and `nine_slice` (also supported on `Image`) and fires its `event` string (`on_event` or `is_ui_button_clicked`). Interactive widgets `Slider`, `Toggle`, and `TextInput` work with `get_ui_value` / `set_ui_value` and `get_focused_ui` / `set_focused_ui`.
- Fade, move, resize, or restyle any `UiElement` (`Panel`, `Label`, `Image`, `Button`, `ProgressBar`, containers) using `set_ui_alpha`, `set_ui_color`, `set_ui_offset`, `set_ui_size`, `set_ui_group_visible`, or `tween_ui(name, prop, target, duration, easing)` (`"alpha"`, `"r"`, `"g"`, `"b"`, `"offset_x"`, `"offset_y"`, `"width"`, `"height"`, `"ui_scale"`).
- Custom TTF/OTF fonts are supported via `font` on labels/buttons or `default_font` in `project.ron` (configurable via `set_project_settings`).
