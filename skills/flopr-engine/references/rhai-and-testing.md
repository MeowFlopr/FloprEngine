# Rhai Scripting and Testing

## Callbacks

- Lifecycle: `on_start()`, `on_update(dt)`, `on_destroy()`.
- Collisions: `on_collision(other)`, `on_collision_enter(other)`, `on_collision_exit(other)`. `other` contains `id`, `name`, `tag`, `nx`, `ny`, `depth`.
- Triggers: `on_trigger(other)`, `on_trigger_enter(other)`, `on_trigger_exit(other)`. `other` contains `id`, `name`, `tag`.
- Events: `on_event(name, data)` receives events from `emit(name, data)`, `emit_to(target_id, name, data)`, timers, and UI widgets.

## Rhai Scripting Patterns

- Always write float literals (`0.0`, `240.0`, `1.0`) for positions, velocities, colors, and timers; Rhai distinguishes `i64` and `f64`.
- Modules: `import "lib/helpers" as h;` resolves `scripts/*.rhai` and packed `AssetPack` scripts.
- Per-entity state vs globals: use `set_state(key, val)`, `get_state(key)`, `get_state_or(key, fallback)`, `has_state(key)` and cross-entity `get_entity_state` / `set_entity_state` for instance data; reserve `set_global` / `get_global` / `get_global_or` for shared state.
- Entity lookup & spawning: `find_id(name) -> int` (`-1` if not found); `find_by_name(name)` returns a `Map` with `.id`, `.name`, `.tag`, `.active`, `.x`, `.y`, `.z`, `.vx`, `.vy` (or `()`); `find_by_tag(tag)` returns active matches; `spawn_prefab(path, x, y[, name][, params])`.
- Spatial queries & pathfinding: `raycast` / `raycast_mask`, `overlap_circle` / `overlap_box` / `point_query` (plus `*_mask`), and `find_path(tilemap_name, sx, sy, gx, gy, allow_diagonal)`.
- Named animation clips: configure `clips` (`start_frame`, `end_frame`, `fps`, `looping`) on `SpriteAnimation` and switch cleanly with `play_anim("run")`, `stop_anim()`, and `get_anim()`. Calling `play_anim(clip)` on the already-playing clip keeps the current frame timer intact.
- UI dialogue and transitions: use `set_ui_text(name, text)`, `set_ui_visible_chars(name, count)` (negative resets to show all; UTF-8/Cyrillic safe), `set_ui_alpha(name, alpha)`, `set_ui_color(name, r, g, b, a)`, `set_ui_offset(name, x, y)`, `set_ui_size(name, w, h)` (plus `*_by_id` variants), `is_ui_hovered(name)` / `is_ui_hovered_by_id(id)`, `get_ui_value` / `set_ui_value`, and `tween_entity(id, "alpha", 0.0, 0.4, "ease_out")` on `Sprite2D` or `UiElement`.
- Audio: `play_sfx_at(path, x, y, vol, max_dist)` + `set_audio_listener(x, y)` for spatial audio, `crossfade_music`, `play_ambient` / `stop_ambient`, plus `set_master_volume(v)`, `set_sfx_volume(v)`, and `set_music_volume(v)`.
- Read per-entity tuning values with `get_param_or("key", default)` so prefabs and scene instances stay configurable without duplicating scripts.
- Touch, mobile & gamepad: `touch_count()`, `touches()`, `touches_just_started()`, `touches_just_ended()`, `is_mobile()`, `platform()`, and `gamepad_axis` / `is_gamepad_down` / `is_gamepad_just_pressed`.
- Data, saves & game-feel: `load_json(rel_path)` / `load_ron(rel_path)` (AssetPack-aware), `save_data` / `load_data` (and `save_user_data` / `load_user_data`), `load_scene("scenes/level2.ron")` / `load_scene_additive(path)`, `set_time_scale`, and `camera_shake(intensity, duration)`.

## Practical Gameplay Tips

- Do not combine high `rigidbody2d.drag` with direct per-frame `set_velocity` overwrites: high drag decays velocity inside physics substeps while `set_velocity` fights it, producing sluggish or inconsistent speeds. Use `drag: 0.0` when setting velocity directly every frame, or apply acceleration/impulses when using `drag > 0.0`.
- During playtesting, verify combat/gameplay balance (damage, cooldowns, speeds, hitboxes) and animation clip transitions across idle/move/attack/hurt states rather than testing movement alone.

## MCP Verification Loop

1. Call `save_scene` to persist edits before running.
2. Call `set_play_state` with `playing: true`.
3. Use `simulate_input` (keyboard, mouse, and `touch_id` / `touch_phase` / `touch_pos`) and `step_simulation` (for example 10 to 60 frames) to test movement, jumping, collisions, triggers, combat/balance, animations, and UI widgets.
4. Call `get_logs` and fix every error or warning before finishing.
5. Call `screenshot` (supports `show_colliders: true` and `show_grid: true` for hitbox/layout checks) to render an offscreen PNG, then inspect the returned image (or the saved PNG via your image-viewing tool) to verify camera framing, sprite visibility, layering, and HUD readability.
6. Call `set_play_state` with `playing: false` when done testing.

## Export

- Call `export_game` with `target: "native"` (`pack_assets: true` for standalone executable + `game.fpk`), `"wasm"`, or `"android"` (`package_id`, `orientation`, `build_apk`).
