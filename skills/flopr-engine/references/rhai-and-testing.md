# Rhai Scripting and Testing

## Callbacks

- Lifecycle: `on_start()`, `on_update(dt)`, `on_destroy()`.
- Collisions: `on_collision(other)`, `on_collision_enter(other)`, `on_collision_exit(other)`. `other` contains `id`, `name`, `tag`, `nx`, `ny`, `depth`.
- Triggers: `on_trigger(other)`, `on_trigger_enter(other)`, `on_trigger_exit(other)`. `other` contains `id`, `name`, `tag`.
- Events: `on_event(name, data)` receives events from `emit(name, data)`, `emit_to(target_id, name, data)`, timers, and UI widgets.

## Rhai Scripting Patterns

- Always write float literals (`0.0`, `240.0`, `1.0`) for positions, velocities, colors, and timers; Rhai distinguishes `i64` and `f64`.
- Built-in math stdlib: `clamp(x, lo, hi)`, `lerp(a, b, t)`, `move_toward(cur, target, delta)`, `smoothstep(e0, e1, x)`, `atan2(y, x)`, `sign(x)`, and `angle_lerp_deg(a, b, t)`.
- Modules: `import "lib/helpers" as h;` resolves `scripts/*.rhai` and packed `AssetPack` scripts.
- Per-entity state vs globals: use `set_state(key, val)`, `get_state(key)`, `get_state_or(key, fallback)`, `has_state(key)` and cross-entity `get_entity_state` / `set_entity_state` for instance data; reserve `set_global` / `get_global` / `get_global_or` for shared state.
- Entity lookup & spawning: `find_id(name) -> int` (`-1` if not found); `find_by_name(name)` returns a `Map` with `.id`, `.name`, `.tag`, `.active`, `.x`, `.y`, `.z`, `.vx`, `.vy` (or `()`); `find_by_tag(tag)` returns active matches; `spawn_prefab(path, x, y[, name][, params])`.
- Spatial queries & pathfinding: `raycast` / `raycast_mask`, `overlap_circle` / `overlap_box` / `point_query` (plus `*_mask`), and `find_path(tilemap_name, sx, sy, gx, gy, allow_diagonal)`.
- Kinematic movement: `move_and_slide(dx, dy)` / `move_and_slide_mask(dx, dy, mask)` (and `move_entity_and_slide` / `move_entity_and_slide_mask`) synchronously slide along colliders and solid tilemaps and return `#{ x, y, dx, dy, collided, hit_x, hit_y, nx, ny, hit_id, hit_name }`.
- Named animation clips & remote entity control: configure `clips` (`start_frame`, `end_frame`, `fps`, `looping`) on `SpriteAnimation` and switch cleanly with `play_anim("run")`, `stop_anim()`, and `get_anim()`. Control other entities directly without stub scripts via `play_anim_on(id, clip)`, `stop_anim_on(id)`, `play_anim_player_on(id, clip)`, `crossfade_anim_player_on(id, clip, dur)`, `set_entity_texture(id, path)`, `set_entity_layer(id, layer)`, `set_entity_flip_y(id, flip)`, and `set_entity_uv(id, u, v, su, sv)`.
- 3D skeletal/node animation & procedural bone control: drive `Animator3D` with `play_anim_3d(clip, looping, speed)`, `crossfade_anim_3d(clip, duration)`, `stop_anim_3d()`, `set_anim_speed_3d(speed)`, `is_anim_playing_3d()`, and `get_anim_clip_3d()` (plus `*_on(id, ...)` variants). Layer secondary/upper-body animations via `play_anim_3d_layer(clip, weight, looping, speed[, mask_arr])`, `set_anim_3d_layer_weight(weight)`, and `stop_anim_3d_layer()`, and apply procedural bone/node aiming or offsets with `set_bone_rotation_3d(bone, rx, ry, rz)` / `set_node_rotation_3d(node, rx, ry, rz)`, `set_bone_translation_3d(bone, tx, ty, tz)`, `set_bone_override_3d(bone, rx, ry, rz, additive, weight)`, `clear_bone_override_3d(bone)`, and `clear_bone_overrides_3d()` (plus `*_on` variants).
- 3D character movement, physics & spatial audio: use `move_character_3d(vx, vy, vz)`, `is_grounded_3d()`, `raycast_3d` / `raycast_3d_mask`, `overlap_sphere_3d` / `overlap_sphere_3d_mask`, `look_at_3d(tx, ty, tz)`, `set_material_color_3d`, `set_material_pbr_3d`, `set_light_intensity_3d`, `play_sfx_spatial_3d(path, volume, pitch, x, y, z, max_dist)`, and `set_listener_3d(px, py, pz, fx, fy, fz, ux, uy, uz)`.
- Particles: `emit_particles(count)`, `emit_particles_on(id, count)`, or one-shot `spawn_particle_burst(x, y, count[, opts_map])` (with automatic `auto_despawn: true` once particles expire).
- UI dialogue, groups, and transitions: use `set_ui_text(name, text)`, `set_ui_visible(name, vis)` / `set_ui_group_visible(name, vis)` (cascades to child UI elements), `set_ui_visible_chars(name, count)` (negative resets to show all; UTF-8/Cyrillic safe), `set_ui_alpha(name, alpha)`, `set_ui_color(name, r, g, b, a)`, `set_ui_offset(name, x, y)`, `set_ui_size(name, w, h)` (plus `*_by_id` variants), `is_ui_hovered(name)` / `is_ui_hovered_by_id(id)`, `get_ui_value` / `set_ui_value`, and `tween_ui(name, prop, target, duration, easing)` / `tween_entity(id, prop, target, duration, easing)` (supporting `"alpha"`, `"r"`, `"g"`, `"b"`, `"offset_x"`, `"offset_y"`, `"width"`, `"height"` on `UiElement`).
- Audio: `play_sfx_at(path, x, y, vol, max_dist)` + `set_audio_listener(x, y)` for spatial audio, `crossfade_music`, `play_ambient` / `stop_ambient`, plus `set_master_volume(v)`, `set_sfx_volume(v)`, and `set_music_volume(v)`.
- Read per-entity tuning values with `get_param_or("key", default)` so prefabs and scene instances stay configurable without duplicating scripts.
- Touch, mobile & gamepad: `touch_count()`, `touches()`, `touches_just_started()`, `touches_just_ended()`, `is_mobile()`, `platform()`, and `gamepad_axis` / `is_gamepad_down` / `is_gamepad_just_pressed`.
- Built-in narrative, dialogue & quest helpers:
  - Dialogue: `start_dialogue(entity_name)`, `start_dialogue_on(id)`, `dialogue_advance()`, `dialogue_choose(idx)`, `dialogue_close()`, `is_dialogue_active()`, `dialogue_speaker()`, `dialogue_text()`, `dialogue_choice_count()`, `bind_dialogue_ui(root, speaker, text, choice_names_arr)`, and `bind_interact_prompt_ui(name)`.
  - Interaction & quests: `get_interactable_prompt()`, `has_interactable()`, `trigger_interact()`, `start_quest(id)`, `advance_quest(quest_id, step_id, amount)`, `set_quest_step(quest_id, step_id, value)`, `complete_quest(id)`, `fail_quest(id)`, `get_quest_status(id)`, `is_quest_step_completed(quest_id, step_id)`, and `get_quest_summary()`.
  - Built-in controllers pause movement automatically when `pause_during_dialogue: true` and dialog/quest updates emit events (`interact`, `dialogue_started`, `dialogue_node`, `dialogue_choice`, `dialogue_ended`, `quest_started`, `quest_progress`, `quest_step_completed`, `quest_completed`, `quest_failed`) into `on_event(name, data)`.
- Data, saves & game-feel: put items/waves/upgrades/lore tables in `data/*.ron` loaded via `load_ron(rel_path)` (`load_json(rel_path)` / `load_ron(rel_path)` are AssetPack-aware), keep `.rhai` modules focused (`<= 500` lines each), `save_data` / `load_data` (and `save_user_data` / `load_user_data`), `load_scene("scenes/level2.ron")` / `load_scene_additive(path)` / `unload_scene(path)` / `transition_to_scene(path, duration[, r, g, b])` / `is_transitioning()`, `set_light_cone(dir_deg, angle_deg, softness)` / `set_entity_light_cone(id, dir_deg, angle_deg, softness)`, `set_time_scale`, and `camera_shake(intensity, duration)`.

## Practical Gameplay Tips

- Do not combine high `rigidbody2d.drag` with direct per-frame `set_velocity` overwrites: high drag decays velocity inside physics substeps while `set_velocity` fights it, producing sluggish or inconsistent speeds. Use `drag: 0.0` when setting velocity directly every frame, or apply acceleration/impulses when using `drag > 0.0`.
- During playtesting, verify combat/gameplay balance (damage, cooldowns, speeds, hitboxes) and animation clip transitions across idle/move/attack/hurt states rather than testing movement alone.

## MCP Verification Loop

1. Run `validate_project`, `inspect_scene_layout`, `inspect_ui_layout`, and `audit_slop` (`passed: true`, zero `panel_overlaps`, zero broken scene transitions, zero `.rhai` monoliths `> 750L`, zero asset/script errors).
2. For games with `pacing_spec.ron`, run `simulate_pacing` (including `multi_scene_chain` across scenes) to verify `speedrun`/`median`/`cautious` duration vs target, BFS reachability of all scenes/victory flags, and actual `world_span`.
3. Call `save_scene` to persist edits before playtesting so `stop_play` restores the clean scene.
4. Run **`verify_playtest`** with ordered `phases` (`steps`, `click_ui`, `set_globals`) and declarative `assertions` (`grounded`/`grounded_3d`, `position`, `peak_position`, `moved_by`, `velocity`, `trigger_entered`, `global_equals`/`global_at_least`, `quest_status`, `quest_step_completed`, `dialogue_active`, `interactable_active`, `ui_visible`, `ui_text`, `ui_clicked`, `ui_layout_clean`, `no_error_logs`). `verify_playtest` automatically runs `start_play -> phases -> stop_play` and captures failure/final screenshots when requested.
5. For manual visual passes, use `set_play_state(playing: true)` + `run_input_sequence` + `screenshot` (including `show_colliders: true` and `show_grid: true` for hitbox/layout checks, and clean captures of title, gameplay, HUD, and modal/dialogue states) + `get_logs`, then `set_play_state(playing: false)`.

## Export

- Call `export_game` with `target: "native"` (`pack_assets: true` for standalone executable + `game.fpk`), `"wasm"`, or `"android"` (`package_id`, `orientation`, `build_apk`).
