# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr `v0.7.0`

[English](README.md) | [Русский](README.ru.md)

An **AI-first 2D & 3D game engine** written in Rust — built from the ground up so AI coding agents (and human developers alongside them) can design, build, generate 2D/3D art & audio, visually verify, playtest, and export complete 2D and 3D games end-to-end, backed by a visual editor, standalone runtime player, Rhai scripting, pure-Rust 2D/3D physics, and Desktop/Web/Android export.

## Built for AI-Driven Game Development

Flopr is not just an engine with an AI wrapper bolted on — every layer is structured for autonomous, verifiable agent workflows:

- **Native MCP Server (`flopr_mcp`) + Bundled Skills**: token-efficient stdio JSON-RPC server ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) with `--toolset core|full` (55 core tools, ~18.8 KB), sectioned schema discovery (`get_engine_api`), `run_batch`, parallel multi-game isolation (project-scoped auto-attach + headless default), top-down 3D floorplanning (`plan_floorplan_3d` PNG blueprints & `build_floorplan_3d`), one-call scene/UI builders (`build_scene_blueprint`, `build_ui_screen`), batch entity/UI/tilemap authoring (`spawn_entities`, `update_entities`, `set_tiles`, `scatter_entities`), standalone asset generation without throwaway projects, prefab management, and Rhai script writing.
- **Closed-Loop Visual, Layout & Gameplay Verification**: agents can inspect headless GPU renders (`screenshot` with optional grid and collider overlays), multi-view 3D model turnaround/character-sheet/animation-strip previews, spatial & UI layout audits (`inspect_scene_layout`, `inspect_ui_layout`, `audit_slop`), pacing & reachability simulations (`simulate_pacing`), automated end-to-end playtests (`verify_playtest`, `run_input_sequence`, `simulate_input`, `step_simulation`), and runtime logs (`get_logs`) to catch layout, physics, occlusion, and logic issues themselves.
- **All-in-One Procedural Asset Suite**: generate programmable/SDF 3D `.glb` models (`generate_model3d` with `.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`, hard-surface bevels, PBR surface maps, skeletal skinning, and animation presets), pixel-art spritesheets (`generate_pixel_sprite`), stylized HD 2D SDF/vector art (`generate_art`), procedural sound effects (`generate_sfx`), and seamless looping stereo music (`generate_music`) straight into project `assets/` — zero external asset editors required.
- **One-Call Export**: package standalone Windows/Linux/macOS (`game.fpk` bundles), Web (`wasm`), or Android (`apk`) builds directly via MCP or the visual editor.
- **Timeline & Video Studio**: create deterministic 2D/3D sequences with keyframed cameras, skeletal animation, shape tracks, overlays, and audio; preview and export MP4, WebM, GIF, or PNG sequences, including transparent overlays and motion blur.
- **Expanded 3D Lighting & Post-Processing**: image-based lighting, depth of field, volumetric lighting, local shadows, and ambient occlusion controls.

## Showcase: Made with AI in Flopr — *«До первого звонка» (Before the First Bell)*

**[«До первого звонка» (*Before the First Bell*)](docs/showcase)** — a full narrative 2D pixel-art adventure built with AI in Flopr, featuring top-down station exploration with `y_sort` depth occlusion, dynamic 2D lighting, CRT/dialogue puzzles, a railway handcar minigame, and bullet-dodge boss encounters:

| Main Menu & Atmospheric Lighting | Station Exploration & CRT Archive |
| --- | --- |
| ![Main Menu](docs/showcase/flasy_menu.png) | ![Archive Room](docs/showcase/flasy_archive.png) |

| Handcar Railway Minigame | Turn-Based & Bullet-Dodge Encounter |
| --- | --- |
| ![Handcar Ride](docs/showcase/flasy_handcar.png) | ![Boss Encounter](docs/showcase/flasy_encounter.png) |

## Highlights

- **2D Renderer (`flopr_render`, `wgpu`)**: batched sprite rendering, Y-sorting, `Sprite2D.pivot` & `y_sort_offset`, `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice sprites, `clip_rect` scissor clipping, parallax layers, additive particles, chunked `TileMap2D` rendering, `PointLight2D` dynamic lightmap with spotlight cones, multi-pass bloom/vignette/chromatic aberration/tint post-processing, custom `.wgsl` fragment shaders with per-entity parameters, and TTF/OTF + bitmap text rendering with Cyrillic support.
- **3D Renderer (`flopr_render::render3d`, `wgpu`)**: isolated 4x MSAA forward+ PBR/Clay/Toon-Cel pipeline (`diffuse_wrap`, tinted `shadow_color`, Fresnel `rim`, inverted-hull ink outlines, `wetness`), half-res Screen-Space Reflections (SSR), local box-projected GGX-prefiltered `ReflectionProbe3D` cubemaps, projected `Decal3D` volumes, 256x256 procedural PBR surface maps, true 3D GPU instancing, 3-cascade CSM shadows with cascade blending and PCSS contact hardening, 32 local shadow layers (including `Area` lights), screen-space contact shadows, half-res GTAO, Sun/Spot/Point volumetric fog, procedural sky with FBM clouds & seam/pole-corrected IBL, HDR bloom + AgX/ACES/Neutral/Reinhard tonemapping + FXAA 3.11 (`alpha_to_coverage`), `Terrain3D` with biome presets & `flatten_zones`, `Billboard3D`, `ParticleEmitter3D`, GPU linear-blend skinning (`Animator3D`), glTF 2.0 / `.glb` loader, and infinite `fwidth` 3D grid.
- **2D & 3D Physics, Floorplan/NavGrid, Controllers, Narrative & Cinematics (`flopr_core`, `flopr_physics3d`, `hecs`)**: 2D spatial-hash broadphase, OBB/Box and circle colliders, one-way platforms, triggers, collision layers/masks, moving-platform carry, per-body CCD, DDA tilemap raycasting, `A*` pathfinding, Tiled/LDtk JSON import; pure-Rust + `glam` 3D physics (`flopr_physics3d`: X-axis SAP broadphase, Box/OBB, Sphere, Capsule, Cylinder, QuickHull `ConvexHull`, `Compound`, `Arc<TriMeshBvh>`, GJK/EPA, analytical inertia & torque, persistent 4-point manifolds with warm starting & sleeping, `Joint3D` `Fixed`/`Hinge`/`BallSocket`/`SpringDistance`, exact `ray_cylinder`/`overlap_sphere`/`raycast_all_3d`/swept casts, `move_and_slide_3d` with dynamic pushing & moving platforms); top-down `Floorplan3D` & bit-packed `NavGrid3D`; built-in controllers (`PlatformerController2D`, `TopDownController2D`, `ThirdPersonController3D`), `Interactable`, branching `Dialogue`, `QuestTracker`, `CutscenePlayer`, and `ScreenOverlayState`.
- **Rhai Scripting (`flopr_script`)**: `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy` callbacks; module `import` caching; `ExtraScripts` multi-script entities; 2D, 3D (`api3d`), runtime procedural 3D (`spawn_primitive_3d`, `spawn_proc_mesh_3d`, `set_material_3d`, `set_shader_params_3d`), `nav_*` pathfinding, UI micro-interactions (`ui_punch_scale`, `ui_shake`, `ui_flash`), cinematics (`api_cinematics`), and gameplay/narrative (`api_gameplay`) bindings; layered 3D animations & bone overrides; math stdlib; keyboard/mouse/multi-gamepad/multi-touch input; and JSON/RON user saves.
- **UI System (`ui_pass`, `ui_widgets`, `ui_loading`, `flopr_core`)**: anchor-based responsive HUD scaling (`ui_reference_size`, `ui_scale`), `Panel` (rounded, `chamfer`, gradients, 9-slice), `Label` (wrapping, `letter_spacing`, `tabular_nums`, `text_shadow`, `text_outline`, typewriter `visible_chars`, `[color=...]` rich-text), `Keycap` badges, `Image`, `Button`, slanted segmented `ProgressBar` with `trail_value` (damage lag bar), `Slider`, `Toggle`, `TextInput`, `world_anchor_3d`/`world_anchor_entity`, `HBox`/`VBox`/`GridContainer`/`ScrollContainer`/`Margin`, configurable `StartupAnimationStyle` loading overlays, and genre-authentic `build_ui_screen` presets backed by `skills/flopr-engine/references/game-ui-atlas.md`.
- **Audio, Procedural SFX & Music (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: non-blocking audio worker thread, WAV, OGG Vorbis, `.sfx.ron`, and `.music.ron` playback, separate master/SFX/music volumes, music crossfade, ambient channels, voice limit pruning, 2D stereo panning and 3D spatial audio (`play_sfx_spatial_3d`, `set_listener_3d`), procedural SFX synthesis (`flopr_sfx` with 16 presets & DSP effects), and procedural looping stereo music (`flopr_music` with 8 genre presets, step-sequencer, and drum grids).
- **Procedural 3D Models, Pixel Art & HD 2D Art (`flopr_mesh`, `flopr_pixel`, `flopr_art`)**: programmable `.model3d.rhai` `bmesh` DSL + isotropic Surface Nets SDF + `BranchLoft`/`SectionLoft`/`Lathe`/`Loft`/hard-surface builders + UV/contact-AO baking + `.glb` export (`flopr_mesh`); palette/primitive pixel-art & spritesheet generator (`flopr_pixel`); and SSAA HD 2D SDF/vector art generator (`flopr_art`).
- **Visual Editor & Native Windows Installer (`flopr_editor`, `flopr_installer`, `egui`)**: `Vibe Coder` / `Standard` / `Expert` experience modes, redesigned **Material 3 Expressive**, Apple HIG-faithful **Liquid Glass** (opaque content surfaces + GPU-refracted floating capsules with dual-zone Snell lensing & adaptive luminance), and **Pro Studio** themes, Command Palette (`Ctrl+K`), style-aware startup/loading overlays, EN/RU localization, Project Hub, 2D & 3D viewports with contextual floating toolbar, multi-instance dynamic IPC (`127.0.0.1:0`), multi-session AI Activity monitor, creative studios, Timeline, SFX Studio, live profiler, diff Undo/Redo, export modal, GitHub updater, and native Windows installer.
- **MCP Server & AI Skills (`flopr_mcp`)**: stdio JSON-RPC MCP server and bundled skills in [`skills/flopr-engine`](skills/flopr-engine/SKILL.md) and [`skills/flopr-engine-dev`](skills/flopr-engine-dev/SKILL.md).

## Workspace Layout

| Crate | Purpose |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS world (`hecs`), 2D/3D/UI components, 2D physics, built-in controllers, narrative/dialogue/quests, cinematics, `Terrain3D`, `game.fpk` pack format |
| [`crates/flopr_physics3d`](crates/flopr_physics3d) | Pure-Rust + `glam` 3D physics engine (OBB/Sphere/Capsule/Cylinder/`TriMeshBvh`, GJK/EPA, PGS solver, CCD, `CharacterController3D`) |
| [`crates/flopr_render`](crates/flopr_render) | `wgpu` 2D, 3D PBR/Toon/Clay, CSM and local shadows, GTAO, Sky/IBL, volumetrics, depth of field, HDR bloom/tonemap, font atlas, tilemap chunk cache, and UI renderer |
| [`crates/flopr_script`](crates/flopr_script) | Rhai runtime, `SceneSnapshot`, module resolver, 2D/3D/cinematics/gameplay scripting APIs |
| [`crates/flopr_audio`](crates/flopr_audio) | Asynchronous `rodio` mixer with 2D/3D spatial panning, crossfading, ambient channels, and `.sfx.ron`/`.music.ron` playback |
| [`crates/flopr_sfx`](crates/flopr_sfx) | Procedural SFX synthesis engine with 16 presets, oscillators, envelopes, and DSP effects |
| [`crates/flopr_music`](crates/flopr_music) | Procedural looping stereo music composer with 8 genre presets, step-sequencer, and drum grids |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Procedural palette/primitive pixel-art generator, dithering, selective outlines, and spritesheet packer |
| [`crates/flopr_art`](crates/flopr_art) | Procedural non-pixel HD 2D SDF/vector art renderer with SSAA, shading modes, and keyframe animation |
| [`crates/flopr_mesh`](crates/flopr_mesh) | Procedural 3D `.glb` generator (`.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`, `SectionLoft`, hard-surface builders, decals, skeletal rigging, gait/anim presets) |
| [`crates/flopr_timeline`](crates/flopr_timeline) | Deterministic sequence evaluation, animation tracks, curves, and Rhai sequence DSL |
| [`crates/flopr_video`](crates/flopr_video) | Offline sequence rendering, audio mixing, and MP4/WebM/GIF/PNG-sequence encoding |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Headless/live engine runtime, MCP tools (`build_scene_blueprint`, `build_ui_screen`, `verify_playtest`, `audit_slop`, etc.), Desktop/WASM/Android exporter |
| [`crates/flopr_editor`](crates/flopr_editor) | Visual 2D/3D IDE (`egui`), Material 3 Expressive & Liquid Glass themes, EN/RU localization, Project Hub, creative studios, Timeline, SFX Studio, GitHub updater |
| [`crates/flopr_installer`](crates/flopr_installer) | Self-extracting GPU Liquid Glass Windows installer & uninstaller with MCP/skill auto-registration |
| [`crates/flopr_player`](crates/flopr_player) | Lightweight standalone game runtime (Desktop executable + Android `NativeActivity` `cdylib`) |

## Quick Start

### Download Prebuilt Binaries (Windows)

Ready-to-run Windows x86_64 builds — both the native **Windows Setup Installer** and the portable ZIP — are published on the [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest) page.

The Windows setup executable installs per user and includes all files for offline installation. Choose an editor-only, compact, full, or custom install, with optional Start menu and desktop shortcuts. Setup can register Flopr in Codex, Claude Code, Google Antigravity, OpenCode 1 or 2, and other stdio clients with an `mcpServers` JSON/JSONC configuration. For another client, enter the path to its config file and skills directory. If a selected client is running, setup can prompt you to reopen it.

**Editor Settings** lets you select English or Russian, choose between Material 3 Expressive and Liquid Glass themes, pick an accent palette, and check for updates. On Windows, Flopr checks GitHub at startup by default. A newer stable release with a matching installer and SHA-256 digest can be downloaded and opened directly from the editor. Releases that only include a ZIP open on GitHub.

### System Requirements

- **Prebuilt Editor & Player (Windows)**: Windows 10/11 (x86_64), GPU with Vulkan, DirectX 12, or OpenGL 3.3+ support, ~200 MB RAM, ~120 MB disk space.
- **Building from Source (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) + Vulkan / DX12 / Metal / OpenGL GPU driver.
- **Android APK Export**: Rust target `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 or 21, and Gradle 8.7+.

### Run from Source

```bash
cargo run --release --bin flopr_editor
```

Create a new project from the Project Hub templates (Blank 2D, Platformer 2D, Top-Down 2D, or 3D Sandbox) or run any project directly in the standalone player:

```bash
cargo run --release --bin flopr_player -- --project path/to/your_project
```

### Run the Test Suite

```bash
cargo test --workspace
```

### Check a Project Without Launching the Game

On Windows, validate startup scenes and attached script paths without opening a window, using the GPU, or running game scripts. Add `--json` for machine-readable output, and repeat `--project` or `--pack` to check multiple inputs.

```powershell
cargo run -p flopr_player --bin flopr_player -- --check --project "C:\Games\MyProject"
cargo run -p flopr_player --bin flopr_player -- --check --json --pack "C:\Games\Game.fpk"
```

### Build a Portable Windows Release Bundle & Installer

```powershell
./scripts/build_release.ps1
```

This builds `flopr_editor`, `flopr_player`, and `flopr_mcp` and packages them into `dist/Flopr/`.

For standalone Windows exports, run the editor or MCP from this bundle. The script writes `flopr-build.json` to both the Cargo release directory and `dist/Flopr/`. Keep the manifest alongside the executables. If Player is missing or verification fails, the export saves only game data (`data_only`). Choose a fresh folder for each build to avoid mixing old `game.fpk` or project files with a new game.

Build the Windows x86_64 installer with the same Rust MSVC toolchain used for Flopr. The installer uses only the Rust standard library, `wgpu`/`egui`, and Windows APIs.

```powershell
./scripts/build_release.ps1 -Setup
```

The script writes `dist/Flopr-v<version>-windows-x86_64-setup.exe`. Keep that filename when publishing a GitHub release so existing installations can auto-update directly from the editor.

## Development Process & Codebase Stats

Flopr `v0.7.0` delivers a major leap across AI tooling, 3D graphics, pure-Rust 3D physics, game UI, and editor UX: lean token-efficient MCP with parallel multi-game isolation, top-down 3D floorplanning & `NavGrid3D`, runtime procedural 3D in Rhai, SSR + local box-projected `ReflectionProbe3D` + `Decal3D` + FXAA 3.11 + 32-layer shadows, full rotational 3D physics with `ConvexHull`/`Compound`/`Joint3D`/sleeping, genre-authentic game UI primitives & atlas, `VibeCoder`/`Standard`/`Expert` editor modes, authentic `Material3Expressive`/`LiquidGlass`/`ProStudio` themes, Command Palette (`Ctrl+K`), redesigned loading animations, zero-popup `CREATE_NO_WINDOW` subprocess execution, and `flopr_player --headless-smoke`. See the [changelog](CHANGELOG.md) for details.

The workspace contains **16 crates** and **303 Rust/WGSL source files**: 280 Rust files (**200,364 lines**) and 23 WGSL shaders (**4,008 lines**), for **204,372 source lines** total.

| Crate | Source files | Lines |
| --- | ---: | ---: |
| `flopr_art` | 6 | 3,277 |
| `flopr_audio` | 5 | 2,026 |
| `flopr_core` | 40 | 31,560 |
| `flopr_editor` | 47 | 35,108 |
| `flopr_installer` | 9 | 7,336 |
| `flopr_mcp` | 47 | 30,502 |
| `flopr_mesh` | 36 | 26,861 |
| `flopr_music` | 6 | 2,685 |
| `flopr_physics3d` | 12 | 6,571 |
| `flopr_pixel` | 4 | 2,907 |
| `flopr_player` | 4 | 2,057 |
| `flopr_render` | 61 | 31,018 |
| `flopr_script` | 10 | 13,618 |
| `flopr_sfx` | 7 | 4,948 |
| `flopr_timeline` | 5 | 2,624 |
| `flopr_video` | 4 | 1,274 |
| **Total** | **303** | **204,372** |

## Documentation

- [Project plugins: reusable prefabs and Rhai modules](docs/PROJECT_PLUGINS.md)
- [2D & 3D Game Development Tutorial](docs/TUTORIAL.md) ([на русском](docs/TUTORIAL.ru.md))
- [3D Architecture & Engineering Rules](docs/3D_ARCHITECTURE.md)
- [Android Build & Touch Input Guide](docs/ANDROID.md) ([на русском](docs/ANDROID.ru.md))
- [AI Agent Skill (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)
- [Changelog](CHANGELOG.md)

## License

MIT — see [LICENSE](LICENSE).
