# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr `v0.5.0`

[English](README.md) | [Русский](README.ru.md)

**AI-first 2D и 3D игровой движок на Rust**, спроектированный специально для разработки игр вместе с ИИ-агентами: от генерации 2D- и 3D-графики, звуков и музыки до сборки сцен, визуальной проверки скриншотами, автоплейтеста и экспорта под Desktop / Web / Android — плюс визуальный редактор, автономный плеер, собственная 2D/3D-физика и скриптинг на Rhai.

## Создан для разработки игр с ИИ

Flopr — это не просто классический движок, к которому сбоку прикрутили нейросеть. Вся его архитектура изначально построена под замкнутый и проверяемый цикл работы ИИ-агента:

- **Встроенный MCP-сервер (`flopr_mcp`) + готовые скиллы**: stdio JSON-RPC сервер ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) с авто-описанием всех схем (`get_engine_api`), контрактами арт-дирекшна, нарратива и пейсинга (`set_art_direction`, `set_story_bible`, `set_pacing_spec`), сборкой целых уровней и UI-деревьев в один вызов (`build_scene_blueprint`, `build_ui_screen`), пакетным редактированием сущностей и тайлмапов (`spawn_entities`, `update_entities`, `set_tiles`, `scatter_entities`), префабами и записью Rhai-скриптов.
- **Замкнутая визуальная, композиционная и геймплейная проверка**: агент может делать headless-скриншоты напрямую с GPU (`screenshot` с сеткой и коллайдерами), получать многоракурсные превью 3D-моделей и анимаций (`turnaround`, `character_sheet`, `anim_strip_dual`), запускать аудит раскладки и анти-слоп гейты (`inspect_scene_layout`, `inspect_ui_layout`, `audit_slop`), проверять достижимость и темп (`simulate_pacing`), прогонять автоплейтесты (`verify_playtest`, `run_input_sequence`, `simulate_input`, `step_simulation`) и читать логи (`get_logs`).
- **Встроенная генерация всех 2D/3D ассетов**: процедурные 3D-модели в `.glb` (`generate_model3d` через программируемый `.model3d.rhai` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`, hard-surface примитивы, PBR-карты, скелет и пресеты анимаций), пиксель-арт и спрайтшиты (`generate_pixel_sprite`), стилизованный HD 2D SDF/векторный арт (`generate_art`), синтез звуковых эффектов (`generate_sfx`) и бесшовной зацикленной стерео-музыки (`generate_music`) сразу в `assets/` проекта — без внешних редакторов.
- **Экспорт в один вызов**: сборка под Windows/Linux/macOS (единый пакет `game.fpk`), Web (`wasm`) и Android (`apk`) прямо из MCP или визуального редактора.

## Готовые демопроекты и примеры

В репозитории доступны два играбельных демопроекта — их можно открыть в Project Hub или запустить напрямую в `flopr_player`:

- **[`projects/demo_2d_lantern`](projects/demo_2d_lantern) (*Lantern Foundry*)** — 2D-платформер в пиксель-арте с 9-slice латунными рамками интерфейса, покадровыми анимациями, движущимися платформами, динамическим 2D-светом и процедурным аудио.
- **[`projects/demo_3d_outpost`](projects/demo_3d_outpost) (*Solar Outpost 3D*)** — 3D-мини-приключение с процедурным ландшафтом `Terrain3D`, небом с облаками и дымкой горизонта, PBR-материалами камня и травы, анимированным `.model3d.rhai`-роботом (`scout_bot`), камерой от третьего лица, 3D-физикой и интерактивными маяками.

### Пример игры, созданной с ИИ на Flopr — *«До первого звонка» (FlaSy)*

**[«До первого звонка» (FlaSy)](docs/showcase)** — сюжетное 2D пиксель-арт приключение, целиком собранное с помощью ИИ в Flopr: исследование ночной станции с `y_sort`-сортировкой глубины, динамическим 2D-светом, CRT-головоломками и диалогами, мини-игрой на дрезине и пошагово-уклонительными босс-встречами:

| Главное меню и ночной свет | Исследование станции и CRT-архив |
| --- | --- |
| ![Главное меню](docs/showcase/flasy_menu.png) | ![Архив голосов](docs/showcase/flasy_archive.png) |

| Поездка на дрезине (мини-игра) | Встреча с Проводником и уклонение |
| --- | --- |
| ![Перегон на дрезине](docs/showcase/flasy_handcar.png) | ![Боевая фаза](docs/showcase/flasy_encounter.png) |

## Основные возможности

- **2D-рендерер (`flopr_render`, `wgpu`)**: батчинг спрайтов, Y-сортировка, `Sprite2D.pivot` и `y_sort_offset`, режимы камеры `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice спрайты, `clip_rect` scissor-клиппинг, параллакс-слои, аддитивные частицы, чанковый кэш `TileMap2D`, 2D-освещение (`PointLight2D` с конусами прожекторов + лайтмапа), постобработка (bloom, виньетка, хроматическая аберрация, tint), кастомные `.wgsl` фрагментные шейдеры с параметрами на сущность, а также рендер TTF/OTF и растровых шрифтов с поддержкой кириллицы.
- **3D-рендерер (`flopr_render::render3d`, `wgpu`)**: изолированный 4x MSAA forward+ конвейер PBR / Clay / Toon-Cel (`diffuse_wrap`, цветная тень `shadow_color`, Fresnel `rim`, инвертированная обводка), библиотека бесшовных 256x256 PBR-текстур (`grass`, `stone`, `brick`, `wood`, `metal`, `sand`, `snow`, `cobble`, `grid`), GPU instancing для непрозрачных мешей, 3-каскадные CSM-тени с 12-tap Poisson PCF, half-res GTAO, процедурное небо с FBM-облаками и дымкой + sky/ground-bounce IBL, HDR bloom + тонмаппинг (AgX, ACES, Neutral, Reinhard), `Terrain3D` с пресетами биомов и `flatten_zones`, `Billboard3D`, `ParticleEmitter3D`, GPU-скиннинг (`Animator3D`), загрузчик glTF 2.0 / `.glb` и бесконечная 3D-сетка (`fwidth`).
- **2D и 3D-физика, контроллеры, нарратив и катсцены (`flopr_core`, `flopr_physics3d`, `hecs`)**: spatial hash broadphase, OBB `Box` и `Circle` коллайдеры, односторонние платформы, триггеры, слои/маски столкновений, `restitution`/`mass`/`friction`, перенос движущимися платформами, CCD, DDA-рейкаст, поиск пути `A*`, импорт из Tiled/LDtk JSON; чистый Rust + `glam` 3D-физдвижок (`flopr_physics3d`: Box/OBB, Sphere, Capsule, Cylinder, `TriMeshBvh`, GJK/EPA, солвер + CCD, `move_and_slide_3d`, 3D raycast/overlap); встроенные контроллеры (`PlatformerController2D`, `TopDownController2D`, `ThirdPersonController3D`), `Interactable`, ветвящиеся диалоги `Dialogue`, многошаговый `QuestTracker`, `CutscenePlayer` и экранные переходы `ScreenOverlayState` (`fade`/`wipe`/`letterbox`).
- **Скриптинг на Rhai (`flopr_script`)**: колбэки `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy`; кэшируемый `import` модулей; `ExtraScripts` (несколько скриптов на одну сущность); полный API для 2D, 3D (`api3d`), катсцен (`api_cinematics`) и диалогов/квестов (`api_gameplay`); слои 3D-анимаций и процедурные переопределения костей; встроенная матбиблиотека (`clamp`, `lerp`, `move_toward`, `smoothstep`, `atan2`, `sign`, `angle_lerp_deg`); ввод с клавиатуры, мыши, мульти-геймпада и мультитача; сохранения в JSON/RON.
- **Система UI (`ui_pass` + `flopr_core`)**: адаптивное масштабирование (`ui_reference_size`, `ui_scale`) и якоря, `Panel` (скругление, `chamfer`-фаски, градиенты, 9-slice), `Label` (перенос строк, выравнивание, печатная машинка `visible_chars`, `[color=...]` rich-text), `Image`, `Button`, `ProgressBar`, `Slider`, `Toggle`, `TextInput`, контейнеры `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin`, `UiAlign` (`Start`/`Center`/`End`/`Stretch`), навигация фокусом и генератор экранов `build_ui_screen`.
- **Аудиосистема, процедурные SFX и музыка (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: неблокирующий аудиопоток, воспроизведение WAV, OGG Vorbis, `.sfx.ron` и `.music.ron`, раздельные каналы громкости, кроссфейд музыки, эмбиент-каналы, ограничение голосов, 2D-панорамирование и 3D-пространственный звук (`play_sfx_spatial_3d`, `set_listener_3d`), процедурный синтез SFX (`flopr_sfx`: 16 пресетов и DSP-эффекты) и процедурная стерео-музыка (`flopr_music`: 8 жанровых пресетов, step-секвенсор и драм-сетки).
- **Процедурные 3D-модели, Pixel Art и HD 2D Art (`flopr_mesh`, `flopr_pixel`, `flopr_art`)**: программируемый `.model3d.rhai` `bmesh` DSL, Surface Nets SDF, `BranchLoft`/`SectionLoft`/`Lathe`/`Loft`/hard-surface билдеры, запекание UV/AO и экспорт `.glb` (`flopr_mesh`); пиксель-арт генератор и упаковщик спрайтшитов (`flopr_pixel`); HD 2D SDF/векторный рендерер с SSAA (`flopr_art`).
- **Визуальный редактор и нативный установщик Windows (`flopr_editor`, `flopr_installer`, `egui`)**: темы Material 3 Expressive и GPU **Liquid Glass** с палитрами акцента, русский и английский интерфейсы, менеджер проектов, 2D- и 3D-вьюпорты с гизмо и пикингом, кнопки «Snap to Surface» и «Fit to Mesh», лента AI Activity, редактор скриптов Rhai, пиксель-арт редактор, SFX Studio, live-профайлер, дифф-Undo/Redo, окно экспорта, проверка обновлений на GitHub и нативный установщик Windows в стиле Liquid Glass (`flopr_installer`).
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
| [`crates/flopr_mcp`](crates/flopr_mcp) | Runtime движка, MCP-инструменты (`build_scene_blueprint`, `build_ui_screen`, `verify_playtest`, `audit_slop` и др.), экспортёр под Desktop / WASM / Android |
| [`crates/flopr_editor`](crates/flopr_editor) | Визуальная 2D/3D IDE на `egui`, темы Material 3 Expressive и Liquid Glass, локализация EN/RU, Project Hub, редактор спрайтов, SFX Studio, автообновление |
| [`crates/flopr_installer`](crates/flopr_installer) | Автономный установщик и деинсталлятор Windows в стиле GPU Liquid Glass с настройкой MCP и скиллов |
| [`crates/flopr_player`](crates/flopr_player) | Автономный раннер игры (десктопный exe и Android `NativeActivity` `cdylib`) |

## Быстрый старт

### Скачать готовую сборку (Windows)

Готовые сборки для Windows x86_64 — нативный **установщик** (`Flopr-v0.5.0-windows-x86_64-setup.exe`) и портативный архив (`Flopr-v0.5.0-windows-x86_64.zip`, включающий `Flopr.exe`, `flopr_player.exe`, `flopr_mcp.exe` и демопроекты `projects/demo_2d_lantern` и `projects/demo_3d_outpost`) — доступны на странице [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest).

Установщик Windows содержит все файлы для установки без интернета и устанавливает Flopr для текущего пользователя. Можно выбрать полную, компактную или выборочную установку либо только редактор, указать папку демопроекта и добавить ярлыки в меню «Пуск» и на рабочий стол. Поддерживаются Codex, Claude Code, Google Antigravity, OpenCode 1 и 2 и другие stdio-клиенты с секцией `mcpServers` в JSON или JSONC. Для стороннего клиента укажите путь к его конфигу и папке навыков. Если установщик обнаружит запущенный клиент, он предложит его перезапустить.

В настройках редактора можно выбрать русский или английский язык, переключиться между темами Material 3 Expressive и «Жидкое стекло», настроить акцентный цвет и проверить обновления. В Windows редактор по умолчанию проверяет GitHub при запуске. Для более новой стабильной версии с подходящим установщиком и хешем SHA‑256 редактор предложит скачивание. Если доступен только ZIP, редактор покажет ссылку на релиз.

### Системные требования

- **Готовый редактор и плеер (Windows)**: Windows 10/11 (x86_64), видеокарта с поддержкой Vulkan, DirectX 12 или OpenGL 3.3+, ~200 МБ ОЗУ, ~120 МБ на диске.
- **Сборка из исходников (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) и драйвер GPU с поддержкой Vulkan / DX12 / Metal / OpenGL.
- **Экспорт под Android (APK)**: цель Rust `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 или 21 и Gradle 8.7+.

### Запуск из исходников

```bash
cargo run --release --bin flopr_editor
```

В репозитории есть два готовых демопроекта: **Lantern Foundry** ([`projects/demo_2d_lantern`](projects/demo_2d_lantern), 2D-платформер в пиксель-арте) и **Solar Outpost 3D** ([`projects/demo_3d_outpost`](projects/demo_3d_outpost), 3D-мини-приключение). Откройте любой из них в Project Hub или запустите напрямую в плеере:

```bash
cargo run --release --bin flopr_player -- --project projects/demo_2d_lantern
cargo run --release --bin flopr_player -- --project projects/demo_3d_outpost
```

### Прогон тестов

```bash
cargo test --workspace
```

### Сборка релизного бандла и установщика под Windows

```powershell
./scripts/build_release.ps1
```

Скрипт собирает `flopr_editor`, `flopr_player` и `flopr_mcp` и складывает готовый комплект в `dist/Flopr/`.

Для сборки установщика Windows x86_64 используется тот же инструментарий Rust MSVC, что и для Flopr. Сам установщик использует только стандартную библиотеку Rust, `wgpu`/`egui` и API Windows.

```powershell
./scripts/build_release.ps1 -Setup
```

Готовый файл появится в `dist/Flopr-v<версия>-windows-x86_64-setup.exe`. Сохраните это имя при загрузке файла в релиз GitHub, чтобы установленный редактор мог находить и запускать обновление напрямую.

## Процесс разработки и объём кода

Flopr `v0.5.0` построен на чистом Rust и разбит на **14 независимых крейтов** поверх `wgpu`, `egui`, `hecs`, `rhai`, `rodio` и `winit`, а стабильность проверяется набором из **261 автотеста** (2D и 3D-физика и CCD, GJK/EPA и `TriMeshBvh`, поиск пути `A*`, встроенные контроллеры, диалоги и квесты, Rhai-рантайм, headless-рендер 2D/3D на GPU, пространственный звук, процедурный синтез SFX и музыки, генератор пиксель-арта, HD 2D SDF-арта и `.model3d.rhai`/SDF 3D `.glb`, авто-верификатор плейтеста и экспорт под Android/WASM).

Текущий объём кодовой базы в `crates/`: **139 652 строки** в **200 исходных файлах** (`184` файла `.rs` — `137 610` строк и `16` WGSL-шейдеров — `2 042` строки):

| Крейт | Файлов | Строк |
| --- | --- | --- |
| `flopr_mesh` | 35 | 24 884 |
| `flopr_editor` | 34 | 24 577 |
| `flopr_core` | 22 | 19 738 |
| `flopr_mcp` | 16 | 18 749 |
| `flopr_render` | 37 | 16 506 |
| `flopr_script` | 9 | 10 274 |
| `flopr_installer` | 10 | 6 961 |
| `flopr_sfx` | 8 | 4 734 |
| `flopr_art` | 6 | 3 098 |
| `flopr_pixel` | 4 | 2 763 |
| `flopr_music` | 6 | 2 559 |
| `flopr_physics3d` | 9 | 2 452 |
| `flopr_audio` | 1 | 1 260 |
| `flopr_player` | 3 | 1 097 |
| **Итого** | **200** | **139 652** |

## Документация

- [Туториал по созданию 2D и 3D-игр](docs/TUTORIAL.ru.md) ([English](docs/TUTORIAL.md))
- [Архитектура и правила 3D-подсистемы](docs/3D_ARCHITECTURE.md)
- [Гайд по сборке под Android и мультитачу](docs/ANDROID.ru.md) ([English](docs/ANDROID.md))
- [Скилл для AI-агентов (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## Лицензия

MIT — подробнее в [LICENSE](LICENSE).
