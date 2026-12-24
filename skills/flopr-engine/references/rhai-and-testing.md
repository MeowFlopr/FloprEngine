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
- Main-camera picking: `screen_raycast_3d(viewport_width() * 0.5, viewport_height() * 0.5, 3.0)` returns a `raycast_3d` hit or `()`. Use `screen_raycast_3d_mask(x, y, distance, mask)` for collision layers; `screen_to_ray_3d(x, y)` for the raw ray. Coordinates are top-left viewport pixels, distance starts at the near plane. See `docs/CAMERA_FEEDS_3D.md`.
- Monitor cameras: `set_camera_feed_active_3d(find_id("Lobby"), true)` selects just that feed for its `rt:name` target. `set_camera_feed_pose_3d(id, px, py, pz, tx, ty, tz, fov_deg)` poses the feed without moving the player camera. Writes are deferred.
- 3D character movement, physics, cursor/focus & spatial audio: use `move_character_3d(vx, vy, vz)`, `is_grounded_3d()`, `set_character_height_3d(hh)` / `set_character_radius_3d(r)` (+ `_on`), `get_character_height_3d()` / `get_character_radius_3d()`, `can_stand_up_3d(hh)`, `raycast_3d` / `raycast_3d_mask`, `overlap_sphere_3d` / `overlap_sphere_3d_mask`, `find_path_3d(sx, sy, sz, gx, gy, gz)` / `find_path_3d_ex(..., cell_size, radius, height, step_height)` (`[#{ x, y, z }]`), `is_walkable_3d(x, y, z, radius, height)`, `look_at_3d(tx, ty, tz)` / `look_at_3d_on(id, tx, ty, tz)`, `set_direction_3d(dx, dy, dz)` / `set_entity_direction_3d(id, dx, dy, dz)`, `mouse_delta_x()` / `mouse_delta_y()`, `set_cursor_locked(bool)` / `is_cursor_locked()`, `set_cursor_visible(bool)` / `is_cursor_visible()`, `is_window_focused()` / `is_focus_just_lost()` / `is_focus_just_gained()`, `set_material_color_3d`, `set_material_pbr_3d`, `set_light_intensity_3d`, `play_sfx_spatial_3d(path, volume, pitch, x, y, z, max_dist)`, and `set_listener_3d(px, py, pz, fx, fy, fz, ux, uy, uz)`.
- Particles: `emit_particles(count)`, `emit_particles_on(id, count)`, or one-shot `spawn_particle_burst(x, y, count[, opts_map])` (with automatic `auto_despawn: true` once particles expire).
- UI dialogue, groups, and transitions: use `set_ui_text(name, text)`, `set_ui_visible(name, vis)` / `set_ui_group_visible(name, vis)` (cascades to child UI elements), `set_ui_visible_chars(name, count)` (negative resets to show all; UTF-8/Cyrillic safe), `set_ui_alpha(name, alpha)`, `set_ui_color(name, r, g, b, a)`, `set_ui_offset(name, x, y)`, `set_ui_size(name, w, h)` (plus `*_by_id` variants), `is_ui_hovered(name)` / `is_ui_hovered_by_id(id)`, `get_ui_value` / `set_ui_value`, and `tween_ui(name, prop, target, duration, easing)` / `tween_entity(id, prop, target, duration, easing)` (supporting `"alpha"`, `"r"`, `"g"`, `"b"`, `"offset_x"`, `"offset_y"`, `"width"`, `"height"` on `UiElement`).
- Audio: `play_sfx_at(path, x, y, vol, max_dist)` + `set_audio_listener(x, y)` for spatial audio, `crossfade_music`, `play_ambient` / `stop_ambient`, plus `set_master_volume(v)`, `set_sfx_volume(v)`, and `set_music_volume(v)`.
- Persistent 3D SFX: set one world-space listener every camera update. Start `play_loop_3d(channel, path, volume, x, y, z, max_dist)`, update via `set_loop_3d(channel, x, y, z, volume, occlusion)` (0.0 open to 1.0 muffled), and `stop_loop_3d(channel)` before unloading the source. Same channel/file retains phase. 32 channels; full scene replacement resets 3D playback. See `docs/SPATIAL_AUDIO_3D.md` in the engine repo.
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
2. Use `simulate_pacing` to estimate duration from the plan and check route reachability. All `victory_flags` must be obtainable together on a single route. `multi_scene_chain` tests scenes independently.
3. Call `save_scene` to persist edits before playtesting so `stop_play` restores the clean scene.
4. Run **`verify_playtest`** with ordered `phases` (`steps`, `click_ui`, `set_globals`) and declarative `assertions` (`grounded`/`grounded_3d`, `position`, `peak_position`, `moved_by`, `velocity`, `trigger_entered`, `global_equals`/`global_at_least`, `quest_status`, `quest_step_completed`, `dialogue_active`, `interactable_active`, `ui_visible`, `ui_text`, `ui_clicked`, `ui_layout_clean`, `no_error_logs`). `verify_playtest` automatically runs `start_play -> phases -> stop_play` and captures failure/final screenshots when requested.
5. For manual visual passes, use `set_play_state(playing: true)` + `run_input_sequence` + `screenshot` (including `show_colliders: true` and `show_grid: true` for hitbox/layout checks, and clean captures of title, gameplay, HUD, and modal/dialogue states) + `get_logs`, then `set_play_state(playing: false)`.

For real transitions run consecutive phases in a single `verify_playtest`. Start in the saved entry scene, perform the action, let the transition finish and check the destination plus a consequence. For example, adapt the names and frames to the project.

```json
{
  "scene_path": "scenes/main.ron",
  "phases": [
    {"frames": 2, "assertions": [{"type":"scene_is","path":"scenes/main.ron"}]},
    {"click_ui":"BoardTrain", "frames":45, "assertions":[
      {"type":"scene_is","path":"scenes/station.ron"},
      {"type":"global_equals","key":"has_ticket","value":true}
    ]}
  ]
}
```

Check `passed` and every phase. Empty runs report `status: "not_run"`. Do not inject the state being tested via `set_globals`. On older servers without `scene_is`, check a unique destination entity and confirm the active save path after stopping.

### Story outcomes and motion

When `set_story_bible` supports act outcomes, define the expected consequences once. For example, an act about a tape recorder might include this `outcomes` array.

```json
[
  {"id":"walk","checks":[{"type":"global_equals","key":"kept","value":true},{"type":"dialogue_active","source":"Desk","node_id":"walk"}]},
  {"id":"ride","checks":[{"type":"global_equals","key":"kept","value":false},{"type":"quest_status","quest_id":"rail","expected":"active"}]}
]
```

In `verify_playtest`, enter the conversation through normal input and check the result after choosing. Adapt the controls and widget names to the scene.

```json
{
  "phases":[
    {"steps":[{"keys_down":["e"],"frames":2},{"keys_up":["e"],"frames":10}],
     "assertions":[{"type":"motion","property":"opacity","entity":"DialogueSpeaker","end":1}]},
    {"steps":[{"keys_down":["1"],"frames":1},{"keys_up":["1"],"frames":1}],"expect_outcome":"walk"}
  ]
}
```

Repeat from the same starting scene with key 2 and `ride`. The chosen outcome must match all its checks and no sibling outcome can also match. Runs with `expect_outcome` reject `set_globals`. Test later consequences in subsequent phases.

Check `get_engine_api.playtest_verifier.assertion_types` for `motion`. Measure the phase containing the change. For a default title menu run this once, then again at `dt` 0.016666667 with 12 frames per phase.

```json
{
  "dt":0.033333333,
  "phases":[
    {"frames":6,"assertions":[{"type":"motion","entity":"TitleMenuTitle","property":"opacity","end":1,"max_step":0.26}]},
    {"click_ui":"PlayButton","frames":6,"assertions":[{"type":"ui_clicked","entity":"PlayButton"},{"type":"motion","entity":"PlayButton","property":"press","end":0}]}
  ]
}
```

Use a button that stays on screen for the press test. For a button that changes scenes, check `{"type":"motion","property":"scene_fade","end":0}` together with `scene_is` after enough frames for the full fade. Inspect `phase_results[].motion` for intermediate values and the largest step. Check intentional cuts and reduced motion by verifying the immediate destination or UI state. On older servers inspect multiple frames manually.

### Camera, clips and scene loads

Set `motion_budget.require_camera_motion` for moving cameras. Set `require_ui_transitions`, `require_character_animations` and `require_scene_transitions` according to the game. Leave a category off when it genuinely has no role, such as a fixed camera or no scene changes. `verify_playtest` reports `motion_budget.verified`, `unverified`, `exceptions` and `issues`. Use `enforce_motion_budget: true` on a complete route that exercises every required category. Short probes can report incomplete coverage. Missing evidence is never a smooth pass. Explicit assertions still run when a category is off.

For a 0.4 second camera move of four metres and a simultaneous change of pose, adapt this phase and its jump limits to the game. Repeat at 60 fps with 24 frames, scaling the step limit to match the tighter interval.

```json
{"dt":0.033333333,"frames":12,"assertions":[
  {"type":"motion","property":"camera","start":0,"middle":2,"end":4,"max_step":0.51},
  {"type":"motion","property":"camera_lens","start":60,"middle":50,"end":40},
  {"type":"motion","property":"pose","entity":"Porter","end_clip":"walk","max_step":0.3}
]}
```

`camera` and `camera_target` measure distance from the initial position or look point. `camera_lens` measures FOV in degrees or 2D zoom. `pose` measures the largest displacement of a visible node's translation or basis vectors in model space. Check the actual mesh, including skinned joints. `end_clip` requires a change. Use `crossfade_anim_3d("walk", 0.18)` when the action changes. Look at the rendered frames for contact and articulation.

Use `transition_to_scene(path)` for a 0.4 second fade, including retries. Earlier builds support `transition_to_scene(path, 0.4)`. Put a `scene_fade` assertion around the entire out/load/in and check `scene_is`. An intentional hard cut uses a phase field such as `"intentional_cut":"Match the clock face across years"`. For accessible skips call `skip_scene_transition()` on real player input during the fade. Use `cutscene_skip()` for skippable camera sequences. Check the destination and `motion_events` including the number of scene changes and skips. Exercise both normal and skip routes, including repeated presses. A skip or cut does not provide fade evidence.

## Branding & Export

- Before any export, set a unique game title and bespoke icon via `set_project_settings`:
  - Generate a square icon at `assets/textures/app_icon.png` using `generate_art` (`256x256`) or `generate_pixel_sprite` (`64x64`).
  - Call `set_project_settings` with `name`, `icon_path: "assets/textures/app_icon.png"`, optional `startup: { "logo_mode": "custom_image", "custom_logo_path": "assets/textures/app_icon.png" }`, and `android: { "package_id": "com.studio.<slug>", "orientation": "landscape" | "portrait" | "sensor", "icon_path": "assets/textures/app_icon.png" }`.
- Call `export_game`:
  - **Native desktop:** `target: "native"`, `pack_assets: true` -> creates `<ProjectName>.exe` + `game.fpk`, replacing the Windows `.exe` icon and runtime window icon with `icon_path`. Check `status == "standalone"` and `player_bundled == true`.
  - **Web (WASM):** `target: "wasm"` -> outputs `game.fpk`, `index.html`, `wasm_loader.js`, `favicon.png` (when `icon_path` is set), and `flopr_player.js` + `flopr_player_bg.wasm` (check `player_bundled == true`). Must be served over HTTP (e.g. `python -m http.server`), not `file://`.
  - **Android (APK):** `target: "android"`, `build_apk: true` (plus optional `package_id` / `orientation`) -> builds `app/build/outputs/apk/debug/app-debug.apk` when Android SDK/NDK/Gradle or prebuilt `libflopr_player.so` are available. Check `apk_built` and `build_status`.
