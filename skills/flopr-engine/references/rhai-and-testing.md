# Rhai Scripting and Testing

## Callbacks

- Lifecycle: `on_start()`, `on_update(dt)`, `on_destroy()`.
- Collisions: `on_collision(other)`, `on_collision_enter(other)`, `on_collision_exit(other)`. `other` contains `id`, `name`, `tag`, `nx`, `ny`, `depth`.
- Triggers: `on_trigger(other)`, `on_trigger_enter(other)`, `on_trigger_exit(other)`. `other` contains `id`, `name`, `tag`.
- Events: `on_event(name, data)` receives events from `emit(name, data)`, `emit_to(id, name, data)`, timers, animation events, and UI buttons.

## Rhai Scripting Patterns

- Always write float literals (`0.0`, `240.0`, `1.0`) for positions, velocities, colors, and timers; Rhai distinguishes `i64` and `f64` (note: `set_window_size(w, h)` expects integers).
- Modules and multi-script entities: `import "scripts/helpers" as h;` resolves both local files and `game.fpk` packs with cached compilation. Entities support `ExtraScripts` plus slot-aware shared state (`get_entity_state`, `set_entity_state`, `get_entity_state_slot`, `set_entity_state_slot`).
- Globals support nested `Map` and `Array` values via `set_global(key, val)`, `get_global(key)`, and `get_global_or(key, fallback)`.
- Entity lookup: `find_id(name) -> int` (`-1` if not found); `find_by_name(name)` and `get_entity(id)` read from indexed snapshots in `O(1)`.
- Input: keyboard/mouse/action queries (`is_action_down`, `get_action_bindings`, `set_action_bindings`), multi-gamepad (`is_gamepad_down(pad_id, btn)`, `is_gamepad_just_pressed(pad_id, btn)`, `gamepad_axis_id(pad_id, axis)`), and mobile multi-touch (`touch_count()`, `touches()`, `touches_just_started()`, `touches_just_ended()`, `get_touch(id)`, `is_touch_down(id)`).
- Platform & Window: `platform()`, `is_mobile()`, `set_fullscreen(bool)`, `is_fullscreen()`, `set_window_size(w, h)`, `set_vsync(bool)`, `is_vsync()`, `set_cursor_visible(bool)`, `set_cursor_locked(bool)`, `get_camera_x()`, `get_camera_y()`, `get_camera_zoom()`, `viewport_width()`, `viewport_height()`.
- Audio: `play_sfx`, `play_sfx_spatial` (equal-power stereo panning), `play_music`, `crossfade_music`, `play_ambient` / `stop_ambient`, `set_listener_pos`, and per-channel volumes (`set_master_volume`, `set_sfx_volume`, `set_music_volume`).
- Saves: `save_data` / `load_data` and `save_user_data` / `load_user_data` automatically write to the user's app data folder (`APPDATA`/`XDG_DATA_HOME` on desktop, internal `files` dir on Android) when running from a packed `.fpk`.

## Practical Gameplay Tips

- Do not combine high `rigidbody2d.drag` with direct per-frame `set_velocity` overwrites: use `drag: 0.0` when setting velocity directly every frame, or apply acceleration/impulses when using `drag > 0.0`.
- During playtesting, verify combat/gameplay balance (damage, cooldowns, speeds, hitboxes) and animation clip transitions across idle/move/attack/hurt states rather than testing movement alone.

## MCP Verification Loop

1. Call `save_scene` to persist edits before running.
2. Call `set_play_state` with `playing: true`.
3. Use `simulate_input` (keyboard, mouse, or `touch_id`/`touch_phase`/`touch_pos`) and `step_simulation` to test movement, jumping, collisions, triggers, combat/balance, animations, and UI buttons.
4. Call `get_logs` and fix every error or warning before finishing.
5. Call `screenshot` to render an offscreen PNG to inspect camera framing, sprite visibility, layering, lighting, and HUD readability.
6. Call `set_play_state` with `playing: false` when done testing.

## Export

- Desktop: `export_game` with `target: "native"` and `pack_assets: true` (`flopr_player` + `game.fpk`).
- Web: `export_game` with `target: "wasm"` (`index.html`, `wasm_loader.js`, `game.fpk`).
- Android: `export_game` with `target: "android"`, optional `package_id`, `orientation`, and `build_apk: true` (generates Android Gradle project + `game.fpk` and builds `app-debug.apk` when NDK + Gradle are installed).
