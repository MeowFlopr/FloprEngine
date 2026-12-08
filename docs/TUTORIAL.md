# Flopr 2D & 3D Game Tutorial

[English](TUTORIAL.md) | [Русский](TUTORIAL.ru.md)

Flopr supports both **2D** (`Mode2D` + `Ortho2D`) and **3D** (`Mode3D` + `Perspective3D`) game development with pure-Rust physics, built-in character/narrative controllers, procedural 2D/3D asset generation, and Rhai scripting.

## 1. Create a Project

Open `flopr_editor` (`cargo run --release --bin flopr_editor`), click **New Project**, choose a template (Empty, Top-Down, or Platformer), or open the bundled [`projects/demo_2d_lantern`](../projects/demo_2d_lantern) (2D pixel-art platformer) or [`projects/demo_3d_outpost`](../projects/demo_3d_outpost) (3D exploration mini-adventure).

A project directory has the following structure:

```text
my_game/
  project.ron
  scenes/main.ron
  scripts/
  prefabs/
  assets/
    textures/
    audio/
```

In **Project -> Project Settings**, configure your project title, `start_scene`, fixed timestep (`60 Hz` or `120 Hz`), gravity (`[0.0, -920.0]` for platformers, `[0.0, 0.0]` for top-down), window size, `VSync`, `ui_reference_size` (`[1280.0, 720.0]` recommended), and action bindings in `Input Map`.

## 2. Camera, Sprites, and Tilemaps

1. **Camera**: Every playable scene needs an active `Camera` entity (`mode: Ortho2D`, `active: true`). Set `follow_target` to `"Player"`, tune `follow_smooth`, and optionally set `virtual_height` (for example `360.0`) for crisp pixel-art scaling across aspect ratios.
2. **TileMap2D**: Add a `TileMap2D` entity, assign a tileset texture + grid size, and paint tiles in the viewport (**Paint tiles - T**). Leave `solid_tiles` empty if every placed tile should block movement, or list solid tile IDs explicitly in the Inspector.
3. **Sprites & Animation**: Add `Sprite2D` (`pixel_art: true` for crisp pixels, `layer` for draw order, or `y_sort: true` for top-down depth sorting). Add `SpriteAnimation` for frame-based clips or `AnimationPlayer` for keyframe tracks and blended transitions.

## 3. 2D Physics Setup

For any moving physical object, attach:
- `Transform`
- `Velocity`
- `Collider2D` (`Box` with `half_extents`, or `Circle` with `radius`)
- `RigidBody2D` (`gravity_scale: 1.0` for platformer, `0.0` for top-down; set `drag: 0.0` if your script sets velocity directly every frame)

For pickups, checkpoints, or damage zones, enable `is_trigger: true` on `Collider2D`. For fast bullets, enable `ccd: true`.

## 4. Writing Rhai Scripts

Attach a `Script` component pointing to `scripts/player.rhai`. Always use float literals (`0.0`, `220.0`, `1.0`) when passing positions, velocities, timers, or colors.

```rhai
fn on_start() {
    set_state("hp", 100);
}

fn on_update(dt) {
    let speed = get_param_or("speed", 220.0);
    let vx = 0.0;
    if is_action_down("move_left") { vx -= speed; }
    if is_action_down("move_right") { vx += speed; }

    let vy = get_vel_y();
    if is_action_just_pressed("jump") && is_grounded() {
        vy = 420.0;
        play_sfx("assets/audio/jump.wav", 0.8);
    }
    set_velocity(vx, vy);

    if is_action_down("move_left") { set_flip_x(true); }
    if is_action_down("move_right") { set_flip_x(false); }
}

fn on_trigger_enter(other) {
    if other.tag == "coin" {
        despawn_by_id(other.id);
        let score = get_global_or("score", 0) + 1;
        set_global("score", score);
        set_ui_text("ScoreLabel", "SCORE: " + score);
    }
}
```

You can also split reusable helpers into `scripts/utils.rhai` and import them:

```rhai
import "scripts/utils" as utils;
```

## 5. Lighting, Shaders, and UI

- **Lighting & Post-Processing**: Toggle **Scene** at the top of the Inspector panel to set `light2d_ambient` (darkens unlit areas) and post-process effects (bloom, vignette, chromatic aberration, tint). Attach `PointLight2D` components to torches, spells, or the player.
- **Custom Shaders**: Assign a `.wgsl` fragment shader file path to `Sprite2D.shader` and pass custom floats via `shader_params` or `set_entity_shader_params(id, x, y, z, w)` at runtime.
- **HUD & Menus**: Anchor UI entities (`Panel`, `Label`, `Button`, `ProgressBar`, `Slider`, `Toggle`, `TextInput`) inside layout containers (`HBox`, `VBox`, `GridContainer`, `ScrollContainer`). Handle button clicks in `on_event(name, data)` or `is_ui_button_clicked("play_btn")`.

## 6. Persistent Saves

To store player progress cleanly even after packing into `game.fpk` or exporting to Android, use:

```rhai
save_user_data("slot1", #{ level: 2, coins: 15 });
let data = load_user_data("slot1");
if data != () {
    log("Loaded level: " + data["level"]);
}
```

## 7. 3D Scenes, Built-In Controllers & Narrative

- **3D Mode**: Switch the scene to `Mode3D` (`set_view_mode("3d")`), add an active `Camera` (`mode: Perspective3D`), configure `Environment3D` (sky preset, clouds, fog, tonemapping) and optional `Terrain3D`, and spawn `.glb` models generated via `generate_model3d` (`.model3d.rhai` DSL or SDF/hard-surface specs) with `Material3D`, `Light3D`, `Collider3D`, `RigidBody3D`, and `Animator3D`. See [3D Architecture & Engineering Rules](3D_ARCHITECTURE.md).
- **Built-In Controllers & Narrative**: Attach `PlatformerController2D`, `TopDownController2D`, or `ThirdPersonController3D` for responsive movement, coyote time, jump buffering, and animation clip switching out of the box, and wire `Interactable`, branching `Dialogue`, and `QuestTracker` for interactive world progression.

## 8. Exporting Your Game

Open **File -> Export Game...** in `flopr_editor`:
- **Native Desktop**: Copies `flopr_player` and assets (enable `Pack project into single game.fpk bundle` for single-file distribution alongside the executable).
- **Web (WASM Bundle)**: Generates `game.fpk`, `index.html`, `wasm_loader.js`, and build steps for `wasm-bindgen`.
- **Android (APK)**: Packs `game.fpk`, generates the Gradle project, and builds a debug APK when NDK and Gradle are available. See [Android Guide](ANDROID.md).

## 9. Building with an AI Assistant (MCP)

Run `flopr_mcp` as an MCP server (or let your AI client launch `flopr_mcp` over stdio) and install [`skills/flopr-engine`](../skills/flopr-engine/SKILL.md). From there, the AI agent can inspect `get_engine_api`, generate sprites, build scenes, simulate gameplay frames, inspect screenshots, and export builds autonomously.
