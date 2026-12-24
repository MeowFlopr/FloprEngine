# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr `v0.7.0`

[English](README.md) | [Русский](README.ru.md)

**AI-first 2D и 3D игровой движок на Rust**, спроектированный специально для разработки игр вместе с ИИ-агентами: от генерации 2D- и 3D-графики, звуков и музыки до сборки сцен, визуальной проверки скриншотами, автоплейтеста и экспорта под Desktop / Web / Android — плюс визуальный редактор, автономный плеер, собственная 2D/3D-физика и скриптинг на Rhai.

## Создан для разработки игр с ИИ

Flopr — это не просто классический движок, к которому сбоку прикрутили нейросеть. Вся его архитектура изначально построена под замкнутый и проверяемый цикл работы ИИ-агента:

- **Встроенный MCP-сервер (`flopr_mcp`) + готовые скиллы**: компактный stdio JSON-RPC сервер ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) с `--toolset core|full` (55 core-инструментов, ~18.8 КБ), секционным `get_engine_api`, пакетным `run_batch`, параллельной изоляцией игр (динамический порт + Headless по умолчанию), top-down планированием 3D-локаций (`plan_floorplan_3d` PNG-чертежи и `build_floorplan_3d`), сборкой сцен/UI в один вызов (`build_scene_blueprint`, `build_ui_screen`), пакетным редактированием (`spawn_entities`, `update_entities`, `set_tiles`, `scatter_entities`), standalone-генерацией без мусорных проектов, префабами и записью Rhai-скриптов.
- **Замкнутая визуальная, композиционная и геймплейная проверка**: агент может делать headless-скриншоты напрямую с GPU (`screenshot` с сеткой и коллайдерами), получать многоракурсные превью 3D-моделей и анимаций (`turnaround`, `character_sheet`, `anim_strip_dual`), запускать аудит раскладки и анти-слоп гейты (`inspect_scene_layout`, `inspect_ui_layout`, `audit_slop`), проверять достижимость и темп (`simulate_pacing`), прогонять автоплейтесты (`verify_playtest`, `run_input_sequence`, `simulate_input`, `step_simulation`) и читать логи (`get_logs`).
- **Встроенная генерация всех 2D/3D ассетов**: процедурные 3D-модели в `.glb` (`generate_model3d` через программируемый `.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`, hard-surface примитивы, PBR-карты, скелет и пресеты анимаций), пиксель-арт и спрайтшиты (`generate_pixel_sprite`), стилизованный HD 2D SDF/векторный арт (`generate_art`), синтез звуковых эффектов (`generate_sfx`) и бесшовной зацикленной стерео-музыки (`generate_music`) сразу в `assets/` проекта — без внешних редакторов.
- **Экспорт в один вызов**: сборка под Windows/Linux/macOS (единый пакет `game.fpk`), Web (`wasm`) и Android (`apk`) прямо из MCP или визуального редактора.
- **Таймлайн и видеостудия**: создание детерминированных 2D/3D-последовательностей с ключевыми кадрами камеры, скелетной анимацией, shape-треками, оверлеями и аудио; предпросмотр и экспорт в MP4, WebM, GIF или последовательность PNG, включая прозрачность и размытие движения.
- **Расширенное 3D-освещение и постобработка**: image-based lighting, глубина резкости, объёмное освещение, локальные тени и настройки ambient occlusion.

## Пример игры, созданной с ИИ на Flopr — *«До первого звонка» (FlaSy)*

**[«До первого звонка» (FlaSy)](docs/showcase)** — сюжетное 2D пиксель-арт приключение, целиком собранное с помощью ИИ в Flopr: исследование ночной станции с `y_sort`-сортировкой глубины, динамическим 2D-светом, CRT-головоломками и диалогами, мини-игрой на дрезине и пошагово-уклонительными босс-встречами:

| Главное меню и ночной свет | Исследование станции и CRT-архив |
| --- | --- |
| ![Главное меню](docs/showcase/flasy_menu.png) | ![Архив голосов](docs/showcase/flasy_archive.png) |

| Поездка на дрезине (мини-игра) | Встреча с Проводником и уклонение |
| --- | --- |
| ![Перегон на дрезине](docs/showcase/flasy_handcar.png) | ![Боевая фаза](docs/showcase/flasy_encounter.png) |

## Основные возможности

- **2D-рендерер (`flopr_render`, `wgpu`)**: батчинг спрайтов, Y-сортировка, `Sprite2D.pivot` и `y_sort_offset`, режимы камеры `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice спрайты, `clip_rect` scissor-клиппинг, параллакс-слои, аддитивные частицы, чанковый кэш `TileMap2D`, 2D-освещение (`PointLight2D` с конусами прожекторов + лайтмапа), постобработка (bloom, виньетка, хроматическая аберрация, tint), кастомные `.wgsl` фрагментные шейдеры с параметрами на сущность, а также рендер TTF/OTF и растровых шрифтов с поддержкой кириллицы.
- **3D-рендерер (`flopr_render::render3d`, `wgpu`)**: изолированный 4x MSAA forward+ конвейер PBR / Clay / Toon-Cel (`diffuse_wrap`, цветная тень `shadow_color`, Fresnel `rim`, инвертированная обводка, `wetness`), half-res SSR, локальные box-projected GGX `ReflectionProbe3D`, проецируемые `Decal3D`, библиотека 256x256 PBR-текстур, GPU instancing, 3-каскадные CSM-тени с плавным блендингом и PCSS, 32 слоя локальных теней (включая `Area`), screen-space contact shadows, half-res GTAO, volumetric-туман для Sun/Spot/Point, процедурное небо с FBM-облаками и исправленным по швам/полюсам IBL, HDR bloom + AgX/ACES/Neutral/Reinhard + FXAA 3.11 (`alpha_to_coverage`), `Terrain3D`, `Billboard3D`, `ParticleEmitter3D`, GPU-скиннинг (`Animator3D`), glTF 2.0 / `.glb` и бесконечная 3D-сетка (`fwidth`).
- **2D и 3D-физика, Floorplan/NavGrid, контроллеры, нарратив и катсцены (`flopr_core`, `flopr_physics3d`, `hecs`)**: 2D spatial hash broadphase, OBB/Circle коллайдеры, односторонние платформы, триггеры, слои/маски, перенос платформами, CCD, DDA-рейкаст, `A*`, импорт Tiled/LDtk; чистый Rust + `glam` 3D-физдвижок (`flopr_physics3d`: X-axis SAP broadphase, Box/OBB, Sphere, Capsule, Cylinder, QuickHull `ConvexHull`, `Compound`, `Arc<TriMeshBvh>`, GJK/EPA, тензоры инерции и крутящий момент, 4-точечные persistent manifolds с warm starting и sleeping, `Joint3D` `Fixed`/`Hinge`/`BallSocket`/`SpringDistance`, точные `ray_cylinder`/`overlap_sphere`/`raycast_all_3d`/swept-запросы, `move_and_slide_3d` с толканием тел и платформами); top-down `Floorplan3D` и бит-пакованный `NavGrid3D`; встроенные контроллеры, `Interactable`, ветвящиеся диалоги `Dialogue`, `QuestTracker`, `CutscenePlayer` и `ScreenOverlayState`.
- **Скриптинг на Rhai (`flopr_script`)**: колбэки `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy`; кэшируемый `import`; `ExtraScripts`; API для 2D, 3D (`api3d`), рантаймового процедурного 3D (`spawn_primitive_3d`, `spawn_proc_mesh_3d`, `set_material_3d`, `set_shader_params_3d`), `nav_*`, UI-микровзаимодействий (`ui_punch_scale`, `ui_shake`, `ui_flash`), катсцен и диалогов/квестов; слои 3D-анимаций и переопределения костей; матбиблиотека; ввод с клавиатуры, мыши, мульти-геймпада и мультитача; сохранения в JSON/RON.
- **Система UI (`ui_pass`, `ui_widgets`, `ui_loading`, `flopr_core`)**: адаптивное масштабирование (`ui_reference_size`, `ui_scale`), `Panel` (`chamfer`, градиенты, 9-slice), `Label` (перенос строк, `letter_spacing`, `tabular_nums`, `text_shadow`, `text_outline`, `visible_chars`, rich-text), бейджи `Keycap`, `Image`, `Button`, скошенный сегментированный `ProgressBar` с `trail_value`, `Slider`, `Toggle`, `TextInput`, 3D-якоря `world_anchor_3d`/`world_anchor_entity`, контейнеры, `StartupAnimationStyle` и 7 жанровых пресетов `build_ui_screen` по атласу `skills/flopr-engine/references/game-ui-atlas.md`.
- **Аудиосистема, процедурные SFX и музыка (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: неблокирующий аудиопоток, воспроизведение WAV, OGG Vorbis, `.sfx.ron` и `.music.ron`, раздельные каналы громкости, кроссфейд музыки, эмбиент-каналы, ограничение голосов, 2D-панорамирование и 3D-пространственный звук (`play_sfx_spatial_3d`, `set_listener_3d`), процедурный синтез SFX (`flopr_sfx`: 16 пресетов и DSP-эффекты) и процедурная стерео-музыка (`flopr_music`: 8 жанровых пресетов, step-секвенсор и драм-сетки).
- **Процедурные 3D-модели, Pixel Art и HD 2D Art (`flopr_mesh`, `flopr_pixel`, `flopr_art`)**: программируемый `.model3d.rhai` `bmesh` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`/`Lathe`/`Loft`/hard-surface билдеры, запекание UV/AO и экспорт `.glb` (`flopr_mesh`); пиксель-арт генератор и упаковщик спрайтшитов (`flopr_pixel`); HD 2D SDF/векторный рендерер с SSAA (`flopr_art`).
- **Визуальный редактор и нативный установщик Windows (`flopr_editor`, `flopr_installer`, `egui`)**: режимы **Вайбкодер / Обычный / Эксперт**, переработанный **Material 3 Expressive**, строгий Apple HIG **Liquid Glass** (непрозрачные панели контента + GPU-преломляющие плавающие капсулы с двойным линзированием и адаптивной яркостью) и новый стиль **Pro Studio**, командная палитра `Ctrl+K`, новые анимации загрузки, локализация EN/RU, Project Hub, 2D/3D-вьюпорты с контекстной плавающей панелью, динамический IPC (`127.0.0.1:0`), мульти-сессионная лента AI Activity, творческие студии, таймлайн, SFX Studio, профайлер, Undo/Redo, окно экспорта, автообновление и установщик.
- **MCP-сервер и AI-скиллы (`flopr_mcp`)**: stdio JSON-RPC MCP-сервер и скиллы в [`skills/flopr-engine`](skills/flopr-engine/SKILL.md) и [`skills/flopr-engine-dev`](skills/flopr-engine-dev/SKILL.md).

## Архитектура workspace

| Крейт | Назначение |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS-мир (`hecs`), компоненты 2D/3D/UI, 2D-физика, встроенные контроллеры, нарратив/диалоги/квесты, катсцены, `Terrain3D`, упаковщик `game.fpk` |
| [`crates/flopr_physics3d`](crates/flopr_physics3d) | 3D-физдвижок на чистом Rust + `glam` (OBB/Sphere/Capsule/Cylinder/`TriMeshBvh`, GJK/EPA, солвер, CCD, `CharacterController3D`) |
| [`crates/flopr_render`](crates/flopr_render) | 2D, 3D PBR/Toon/Clay-рендерер на `wgpu`, CSM-тени, GTAO, Sky/IBL, HDR bloom/tonemap, атлас шрифтов, чанки тайлмапов, UI-проход |
| [`crates/flopr_script`](crates/flopr_script) | Хост Rhai, `SceneSnapshot`, загрузчик модулей и полный API для 2D, 3D, катсцен и геймплея |
| [`crates/flopr_audio`](crates/flopr_audio) | Асинхронный аудио-движок на `rodio` с 2D/3D-панорамированием, кроссфейдом и воспроизведением `.sfx.ron`/`.music.ron` |
| [`crates/flopr_sfx`](crates/flopr_sfx) | Процедурный синтезатор SFX с 16 пресетами, осцилляторами, огибающими и DSP-эффектами |
| [`crates/flopr_music`](crates/flopr_music) | Процедурный композитор и синтезатор бесшовной стерео-музыки с 8 жанровыми пресетами, секвенсором и драм-сеткой |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Процедурный генератор пиксель-арта по палитрам, примитивам, дизерингу, selective outlines и спрайтшитам |
| [`crates/flopr_art`](crates/flopr_art) | Процедурный рендерер стилизованного HD 2D SDF/векторного арта с SSAA, шейдингом и анимацией |
| [`crates/flopr_mesh`](crates/flopr_mesh) | Процедурный генератор 3D `.glb` (`.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`, `SectionLoft`, hard-surface, декали, скиннинг, походки/анимации) |
| [`crates/flopr_timeline`](crates/flopr_timeline) | Детерминированные последовательности, анимационные треки, кривые и Rhai DSL |
| [`crates/flopr_video`](crates/flopr_video) | Офлайн-рендер последовательностей, сведение аудио и кодирование MP4/WebM/GIF/PNG |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Runtime движка, MCP-инструменты (`build_scene_blueprint`, `build_ui_screen`, `verify_playtest`, `audit_slop` и др.), экспортёр под Desktop / WASM / Android |
| [`crates/flopr_editor`](crates/flopr_editor) | Визуальная 2D/3D IDE на `egui`, темы Material 3 Expressive и Liquid Glass, локализация EN/RU, Project Hub, творческие студии, таймлайн, SFX Studio, автообновление |
| [`crates/flopr_installer`](crates/flopr_installer) | Автономный установщик и деинсталлятор Windows в стиле GPU Liquid Glass с настройкой MCP и скиллов |
| [`crates/flopr_player`](crates/flopr_player) | Автономный раннер игры (десктопный exe и Android `NativeActivity` `cdylib`) |

## Быстрый старт

### Скачать готовую сборку (Windows)

Готовые сборки для Windows x86_64 — нативный **установщик** и портативный архив — доступны на странице [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest).

Установщик Windows содержит все файлы для установки без интернета и устанавливает Flopr для текущего пользователя. Можно выбрать полную, компактную или выборочную установку либо только редактор и добавить ярлыки в меню «Пуск» и на рабочий стол. Поддерживаются Codex, Claude Code, Google Antigravity, OpenCode 1 и 2 и другие stdio-клиенты с секцией `mcpServers` в JSON или JSONC. Для стороннего клиента укажите путь к его конфигу и папке навыков. Если установщик обнаружит запущенный клиент, он предложит его перезапустить.

В настройках редактора можно выбрать русский или английский язык, переключиться между темами Material 3 Expressive и «Жидкое стекло», настроить акцентный цвет и проверить обновления. В Windows редактор по умолчанию проверяет GitHub при запуске. Для более новой стабильной версии с подходящим установщиком и хешем SHA‑256 редактор предложит скачивание. Если доступен только ZIP, редактор покажет ссылку на релиз.

### Системные требования

- **Готовый редактор и плеер (Windows)**: Windows 10/11 (x86_64), видеокарта с поддержкой Vulkan, DirectX 12 или OpenGL 3.3+, ~200 МБ ОЗУ, ~120 МБ на диске.
- **Сборка из исходников (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) и драйвер GPU с поддержкой Vulkan / DX12 / Metal / OpenGL.
- **Экспорт под Android (APK)**: цель Rust `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 или 21 и Gradle 8.7+.

### Запуск из исходников

```bash
cargo run --release --bin flopr_editor
```

Создайте новый проект из встроенных шаблонов Project Hub (Blank 2D, Platformer 2D, Top-Down 2D или 3D Sandbox) или запустите любой проект напрямую в плеере:

```bash
cargo run --release --bin flopr_player -- --project path/to/your_project
```

### Прогон тестов

```bash
cargo test --workspace
```

### Проверка проекта без запуска игры

В Windows можно проверить стартовую сцену и пути к скриптам без окна, GPU и выполнения игрового кода. Ключ `--json` включает отчёт в JSON. Чтобы проверить несколько проектов, укажи `--project` или `--pack` несколько раз.

```powershell
cargo run -p flopr_player --bin flopr_player -- --check --project "C:\Games\MyProject"
cargo run -p flopr_player --bin flopr_player -- --check --json --pack "C:\Games\Game.fpk"
```

### Сборка релизного бандла и установщика под Windows

```powershell
./scripts/build_release.ps1
```

Скрипт собирает `flopr_editor`, `flopr_player` и `flopr_mcp` и складывает готовый комплект в `dist/Flopr/`.

Для экспорта самостоятельной игры под Windows запускайте редактор или MCP из этого комплекта. Скрипт создаёт `flopr-build.json` в папке сборки Cargo и в `dist/Flopr/`. Оставьте манифест рядом с программами. Если Player отсутствует или проверка комплекта не прошла, экспорт сохранит только данные игры (`data_only`). Для каждой сборки выбирайте новую папку, чтобы старый `game.fpk` или файлы проекта не попали в новую игру.

Для сборки установщика Windows x86_64 используется тот же инструментарий Rust MSVC, что и для Flopr. Сам установщик использует только стандартную библиотеку Rust, `wgpu`/`egui` и API Windows.

```powershell
./scripts/build_release.ps1 -Setup
```

Готовый файл появится в `dist/Flopr-v<версия>-windows-x86_64-setup.exe`. Сохраните это имя при загрузке файла в релиз GitHub, чтобы установленный редактор мог находить и запускать обновление напрямую.

## Процесс разработки и объём кода

Flopr `v0.7.0` — крупное обновление AI-инструментов, 3D-графики, чистой Rust 3D-физики, игрового UI и редактора: компактный MCP с параллельной изоляцией игр, top-down планирование 3D-локаций и `NavGrid3D`, рантаймовый процедурный 3D в Rhai, SSR + локальные `ReflectionProbe3D` + `Decal3D` + FXAA 3.11 + 32 слоя теней, вращательная динамика с `ConvexHull`/`Compound`/`Joint3D`/sleeping, жанровый атлас UI и новые виджеты, режимы **Вайбкодер / Обычный / Эксперт**, аутентичные темы `Material3Expressive`/`LiquidGlass`/`ProStudio`, палитра команд `Ctrl+K`, новые анимации загрузки, запуск дочерних процессов без всплывающих окон и фоновый `flopr_player --headless-smoke`. Подробности — в [чейнджлоге](CHANGELOG.md).

В workspace **16 крейтов** и **303 исходных файла Rust/WGSL**: 280 файлов Rust (**200 364 строки**) и 23 WGSL-шейдера (**4 008 строк**), всего **204 372 строки исходного кода**.

| Крейт | Исходные файлы | Строки |
| --- | ---: | ---: |
| `flopr_art` | 6 | 3 277 |
| `flopr_audio` | 5 | 2 026 |
| `flopr_core` | 40 | 31 560 |
| `flopr_editor` | 47 | 35 108 |
| `flopr_installer` | 9 | 7 336 |
| `flopr_mcp` | 47 | 30 502 |
| `flopr_mesh` | 36 | 26 861 |
| `flopr_music` | 6 | 2 685 |
| `flopr_physics3d` | 12 | 6 571 |
| `flopr_pixel` | 4 | 2 907 |
| `flopr_player` | 4 | 2 057 |
| `flopr_render` | 61 | 31 018 |
| `flopr_script` | 10 | 13 618 |
| `flopr_sfx` | 7 | 4 948 |
| `flopr_timeline` | 5 | 2 624 |
| `flopr_video` | 4 | 1 274 |
| **Итого** | **303** | **204 372** |

## Документация

- [Плагины проектов: префабы и модули Rhai](docs/PROJECT_PLUGINS.ru.md)
- [Туториал по созданию 2D и 3D-игр](docs/TUTORIAL.ru.md) ([English](docs/TUTORIAL.md))
- [Архитектура и правила 3D-подсистемы](docs/3D_ARCHITECTURE.md)
- [Гайд по сборке под Android и мультитачу](docs/ANDROID.ru.md) ([English](docs/ANDROID.md))
- [Скилл для AI-агентов (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)
- [Чейнджлог](CHANGELOG.md)

## Лицензия

MIT — подробнее в [LICENSE](LICENSE).
