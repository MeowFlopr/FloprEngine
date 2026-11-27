# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr

[English](README.md) | [Русский](README.ru.md)

An **AI-first 2D game engine** written in Rust — built from the ground up so AI coding agents (and human developers alongside them) can design, build, generate art & audio, visually verify, playtest, and export complete 2D games end-to-end, backed by a visual editor, standalone runtime player, Rhai scripting, and Desktop/Web/Android export.

> [!WARNING]
> **2D Only (3D Status Notice):** No work has been done on 3D gameplay or tooling yet. The 3D view toggle and basic mesh primitive exist solely as placeholders and are not suitable for creating 3D games. Flopr currently targets **2D game development**.

## Built for AI-Driven Game Development

Flopr is not just an engine with an AI wrapper bolted on — every layer is structured for autonomous, verifiable agent workflows:

- **Native MCP Server (`flopr_mcp`) + Bundled Skill**: stdio JSON-RPC server ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) with full schema discovery (`get_engine_api`), batch entity/UI/tilemap authoring (`spawn_entities`, `update_entities`, `set_tiles`), prefab management, and Rhai script writing.
- **Closed-Loop Visual & Gameplay Verification**: agents can launch headless GPU renders (`screenshot` with optional grid and 2D collider overlays), drive real input (`simulate_input` for keyboard, mouse, and multi-touch), advance deterministic fixed-dt steps (`step_simulation`), and inspect runtime logs (`get_logs`) to catch layout, occlusion, and logic issues themselves.
- **All-in-One Procedural Asset Suite**: generate pixel-art spritesheets (`generate_pixel_sprite`), stylized HD 2D SDF/vector art (`generate_art`), procedural sound effects (`generate_sfx`), and seamless looping stereo music (`generate_music`) straight into project `assets/` — zero external asset editors required.
- **One-Call Export**: package standalone Windows/Linux/macOS (`game.fpk` bundles), Web (`wasm`), or Android (`apk`) builds directly via MCP or the visual editor.

## Showcase: Made with AI in Flopr

**[«До первого звонка» (*Before the First Bell*)](docs/showcase)** — a full narrative 2D pixel-art adventure built with AI in Flopr, featuring top-down station exploration with `y_sort` depth occlusion, dynamic 2D lighting, CRT/dialogue puzzles, a railway handcar minigame, and bullet-dodge boss encounters:

| Main Menu & Atmospheric Lighting | Station Exploration & CRT Archive |
| --- | --- |
| ![Main Menu](docs/showcase/flasy_menu.png) | ![Archive Room](docs/showcase/flasy_archive.png) |

| Handcar Railway Minigame | Turn-Based & Bullet-Dodge Encounter |
| --- | --- |
| ![Handcar Ride](docs/showcase/flasy_handcar.png) | ![Boss Encounter](docs/showcase/flasy_encounter.png) |

## Highlights

- **2D Renderer (`flopr_render`, `wgpu`)**: batched sprite rendering, Y-sorting, `Sprite2D.pivot` & `y_sort_offset`, `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice sprites, `clip_rect` scissor clipping, parallax layers, additive particles, chunked `TileMap2D` rendering, `PointLight2D` dynamic lightmap, bloom/vignette/chromatic aberration/tint post-processing, custom `.wgsl` fragment shaders with per-entity parameters, and TTF/OTF + bitmap text rendering with Cyrillic support.
- **2D Physics & World (`flopr_core`, `hecs`)**: spatial-hash broadphase, OBB rotated box and circle colliders, one-way platforms, triggers, collision layers/masks, static + dynamic restitution, mass/friction, moving-platform carry, per-body CCD, DDA tilemap raycasting, `A*` pathfinding, Tiled/LDtk JSON tilemap import, additive scene loading, persistent entities, and hierarchical prefabs.
- **Rhai Scripting (`flopr_script`)**: `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy` callbacks; module `import` caching; `ExtraScripts` multi-script entities with slot-aware shared state; timers, tweens, animation control, A* & overlap queries, window/VSync/cursor/camera controls, keyboard/mouse/multi-gamepad/multi-touch input, and JSON/RON save slots.
- **UI System (`ui_pass` + `flopr_core`)**: anchor-based responsive HUD scaling (`ui_reference_size`), `Panel`, `Label` (wrapping, alignment, typewriter `visible_chars`, `[color=...]` rich-text), `Image`, `Button` (9-slice & focus highlight), `ProgressBar`, `Slider`, `Toggle`, `TextInput`, `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin`, and keyboard/gamepad focus navigation.
- **Audio, Procedural SFX & Music (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: non-blocking audio worker thread, WAV, OGG Vorbis, `.sfx.ron`, and `.music.ron` playback, separate master/SFX/music volumes, music crossfade, ambient channels, voice limit pruning, equal-power stereo spatial SFX panning, procedural SFX synthesis (`flopr_sfx` with 16 presets & DSP effects), and procedural looping stereo music (`flopr_music` with 8 genre presets, step-sequencer, and drum grids).
- **Visual Editor, Pixel Art & HD 2D Art (`flopr_editor`, `flopr_pixel`, `flopr_art`, `egui`)**: project hub, optional startup & project-loading animations, entity hierarchy with drag-and-drop, groups, and sorting, gizmos (Move/Rotate/Scale), tile painter + flood fill, scene/entity/component inspector, multi-tab Rhai editor with syntax highlighting, live profiler, built-in 2D Pixel Sprite Editor, built-in SFX Studio, procedural pixel-art (`flopr_pixel`), stylized HD 2D SDF/vector art (`flopr_art`), diff Undo/Redo, and standalone export modal (plus customizable zero-artificial-delay startup & scene-loading screens in `flopr_player`).
- **MCP Server & AI Skill (`flopr_mcp`)**: stdio JSON-RPC MCP server and bundled skills in [`skills/flopr-engine`](skills/flopr-engine/SKILL.md) and [`skills/flopr-engine-dev`](skills/flopr-engine-dev/SKILL.md).

## Workspace Layout

| Crate | Purpose |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS world (`hecs`), components, 2D physics, A*/tilemap tools, input, `game.fpk` pack format |
| [`crates/flopr_render`](crates/flopr_render) | `wgpu` 2D/UI renderer, lighting, post-processing, font atlas, tilemap chunk cache, loading overlay |
| [`crates/flopr_script`](crates/flopr_script) | Rhai runtime, `SceneSnapshot`, module resolver, full scripting API |
| [`crates/flopr_audio`](crates/flopr_audio) | Asynchronous `rodio` mixer with spatial panning, crossfading, ambient channels, and `.sfx.ron`/`.music.ron` playback |
| [`crates/flopr_sfx`](crates/flopr_sfx) | Procedural SFX synthesis engine with 16 presets, oscillators, envelopes, and DSP effects |
| [`crates/flopr_music`](crates/flopr_music) | Procedural looping stereo music composer with 8 genre presets, step-sequencer, and drum grids |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Procedural palette/primitive pixel-art generator, dithering, selective outlines, and spritesheet packer |
| [`crates/flopr_art`](crates/flopr_art) | Procedural non-pixel HD 2D SDF/vector art renderer with SSAA, shading modes, and keyframe animation |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Headless/live engine runtime, MCP server tools, Desktop/WASM/Android exporter |
| [`crates/flopr_editor`](crates/flopr_editor) | Visual editor UI (`egui`) + Project Hub + Pixel Editor + SFX Studio |
| [`crates/flopr_player`](crates/flopr_player) | Lightweight standalone game runtime (Desktop executable + Android `NativeActivity` `cdylib`) |

## Quick Start

### Download Prebuilt Binaries (Windows)

Ready-to-run Windows x86_64 builds (`Flopr.exe`, `flopr_player.exe`, `flopr_mcp.exe`, and `projects/demo_sandbox`) are published on the [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest) page.

### System Requirements

- **Prebuilt Editor & Player (Windows)**: Windows 10/11 (x86_64), GPU with Vulkan, DirectX 12, or OpenGL 3.3+ support, ~200 MB RAM, ~100 MB disk space.
- **Building from Source (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) + Vulkan / DX12 / Metal / OpenGL GPU driver.
- **Android APK Export**: Rust target `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 or 21, and Gradle 8.7+.

### Run from Source

```bash
cargo run --release --bin flopr_editor
```

The repository includes a playable sample project in [`projects/demo_sandbox`](projects/demo_sandbox) (open it from the Project Hub or run it directly in the standalone player):

```bash
cargo run --release --bin flopr_player -- --project projects/demo_sandbox
```

### Run the Test Suite

```bash
cargo test --workspace
```

### Build a Portable Windows Release Bundle

```powershell
./scripts/build_release.ps1
```

This builds `flopr_editor`, `flopr_player`, and `flopr_mcp` and packages them into `dist/Flopr/`.

## Development Process & Codebase Stats

Flopr was built through iterative AI-assisted Rust engineering into 11 focused crates with zero external runtime engine dependencies (`wgpu`, `egui`, `hecs`, `rhai`, `rodio`, `winit`), backed by **88 automated unit tests** covering 2D physics/CCD, OBB collisions, `A*` navigation, Rhai scripting, headless offscreen GPU rendering, spatial audio, procedural SFX/music synthesis, pixel-art & HD 2D SDF art generation, and Android/WASM project export.

Measured source size across `crates/`: **57,663 lines of code** in **75 source files** (`72` Rust files — `57,504` lines, `3` WGSL shaders — `159` lines):

| Crate | Files | Lines |
| --- | --- | --- |
| `flopr_editor` | 18 | 14,849 |
| `flopr_core` | 7 | 9,334 |
| `flopr_render` | 13 | 7,314 |
| `flopr_script` | 6 | 6,191 |
| `flopr_mcp` | 3 | 4,901 |
| `flopr_sfx` | 8 | 4,733 |
| `flopr_art` | 6 | 2,771 |
| `flopr_pixel` | 4 | 2,762 |
| `flopr_music` | 6 | 2,558 |
| `flopr_audio` | 1 | 1,155 |
| `flopr_player` | 3 | 1,095 |
| **Total** | **75** | **57,663** |

## Documentation

- [2D Game Development Tutorial](docs/TUTORIAL.md) ([на русском](docs/TUTORIAL.ru.md))
- [Android Build & Touch Input Guide](docs/ANDROID.md) ([на русском](docs/ANDROID.ru.md))
- [AI Agent Skill (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## License

MIT — see [LICENSE](LICENSE).
