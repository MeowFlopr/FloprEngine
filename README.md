# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr `v0.5.0`

[English](README.md) | [Русский](README.ru.md)

An **AI-first 2D & 3D game engine** written in Rust — built from the ground up so AI coding agents (and human developers alongside them) can design, build, generate 2D/3D art & audio, visually verify, playtest, and export complete 2D and 3D games end-to-end, backed by a visual editor, standalone runtime player, Rhai scripting, pure-Rust 2D/3D physics, and Desktop/Web/Android export.

## Built for AI-Driven Game Development

Flopr is not just an engine with an AI wrapper bolted on — every layer is structured for autonomous, verifiable agent workflows:

- **Native MCP Server (`flopr_mcp`) + Bundled Skills**: stdio JSON-RPC server ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) with full schema discovery (`get_engine_api`), art-direction & narrative/pacing specs (`set_art_direction`, `set_story_bible`, `set_pacing_spec`), one-call scene and UI tree builders (`build_scene_blueprint`, `build_ui_screen`), batch entity/UI/tilemap authoring (`spawn_entities`, `update_entities`, `set_tiles`, `scatter_entities`), prefab management, and Rhai script writing.
- **Closed-Loop Visual, Layout & Gameplay Verification**: agents can inspect headless GPU renders (`screenshot` with optional grid and collider overlays), multi-view 3D model turnaround/character-sheet/animation-strip previews, spatial & UI layout audits (`inspect_scene_layout`, `inspect_ui_layout`, `audit_slop`), pacing & reachability simulations (`simulate_pacing`), automated end-to-end playtests (`verify_playtest`, `run_input_sequence`, `simulate_input`, `step_simulation`), and runtime logs (`get_logs`) to catch layout, physics, occlusion, and logic issues themselves.
- **All-in-One Procedural Asset Suite**: generate programmable/SDF 3D `.glb` models (`generate_model3d` with `.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`, hard-surface bevels, PBR surface maps, skeletal skinning, and animation presets), pixel-art spritesheets (`generate_pixel_sprite`), stylized HD 2D SDF/vector art (`generate_art`), procedural sound effects (`generate_sfx`), and seamless looping stereo music (`generate_music`) straight into project `assets/` — zero external asset editors required.
- **One-Call Export**: package standalone Windows/Linux/macOS (`game.fpk` bundles), Web (`wasm`), or Android (`apk`) builds directly via MCP or the visual editor.

## Playable Samples & Showcase

The repository includes two playable sample projects ready to open in the Project Hub or run directly in `flopr_player`:

- **[`projects/demo_2d_lantern`](projects/demo_2d_lantern) (*Lantern Foundry*)** — a 2D pixel-art platformer featuring custom 9-slice brass UI frames, animated sprite sheets, moving platforms, dynamic 2D lighting, and procedural SFX/music.
- **[`projects/demo_3d_outpost`](projects/demo_3d_outpost) (*Solar Outpost 3D*)** — a 3D exploration mini-adventure featuring `Terrain3D` alpine valley terrain, procedural sky with clouds & horizon haze, PBR stone/grass materials, a rigged `.model3d.rhai` hero bot (`scout_bot`), third-person camera & physics, and interactive beacons.

### Showcase: Made with AI in Flopr — *«До первого звонка» (Before the First Bell)*

**[«До первого звонка» (*Before the First Bell*)](docs/showcase)** — a full narrative 2D pixel-art adventure built with AI in Flopr, featuring top-down station exploration with `y_sort` depth occlusion, dynamic 2D lighting, CRT/dialogue puzzles, a railway handcar minigame, and bullet-dodge boss encounters:

| Main Menu & Atmospheric Lighting | Station Exploration & CRT Archive |
| --- | --- |
| ![Main Menu](docs/showcase/flasy_menu.png) | ![Archive Room](docs/showcase/flasy_archive.png) |

| Handcar Railway Minigame | Turn-Based & Bullet-Dodge Encounter |
| --- | --- |
| ![Handcar Ride](docs/showcase/flasy_handcar.png) | ![Boss Encounter](docs/showcase/flasy_encounter.png) |

## Highlights

- **2D Renderer (`flopr_render`, `wgpu`)**: batched sprite rendering, Y-sorting, `Sprite2D.pivot` & `y_sort_offset`, `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice sprites, `clip_rect` scissor clipping, parallax layers, additive particles, chunked `TileMap2D` rendering, `PointLight2D` dynamic lightmap with spotlight cones, multi-pass bloom/vignette/chromatic aberration/tint post-processing, custom `.wgsl` fragment shaders with per-entity parameters, and TTF/OTF + bitmap text rendering with Cyrillic support.
- **3D Renderer (`flopr_render::render3d`, `wgpu`)**: isolated 4x MSAA forward+ PBR/Clay/Toon-Cel pipeline (`diffuse_wrap`, tinted `shadow_color`, Fresnel `rim`, inverted-hull ink outlines), 256x256 procedural PBR surface maps (`grass`, `stone`, `brick`, `wood`, `metal`, `sand`, `snow`, `cobble`, `grid`), true 3D GPU instancing, 3-cascade CSM directional shadows with 12-tap Poisson PCF, half-res GTAO, procedural sky with FBM clouds & horizon haze + sky/ground-bounce IBL, HDR bloom + AgX/ACES/Neutral/Reinhard tonemapping, `Terrain3D` with biome presets & `flatten_zones`, `Billboard3D`, `ParticleEmitter3D`, GPU linear-blend skinning (`Animator3D`), glTF 2.0 / `.glb` loader, and infinite `fwidth` 3D grid.
- **2D & 3D Physics, Controllers, Narrative & Cinematics (`flopr_core`, `flopr_physics3d`, `hecs`)**: 2D spatial-hash broadphase, OBB/Box and circle colliders, one-way platforms, triggers, collision layers/masks, restitution/mass/friction, moving-platform carry, per-body CCD, DDA tilemap raycasting, `A*` pathfinding, Tiled/LDtk JSON import; pure-Rust + `glam` 3D physics (`flopr_physics3d`: Box/OBB, Sphere, Capsule, Cylinder, `TriMeshBvh`, GJK/EPA, PGS solver + CCD, `move_and_slide_3d`, raycast/sphere-overlap queries); built-in gameplay controllers (`PlatformerController2D`, `TopDownController2D`, `ThirdPersonController3D`), `Interactable`, branching `Dialogue`, multi-step `QuestTracker`, `CutscenePlayer`, and `ScreenOverlayState` (`fade`/`wipe`/`letterbox`).
- **Rhai Scripting (`flopr_script`)**: `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy` callbacks; module `import` caching; `ExtraScripts` multi-script entities; 2D, 3D (`api3d`), cinematics (`api_cinematics`), and gameplay/narrative (`api_gameplay`) bindings; layered 3D animations & procedural bone overrides; math stdlib (`clamp`, `lerp`, `move_toward`, `smoothstep`, `atan2`, `sign`, `angle_lerp_deg`); keyboard/mouse/multi-gamepad/multi-touch input; and JSON/RON user saves.
- **UI System (`ui_pass` + `flopr_core`)**: anchor-based responsive HUD scaling (`ui_reference_size`, `ui_scale`), `Panel` (rounded, `chamfer` octagonal bevels, gradients, 9-slice), `Label` (wrapping, alignment, typewriter `visible_chars`, `[color=...]` rich-text), `Image`, `Button` (9-slice & focus highlight), `ProgressBar`, `Slider`, `Toggle`, `TextInput`, `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin`, `UiAlign` (`Start`/`Center`/`End`/`Stretch`), keyboard/gamepad focus navigation, and archetype-driven `build_ui_screen`.
- **Audio, Procedural SFX & Music (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: non-blocking audio worker thread, WAV, OGG Vorbis, `.sfx.ron`, and `.music.ron` playback, separate master/SFX/music volumes, music crossfade, ambient channels, voice limit pruning, 2D stereo panning and 3D spatial audio (`play_sfx_spatial_3d`, `set_listener_3d`), procedural SFX synthesis (`flopr_sfx` with 16 presets & DSP effects), and procedural looping stereo music (`flopr_music` with 8 genre presets, step-sequencer, and drum grids).
- **Procedural 3D Models, Pixel Art & HD 2D Art (`flopr_mesh`, `flopr_pixel`, `flopr_art`)**: programmable `.model3d.rhai` `bmesh` DSL + isotropic Surface Nets SDF + `BranchLoft`/`SectionLoft`/`Lathe`/`Loft`/hard-surface builders + UV/contact-AO baking + `.glb` export (`flopr_mesh`); palette/primitive pixel-art & spritesheet generator (`flopr_pixel`); and SSAA HD 2D SDF/vector art generator (`flopr_art`).
- **Visual Editor & Native Windows Installer (`flopr_editor`, `flopr_installer`, `egui`)**: Material 3 Expressive & GPU **Liquid Glass** themes with customizable accent palettes, English & Russian UI localization, Project Hub, 2D & 3D viewports with gizmos & picking, "Snap to Surface" and "Fit to Mesh" helpers, AI Activity monitor, multi-tab Rhai editor, Pixel Sprite Editor, SFX Studio, live profiler, diff Undo/Redo, standalone export modal, Windows GitHub auto-updater, and a GPU Liquid Glass Windows installer (`flopr_installer`).
- **MCP Server & AI Skills (`flopr_mcp`)**: stdio JSON-RPC MCP server and bundled skills in [`skills/flopr-engine`](skills/flopr-engine/SKILL.md) and [`skills/flopr-engine-dev`](skills/flopr-engine-dev/SKILL.md).

## Workspace Layout

| Crate | Purpose |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS world (`hecs`), 2D/3D/UI components, 2D physics, built-in controllers, narrative/dialogue/quests, cinematics, `Terrain3D`, `game.fpk` pack format |
| [`crates/flopr_physics3d`](crates/flopr_physics3d) | Pure-Rust + `glam` 3D physics engine (OBB/Sphere/Capsule/Cylinder/`TriMeshBvh`, GJK/EPA, PGS solver, CCD, `CharacterController3D`) |
| [`crates/flopr_render`](crates/flopr_render) | `wgpu` 2D, 3D PBR/Toon/Clay, CSM shadows, GTAO, Sky/IBL, HDR bloom/tonemap, font atlas, tilemap chunk cache, and UI renderer |
| [`crates/flopr_script`](crates/flopr_script) | Rhai runtime, `SceneSnapshot`, module resolver, 2D/3D/cinematics/gameplay scripting APIs |
| [`crates/flopr_audio`](crates/flopr_audio) | Asynchronous `rodio` mixer with 2D/3D spatial panning, crossfading, ambient channels, and `.sfx.ron`/`.music.ron` playback |
| [`crates/flopr_sfx`](crates/flopr_sfx) | Procedural SFX synthesis engine with 16 presets, oscillators, envelopes, and DSP effects |
| [`crates/flopr_music`](crates/flopr_music) | Procedural looping stereo music composer with 8 genre presets, step-sequencer, and drum grids |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Procedural palette/primitive pixel-art generator, dithering, selective outlines, and spritesheet packer |
| [`crates/flopr_art`](crates/flopr_art) | Procedural non-pixel HD 2D SDF/vector art renderer with SSAA, shading modes, and keyframe animation |
| [`crates/flopr_mesh`](crates/flopr_mesh) | Procedural 3D `.glb` generator (`.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`, `SectionLoft`, hard-surface builders, decals, skeletal rigging, gait/anim presets) |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Headless/live engine runtime, MCP tools (`build_scene_blueprint`, `build_ui_screen`, `verify_playtest`, `audit_slop`, etc.), Desktop/WASM/Android exporter |
| [`crates/flopr_editor`](crates/flopr_editor) | Visual 2D/3D IDE (`egui`), Material 3 Expressive & Liquid Glass themes, EN/RU localization, Project Hub, Pixel Editor, SFX Studio, GitHub updater |
| [`crates/flopr_installer`](crates/flopr_installer) | Self-extracting GPU Liquid Glass Windows installer & uninstaller with MCP/skill auto-registration |
| [`crates/flopr_player`](crates/flopr_player) | Lightweight standalone game runtime (Desktop executable + Android `NativeActivity` `cdylib`) |

## Quick Start

### Download Prebuilt Binaries (Windows)

Ready-to-run Windows x86_64 builds — both the native **Windows Setup Installer** (`Flopr-v0.5.0-windows-x86_64-setup.exe`) and the portable ZIP (`Flopr-v0.5.0-windows-x86_64.zip`, containing `Flopr.exe`, `flopr_player.exe`, `flopr_mcp.exe`, and the `projects/demo_2d_lantern` and `projects/demo_3d_outpost` sample projects) — are published on the [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest) page.

The Windows setup executable installs per user and includes all files for offline installation. Choose an editor-only, compact, full, or custom install, with optional Start menu and desktop shortcuts and a configurable demo project location. Setup can register Flopr in Codex, Claude Code, Google Antigravity, OpenCode 1 or 2, and other stdio clients with an `mcpServers` JSON/JSONC configuration. For another client, enter the path to its config file and skills directory. If a selected client is running, setup can prompt you to reopen it.

**Editor Settings** lets you select English or Russian, choose between Material 3 Expressive and Liquid Glass themes, pick an accent palette, and check for updates. On Windows, Flopr checks GitHub at startup by default. A newer stable release with a matching installer and SHA-256 digest can be downloaded and opened directly from the editor. Releases that only include a ZIP open on GitHub.

### System Requirements

- **Prebuilt Editor & Player (Windows)**: Windows 10/11 (x86_64), GPU with Vulkan, DirectX 12, or OpenGL 3.3+ support, ~200 MB RAM, ~120 MB disk space.
- **Building from Source (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) + Vulkan / DX12 / Metal / OpenGL GPU driver.
- **Android APK Export**: Rust target `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 or 21, and Gradle 8.7+.

### Run from Source

```bash
cargo run --release --bin flopr_editor
```

The repository includes two playable sample projects — **Lantern Foundry** ([`projects/demo_2d_lantern`](projects/demo_2d_lantern), a 2D pixel-art platformer) and **Solar Outpost 3D** ([`projects/demo_3d_outpost`](projects/demo_3d_outpost), a 3D exploration mini-adventure). Open either from the Project Hub or run it directly in the standalone player:

```bash
cargo run --release --bin flopr_player -- --project projects/demo_2d_lantern
cargo run --release --bin flopr_player -- --project projects/demo_3d_outpost
```

### Run the Test Suite

```bash
cargo test --workspace
```

### Build a Portable Windows Release Bundle & Installer

```powershell
./scripts/build_release.ps1
```

This builds `flopr_editor`, `flopr_player`, and `flopr_mcp` and packages them into `dist/Flopr/`.

Build the Windows x86_64 installer with the same Rust MSVC toolchain used for Flopr. The installer uses only the Rust standard library, `wgpu`/`egui`, and Windows APIs.

```powershell
./scripts/build_release.ps1 -Setup
```

The script writes `dist/Flopr-v<version>-windows-x86_64-setup.exe`. Keep that filename when publishing a GitHub release so existing installations can auto-update directly from the editor.

## Development Process & Codebase Stats

Flopr `v0.5.0` is structured as **14 focused crates** with pure-Rust 2D & 3D physics (`wgpu`, `egui`, `hecs`, `rhai`, `rodio`, `winit`), backed by **261 automated unit tests** covering 2D & 3D physics/CCD, GJK/EPA & `TriMeshBvh`, `A*` navigation, built-in controllers, dialogue/quest runners, Rhai scripting, headless offscreen 2D/3D GPU rendering, spatial audio, procedural SFX/music synthesis, pixel-art, HD 2D SDF art, `.model3d.rhai`/SDF 3D `.glb` generation, automated playtest verification, and Android/WASM project export.

Measured source size across `crates/`: **139,652 lines of code** in **200 source files** (`184` Rust files — `137,610` lines, `16` WGSL shaders — `2,042` lines):

| Crate | Files | Lines |
| --- | --- | --- |
| `flopr_mesh` | 35 | 24,884 |
| `flopr_editor` | 34 | 24,577 |
| `flopr_core` | 22 | 19,738 |
| `flopr_mcp` | 16 | 18,749 |
| `flopr_render` | 37 | 16,506 |
| `flopr_script` | 9 | 10,274 |
| `flopr_installer` | 10 | 6,961 |
| `flopr_sfx` | 8 | 4,734 |
| `flopr_art` | 6 | 3,098 |
| `flopr_pixel` | 4 | 2,763 |
| `flopr_music` | 6 | 2,559 |
| `flopr_physics3d` | 9 | 2,452 |
| `flopr_audio` | 1 | 1,260 |
| `flopr_player` | 3 | 1,097 |
| **Total** | **200** | **139,652** |

## Documentation

- [2D & 3D Game Development Tutorial](docs/TUTORIAL.md) ([на русском](docs/TUTORIAL.ru.md))
- [3D Architecture & Engineering Rules](docs/3D_ARCHITECTURE.md)
- [Android Build & Touch Input Guide](docs/ANDROID.md) ([на русском](docs/ANDROID.ru.md))
- [AI Agent Skill (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## License

MIT — see [LICENSE](LICENSE).
