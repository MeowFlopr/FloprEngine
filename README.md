# FloprEngine

[English](README.md) | [Русский](README.ru.md)

A lightweight, AI-friendly 2D game engine written in Rust with a visual editor, standalone runtime player, procedural pixel-art generator, Rhai scripting, Android/WASM export, and a built-in MCP server.

> [!WARNING]
> **2D Only (3D Status Notice):** No work has been done on 3D gameplay or tooling yet. The 3D view toggle and basic mesh primitive exist solely as placeholders and are not suitable for creating 3D games. FloprEngine currently targets **2D game development**.

## Highlights

- **2D Renderer (`flopr_render`, `wgpu`)**: batched sprite rendering, Y-sorting, 9-slice sprites, `clip_rect` scissor clipping, parallax layers, additive particles, chunked `TileMap2D` rendering, `PointLight2D` dynamic lightmap, bloom/vignette/chromatic aberration/tint post-processing, custom `.wgsl` fragment shaders with per-entity parameters, and TTF/OTF + bitmap text rendering with Cyrillic support.
- **2D Physics & World (`flopr_core`, `hecs`)**: spatial-hash broadphase, OBB rotated box and circle colliders, one-way platforms, triggers, collision layers/masks, static + dynamic restitution, mass/friction, moving-platform carry, per-body CCD, DDA tilemap raycasting, `A*` pathfinding, Tiled/LDtk JSON tilemap import, additive scene loading, persistent entities, and hierarchical prefabs.
- **Rhai Scripting (`flopr_script`)**: `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy` callbacks; module `import` caching; `ExtraScripts` multi-script entities with slot-aware shared state; timers, tweens, animation control, A* & overlap queries, window/VSync/cursor/camera controls, keyboard/mouse/multi-gamepad/multi-touch input, and JSON/RON save slots.
- **UI System (`ui_pass` + `flopr_core`)**: anchor-based responsive HUD scaling (`ui_reference_size`), `Panel`, `Label` (wrapping, alignment, typewriter `visible_chars`, `[color=...]` rich-text), `Image`, `Button` (9-slice & focus highlight), `ProgressBar`, `Slider`, `Toggle`, `TextInput`, `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin`, and keyboard/gamepad focus navigation.
- **Audio Engine (`flopr_audio`, `rodio`)**: non-blocking audio worker thread, WAV & OGG Vorbis decoding, separate master/SFX/music volumes, music crossfade, ambient channels, voice limit pruning, and equal-power stereo spatial SFX panning.
- **Visual Editor & Pixel Art (`flopr_editor`, `flopr_pixel`, `egui`)**: project hub, entity hierarchy with drag-and-drop & groups, gizmos (Move/Rotate/Scale), tile painter + flood fill, scene/entity/component inspector, multi-tab Rhai editor with syntax highlighting, live profiler, built-in 2D Pixel Sprite Editor, diff Undo/Redo, and standalone export modal.
- **MCP Server & AI Skill (`flopr_mcp`)**: stdio JSON-RPC MCP server allowing AI coding agents to build scenes, inspect headless screenshots, simulate keyboard/mouse/touch input, step physics/scripts, inspect logs, generate pixel art, and export builds. Bundled skill lives in [`skills/flopr-engine`](skills/flopr-engine/SKILL.md).

## Workspace Layout

| Crate | Purpose |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS world (`hecs`), components, 2D physics, A*/tilemap tools, input, `game.fpk` pack format |
| [`crates/flopr_render`](crates/flopr_render) | `wgpu` 2D/UI renderer, lighting, post-processing, font atlas, tilemap chunk cache |
| [`crates/flopr_script`](crates/flopr_script) | Rhai runtime, `SceneSnapshot`, module resolver, full scripting API |
| [`crates/flopr_audio`](crates/flopr_audio) | Asynchronous `rodio` mixer with spatial panning, crossfading, and ambient channels |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Procedural palette/primitive pixel-art generator and spritesheet packer |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Headless/live engine runtime, MCP server tools, Desktop/WASM/Android exporter |
| [`crates/flopr_editor`](crates/flopr_editor) | Visual editor UI (`egui`) + Project Hub + built-in Pixel Editor |
| [`crates/flopr_player`](crates/flopr_player) | Lightweight standalone game runtime (Desktop executable + Android `NativeActivity` `cdylib`) |

## Quick Start

### Prerequisites

- Rust toolchain (`rustup` / `cargo`, edition 2024)
- Windows, Linux, or macOS desktop GPU supporting Vulkan, DX12, Metal, or OpenGL

### Run the Visual Editor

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

This builds `flopr_editor`, `flopr_player`, and `flopr_mcp` and packages them into `dist/FloprEngine/`.

## Documentation

- [2D Game Development Tutorial](docs/TUTORIAL.md) ([на русском](docs/TUTORIAL.ru.md))
- [Android Build & Touch Input Guide](docs/ANDROID.md) ([на русском](docs/ANDROID.ru.md))
- [AI Agent Skill (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## License

MIT — see [LICENSE](LICENSE).
