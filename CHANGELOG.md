# Changelog

## v0.7.0

### Added

- **Top-Down 3D Floorplan & Navigation**: `plan_floorplan_3d` (pure-CPU architectural PNG blueprint with room labels, doorway openings, prop clearances, light ranges, conflict highlights, and BFS reachability) and `build_floorplan_3d` (deduplicated shared walls, doorway lintels, colliders, snapped props, and baked bit-packed `NavGrid3D` with Rhai `nav_find_path_3d`, `nav_is_walkable_3d`, `nav_nearest_point_3d`).
- **Advanced 3D Lighting & Post-Processing**: `Material3D.wetness`, half-res Screen-Space Reflections (`ssr_enabled`, `ssr_intensity`), local box-projected GGX-prefiltered `ReflectionProbe3D` cubemaps (with `ProbeBakeKey` caching), 32 local shadow layers, `LightKind3D::Area` shadows, 10% CSM cascade blending, PCSS blocker-search variable penumbra, 5-step screen-space contact shadows, `Point` light volumetric scattering, projected `Decal3D` volumes, FXAA 3.11 + `alpha_to_coverage`, 6 semantic lighting mood presets, and exposure diagnostics in `compare_lighting`.
- **Pure-Rust 3D Physics (`flopr_physics3d`)**: analytical local/world inertia tensors and rotational impulse (`r x J`), `angular_damping`, parent-relative child rotation sync, persistent 4-point contact manifolds with warm starting, 8 PGS iterations, body sleeping & wake propagation, pure-Rust QuickHull `ConvexHull`, `Compound` colliders, `Joint3D` (`Fixed`, `Hinge`, `BallSocket`, `SpringDistance`), exact analytical `ray_cylinder` and `overlap_sphere`, `raycast_all_3d`, swept sphere/capsule/box casts, dynamic body pushing, and moving kinematic platform velocity inheritance in `CharacterController3D`.
- **Runtime Procedural 3D API in Rhai**: `proc_meshes_3d` versioned mesh registry with `spawn_primitive_3d`, `spawn_proc_mesh_3d`, `set_material_3d`, and `set_shader_params_3d`.
- **Game UI Primitives & Genre Reference Atlas**: `UiTextShadow`, `UiTextOutline`, `letter_spacing`, `tabular_nums`, `UiKind::Keycap`, slanted segmented `ProgressBar` with `trail_value` (damage lag bar), built-in `world_anchor_3d`/`world_anchor_entity` spatial markers, Rhai micro-interactions (`ui_punch_scale`, `ui_shake`, `ui_flash`, `set_ui_progress_trail`), `skills/flopr-engine/references/game-ui-atlas.md` (6 non-AI-slop genre families), and 7 genre-authentic `build_ui_screen` presets.
- **Editor Modes, Authentic Styles, Command Palette & Loading Animations**: `ExperienceMode` (`VibeCoder`, `Standard`, `Expert`), redesigned `Material3Expressive` (full tonal container roles, `SPATIAL`/`EFFECTS` springs, shape morphing, `containment_group`, `draw_split_button`, floating viewport contextual toolbar), strict Apple HIG `LiquidGlass` (opaque high-contrast content panels, GPU-refracted glass strictly on floating capsules with dual-zone Snell lensing and adaptive backdrop luminance), new `ProStudio` (Precision Dark) theme, fuzzy-search Command Palette (`Ctrl+K`), style-aware editor loading/startup overlays (`loading_ui.rs`), and `StartupAnimationStyle` (`MorphingEmblem`, `MinimalSweep`, `CinematicFade`, `None`) in `ui_loading.rs` and Project Settings.
- **Parallel Multi-Game Isolation & Lean MCP**: `--toolset core|full` (default `core`: 55 tools, ~18.8 KB, >61% smaller `tools/list`), sectioned `get_engine_api(section)`, `run_batch` tool, dynamic `127.0.0.1:0` IPC registry (`instances/editor_<pid>.json`), atomic `editor_settings.json` saving with concurrent recent-project merge, multi-session AI Activity display with "Open in New Window", isolated Headless MCP default with project-scoped auto-attach, `--attach`, 60s timeout, and automatic fallback to Headless.
- **Headless Player Smoke Runner & Project Plugins**: `flopr_player --headless-smoke` (deterministic background execution + optional JSON input & PNG capture without creating a window), `flopr_player --check` preflight, and opt-in project plugins (**Project → Project Plugins…** and MCP inspection).

### Changed & Fixed

- Updated workspace version and release documentation to `0.7.0`.
- Updated the editor's stable update check to recognize `v0.7.0` as the current version.
- Eliminated Windows pop-up console windows by routing all `flopr_video` and `flopr_mcp` subprocess calls through `CREATE_NO_WINDOW`, caching `ffmpeg_available()` with `OnceLock`, and preferring DX12 for headless `wgpu` on Windows.
- Fixed standalone native export (`native_export.rs`) returning `data_only` when `flopr_mcp.exe` runs without a sibling `Flopr.exe`.
- Made `generate_model3d` (`spec_files`, `texture_path`, `decals`, `import`, default `save_spec: false` standalone) and `inspect_models(path)` work cleanly without creating throwaway projects.
- Eliminated temporary file leaks (`TempFileGuard` for WAV/PNG, PID-scoped `studio/model3d.rs` preview cleanup, removed pre-dialog `create_dir_all`, immediate dead-PID session pruning).
- Converted `trimesh_bvh_cache` to `Arc<TriMeshBvh>` with `Physics3DScratch`, replaced `HashMap`/`HashSet` broadphase with allocation-reusing X-axis SAP, added per-cascade CSM frustum culling and `Render3DFrameScratch`, fixed IBL equirectangular seam/pole wrapping, split `flopr_mcp/src/lib.rs` (6,278 -> 355 lines), deduplicated `build.rs` via `scripts/embed_win_icon.rs`, and gated `flopr_setup` deps behind `setup-bin`.
- Improved editor workflows with hierarchy search, reliable duplication, scene undo preserving environment settings, 2D collision-query/broadphase/tilemap fixes, and nine-slice geometry fixes.

## v0.6.0

### Added

- Added `flopr_timeline` for deterministic sequence evaluation, animation tracks, curves, and the Rhai sequence DSL.
- Added `flopr_video` for offline rendering and export to MP4, WebM, GIF, and PNG sequences, with audio mixing, transparent backgrounds, and motion blur sampling.
- Added Timeline and standalone creative studios to the editor, including 2D art, 3D model, and music workflows.
- Added camera cuts, spline cameras, skeletal clips, shape tracks, audio clips, and environment tracks to sequence authoring.
- Added MCP workflows for sequence evaluation and video export, plus expanded model review, playtest, motion, and anti-slop analysis.
- Added 3D depth of field, image-based lighting, local shadows, and volumetric lighting support.
- Expanded editor controls and localization for the new studios, timeline, lighting, and rendering options.

### Changed

- Updated workspace version and release documentation to `0.6.0`.
- Updated the editor's stable update check to recognize `v0.6.0` as the current version.
- Removed machine-specific user profile paths from the bundled development instructions.

---

# История изменений

## v0.7.0

### Добавлено

- **Top-Down 3D-планировка и навигация**: `plan_floorplan_3d` (чисто CPU PNG-чертёж сверху с подписями комнат, проёмами дверей, отступами мебели, радиусами света, конфликтами и BFS-связностью) и `build_floorplan_3d` (дедуплицированные стены без Z-fighting, дверные перемычки, коллайдеры, пропы и запечённый бит-пакованный `NavGrid3D` с Rhai-функциями `nav_find_path_3d`, `nav_is_walkable_3d`, `nav_nearest_point_3d`).
- **Продвинутый 3D-свет и постобработка**: `Material3D.wetness`, half-res SSR (`ssr_enabled`, `ssr_intensity`), локальные box-projected GGX `ReflectionProbe3D` (с кэшированием `ProbeBakeKey`), 32 слоя локальных теней, тени для `LightKind3D::Area`, 10% CSM cascade blending, PCSS blocker-search, 5-шаговые screen-space contact shadows, volumetric-рассеяние для `Point`-ламп, проецируемые `Decal3D`, FXAA 3.11 + `alpha_to_coverage`, 6 семантических пресетов освещения и метрики экспозиции в `compare_lighting`.
- **Чистая Rust 3D-физика (`flopr_physics3d`)**: аналитические тензоры инерции и крутящий момент (`r x J`), `angular_damping`, синхронизация вращения дочерних сущностей, 4-точечные persistent contact manifolds с warm starting, 8 итераций PGS, sleeping с пробуждением, QuickHull `ConvexHull`, `Compound`-коллайдеры, `Joint3D` (`Fixed`, `Hinge`, `BallSocket`, `SpringDistance`), точные аналитические `ray_cylinder` и `overlap_sphere`, `raycast_all_3d`, swept sphere/capsule/box запросы, толкание динамических тел и наследование скорости кинематических платформ в `CharacterController3D`.
- **Рантаймовый процедурный 3D API в Rhai**: версионированный реестр `proc_meshes_3d` с `spawn_primitive_3d`, `spawn_proc_mesh_3d`, `set_material_3d` и `set_shader_params_3d`.
- **Игровые UI-примитивы и атлас референсов**: `UiTextShadow`, `UiTextOutline`, `letter_spacing`, `tabular_nums`, `UiKind::Keycap`, скошенный сегментированный `ProgressBar` с `trail_value` (полоска задержки урона), 3D-якоря `world_anchor_3d`/`world_anchor_entity`, Rhai-микровзаимодействия (`ui_punch_scale`, `ui_shake`, `ui_flash`, `set_ui_progress_trail`), атлас `skills/flopr-engine/references/game-ui-atlas.md` (6 жанровых семейств без AI-слопа) и 7 жанровых пресетов `build_ui_screen`.
- **Режимы редактора, аутентичные стили, палитра команд и анимации загрузки**: `ExperienceMode` (`Вайбкодер`, `Обычный`, `Эксперт`), переработанный `Material3Expressive` (тональные роли, пружины `SPATIAL`/`EFFECTS`, shape morphing, `containment_group`, `draw_split_button`, плавающая контекстная панель выделения), строгий Apple HIG `LiquidGlass` (непрозрачные контрастные панели контента, GPU-преломление строго на плавающих капсулах с двойным линзированием и адаптивной яркостью подложки), новый стиль `ProStudio` (Precision Dark), командная палитра `Ctrl+K`, новые стиль-зависимые анимации загрузки (`loading_ui.rs`) и `StartupAnimationStyle` (`MorphingEmblem`, `MinimalSweep`, `CinematicFade`, `None`) в `ui_loading.rs` и настройках проекта.
- **Параллельные игры и компактный MCP**: `--toolset core|full` (по умолчанию `core`: 55 инструментов, ~18.8 КБ, снижение `tools/list` >61%), секционный `get_engine_api(section)`, инструмент `run_batch`, динамический порт `127.0.0.1:0` с реестром `instances/editor_<pid>.json`, атомарный `editor_settings.json` со слиянием недавних проектов, отображение всех параллельных AI-сессий («Открыть в новом окне»), изолированный Headless по умолчанию с project-scoped auto-attach, `--attach`, таймаутом 60с и fallback в Headless.
- **Фоновая проверка плеера и плагины проектов**: `flopr_player --headless-smoke` (детерминированный запуск с JSON-вводом и скриншотом без окна), `flopr_player --check` и опциональные плагины проектов (**Проект → Плагины проекта…** и просмотр через MCP).

### Изменено и исправлено

- Версия workspace и документация обновлены до `0.7.0`.
- Проверка обновлений редактора считает `v0.7.0` текущей стабильной версией.
- Устранены всплывающие консольные окна на Windows: все дочерние процессы в `flopr_video` и `flopr_mcp` запускаются с `CREATE_NO_WINDOW`, `ffmpeg_available()` кэшируется через `OnceLock`, headless `wgpu` предпочитает DX12.
- Исправлен баг `data_only` в `native_export.rs` при экспорте из `flopr_mcp.exe` без соседнего `Flopr.exe`.
- `generate_model3d` (`spec_files`, `texture_path`, `decals`, `import`, `save_spec: false` по умолчанию в standalone) и `inspect_models(path)` работают без создания мусорных проектов.
- Устранены утечки временных файлов (`TempFileGuard` для WAV/PNG, PID-превью в `studio/model3d.rs`, удалён pre-dialog `create_dir_all`, мгновенная очистка мёртвых PID-сессий).
- `trimesh_bvh_cache` переведён на `Arc<TriMeshBvh>` с `Physics3DScratch`, broadphase переписан на переиспользуемый X-axis SAP, добавлен per-cascade CSM frustum culling и `Render3DFrameScratch`, исправлены швы/полюса IBL, монолит `flopr_mcp/src/lib.rs` разбит (6 278 -> 355 строк), дедуплицирован `build.rs` через `scripts/embed_win_icon.rs`, зависимости `flopr_setup` вынесены в feature `setup-bin`.
- Улучшены поиск по иерархии, дублирование объектов, отмена изменений сцены с сохранением окружения, пограничные случаи 2D-коллизий/тайлмапов и 9-slice геометрии.

## v0.6.0

### Добавлено

- Добавлен `flopr_timeline`: детерминированное вычисление последовательностей, анимационные треки, кривые и Rhai DSL.
- Добавлен `flopr_video`: офлайн-рендер и экспорт в MP4, WebM, GIF и последовательность PNG, сведение аудио, прозрачный фон и выборка размытия движения.
- В редактор добавлены таймлайн и отдельные творческие студии для 2D-арта, 3D-моделей и музыки.
- В создание последовательностей добавлены смены и сплайны камеры, скелетные клипы, shape- и аудиотреки, а также треки окружения.
- В MCP добавлены сценарии оценки последовательностей и экспорта видео, а также расширены проверка моделей, автоплейтест, анализ движения и аудит качества.
- Добавлены глубина резкости, image-based lighting, локальные тени и объёмное освещение для 3D.
- Расширены настройки и локализация редактора для новых студий, таймлайна, освещения и рендеринга.

### Изменено

- Версия workspace и тексты релиза обновлены до `0.6.0`.
- Проверка обновлений редактора считает `v0.6.0` текущей стабильной версией.
- Из инструкций разработки удалены пути к профилю конкретного пользователя.
