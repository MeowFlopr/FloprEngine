# Карта ключевых файлов

## Конфигурация, сборка и документация
- `Cargo.toml`: workspace-манифест и общие версии зависимостей.
- `scripts/build_release.ps1`: release-сборка `flopr_editor`, `flopr_player`, `flopr_mcp` в `dist/Flopr/`.
- `CHANGELOG.md`: двуязычная история изменений проекта.
- `docs/3D_ARCHITECTURE.md`: правила разработки, цветовые/RON-инварианты и план 3D.
- `progress.md`, `architecture.md`, `files.md`: компактная память проекта.

## Ядро и 3D-физика
- `crates/flopr_core/src/lib.rs`: корень ядра, модули и юнит-тесты `flopr_core`.
- `crates/flopr_core/src/components.rs`: 2D/UI/общие компоненты, `TweenProperty`, `UiKind::Panel` (`gradient_bottom_color`, `chamfer`), `UiElement.ui_scale`.
- `crates/flopr_core/src/cinematics.rs`: `ScreenOverlayState` (`fade`/`wipe`/`letterbox`), `CutscenePlayer` и `step_cutscene`.
- `crates/flopr_core/src/shape2d.rs`, `ui_motion.rs`: анимации UI и 2D shape primitives.
- `crates/flopr_core/src/world.rs`: `EngineWorld`, иерархия, твины, `world_to_screen_3d`, загрузка/сохранение сцен и префабов.
- `crates/flopr_core/src/physics.rs`: 2D-физика, UI hit-testing, тик `screen_overlay`/`cutscene` и 3D-аниматоров.
- `crates/flopr_core/src/scene3d/`: 3D-компоненты, меши, примитивы, скелет, glTF, 3D-пикинг, пространственные AABB/привязка (`spatial3d.rs`), мост 3D-физики (`physics3d_bridge.rs`).
- `crates/flopr_physics3d/src/`: чистый Rust 3D-движок физики (BVH, GJK/EPA, солвер, контроллер персонажа).

## Рендер и генерация моделей
- `crates/flopr_render/src/lib.rs`: `SceneRenderer`, выбор 2D/3D конвейера, PNG-рендер.
- `crates/flopr_render/src/ui_pass.rs`: UI-геометрия, градиентные и `chamfer` панели, `ui_scale`, `screen_overlay`.
- `crates/flopr_render/src/render3d/`: PBR + toon/rim (`pbr.wgsl`, `material_gpu.rs`, `types.rs`), CSM-тени, Sky/IBL, HDR bloom/tonemap, бесконечная 3D-сетка.
- Дополнительные 3D-проходы в `crates/flopr_render/src/render3d/`: depth of field, image-based lighting, локальные тени и объёмное освещение.
- `crates/flopr_mesh/src/`: процедурный генератор 3D-моделей (`spec.rs`, `uv_ao.rs`, `glb_export.rs`, `lib.rs` с `compile_spec_with_root` и встраиванием PNG).

## Редактор, скрипты, MCP, аудио
- `crates/flopr_editor/src/main.rs`, `theme.rs`, `icon.rs`, `hub.rs`, `ai_activity.rs`: IDE в стиле Material 3 Expressive с плавными переходами.
- `crates/flopr_editor/src/inspector.rs`: инспектор 2D/UI/3D с кнопкой «Snap to Surface».
- `crates/flopr_editor/src/editor3d/`: 3D-вьюпорт, 3D-гизмо, 3D-пикинг, 3D-инспектор (toon/rim, «Fit to Mesh») и шаблоны.
- `crates/flopr_script/src/`: `api.rs`, `api3d.rs`, `api_cinematics.rs`, `state.rs`, `snapshot.rs`.
- `crates/flopr_mcp/src/`: `lib.rs`, `tools3d.rs`, `preview3d.rs`, `sim_seq.rs`, `anti_slop.rs`, `spatial.rs`.
- `crates/flopr_mcp/src/tools_video.rs`, `crates/flopr_timeline/`, `crates/flopr_video/`: sequence tools, evaluation and offline video export.
- `crates/flopr_editor/src/studio/`, `src/timeline/`: standalone creative studios and timeline UI.
- `crates/flopr_audio/src/lib.rs`: аудио-движок с 2D и 3D пространственным позиционированием.
- `skills/flopr-engine/`: канонический навык MCP-разработки игр (синхронизирован с `.gemini` и `.codex`).
