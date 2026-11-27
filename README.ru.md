# <img src="assets/brand/flopr_logo_512.png" alt="Flopr" width="36" valign="middle" /> Flopr

[English](README.md) | [Русский](README.ru.md)

**AI-first 2D игровой движок на Rust**, спроектированный специально для разработки игр вместе с ИИ-агентами: от генерации графики, звуков и музыки до сборки сцен, визуальной проверки скриншотами, автоплейтеста и экспорта под Desktop / Web / Android — плюс полноценный визуальный редактор, автономный плеер и скриптинг на Rhai.

> [!WARNING]
> **Только 2D (статус 3D):** Над 3D-частью движка работа вообще не велась. Переключатель 3D-режима и базовые заготовки существуют исключительно для галочки, и полноценную 3D-игру на них сейчас сделать нельзя. Flopr на текущем этапе — это **движок для 2D-игр**.

## Создан для разработки игр с ИИ

Flopr — это не просто классический движок, к которому сбоку прикрутили нейросеть. Вся его архитектура изначально построена под замкнутый и проверяемый цикл работы ИИ-агента:

- **Встроенный MCP-сервер (`flopr_mcp`) + готовый скилл**: stdio JSON-RPC сервер ([`skills/flopr-engine`](skills/flopr-engine/SKILL.md)) с авто-описанием всех схем (`get_engine_api`), пакетным созданием/обновлением сущностей, тайлмапов и UI (`spawn_entities`, `update_entities`, `set_tiles`), работой с префабами и записью Rhai-скриптов.
- **Замкнутая визуальная и геймплейная проверка**: агент может делать headless-скриншоты напрямую с GPU (`screenshot`, в том числе с сеткой и коллайдерами), эмулировать ввод (`simulate_input` — клавиатура, мышь, мультитач), шагать симуляцию (`step_simulation`) и читать логи (`get_logs`), чтобы сам находить баги верстки, перекрытий или логики.
- **Встроенная генерация всех ассетов**: процедурный пиксель-арт и спрайтшиты (`generate_pixel_sprite`), стилизованный HD 2D SDF/векторный арт (`generate_art`), синтез звуковых эффектов (`generate_sfx`) и бесшовной зацикленной стерео-музыки (`generate_music`) сразу в `assets/` проекта — без внешних редакторов.
- **Экспорт в один вызов**: сборка под Windows/Linux/macOS (единый пакет `game.fpk`), Web (`wasm`) и Android (`apk`) прямо из MCP или визуального редактора.

## Пример игры, созданной с ИИ на Flopr

**[«До первого звонка» (FlaSy)](docs/showcase)** — сюжетное 2D пиксель-арт приключение, целиком собранное с помощью ИИ в Flopr: исследование ночной станции с `y_sort`-сортировкой глубины, динамическим 2D-светом, CRT-головоломками и диалогами, мини-игрой на дрезине и пошагово-уклонительными босс-встречами:

| Главное меню и ночной свет | Исследование станции и CRT-архив |
| --- | --- |
| ![Главное меню](docs/showcase/flasy_menu.png) | ![Архив голосов](docs/showcase/flasy_archive.png) |

| Поездка на дрезине (мини-игра) | Встреча с Проводником и уклонение |
| --- | --- |
| ![Перегон на дрезине](docs/showcase/flasy_handcar.png) | ![Боевая фаза](docs/showcase/flasy_encounter.png) |

## Основные возможности

- **2D-рендерер (`flopr_render`, `wgpu`)**: батчинг спрайтов, Y-сортировка, `Sprite2D.pivot` и `y_sort_offset`, режимы камеры `CameraAspectMode::{Expand, Fit, Cover}`, 9-slice спрайты, `clip_rect` scissor-клиппинг, параллакс-слои, аддитивные частицы, чанковый кэш `TileMap2D`, 2D-освещение (`PointLight2D` + лайтмапа), постобработка (bloom, виньетка, хроматическая аберрация, tint), кастомные `.wgsl` фрагментные шейдеры с параметрами на сущность, а также рендер TTF/OTF и растровых шрифтов с поддержкой кириллицы.
- **2D-физика и мир (`flopr_core`, `hecs`)**: spatial hash broadphase, повёрнутые OBB `Box` и `Circle` коллайдеры, односторонние платформы, триггеры, маски и слои столкновений, `restitution` (отскок) для динамики и статики, `mass` и `friction`, перенос игрока движущимися платформами, per-body CCD, DDA-рейкаст по тайлмапам, поиск пути `A*`, импорт карт из Tiled/LDtk JSON, аддитивные сцены, `persistent`-сущности и иерархические префабы.
- **Скриптинг на Rhai (`flopr_script`)**: колбэки `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy`; кэшируемый `import` модулей; `ExtraScripts` (несколько скриптов на одну сущность) с общим мультислотовым state; таймеры, твины, управление анимациями, запросы `A*`/`overlap`/`raycast`, управление окном/VSync/курсором/камерой, ввод с клавиатуры, мыши, мульти-геймпада и мультитача, сохранения в JSON/RON.
- **Система UI (`ui_pass` + `flopr_core`)**: адаптивное масштабирование через `ui_reference_size` и якоря (`anchor`), `Panel`, `Label` (перенос строк, выравнивание, печатная машинка `visible_chars`, `[color=...]` rich-text), `Image`, `Button`, `ProgressBar`, `Slider`, `Toggle`, `TextInput`, контейнеры `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin` и навигация фокусом с клавиатуры/геймпада.
- **Аудиосистема, процедурные SFX и музыка (`flopr_audio`, `flopr_sfx`, `flopr_music`, `rodio`)**: неблокирующий аудиопоток, воспроизведение WAV, OGG Vorbis, `.sfx.ron` и `.music.ron`, раздельные каналы громкости (Master / SFX / Music), плавный кроссфейд музыки, эмбиент-каналы, ограничение числа одновременных голосов SFX, стерео-панорамирование пространственных звуков, процедурный синтез SFX (`flopr_sfx`: 16 пресетов и DSP-эффекты) и процедурная бесшовно зацикленная стерео-музыка (`flopr_music`: 8 жанровых пресетов, step-секвенсор и драм-сетки).
- **Визуальный редактор, Pixel Art и HD 2D Art (`flopr_editor`, `flopr_pixel`, `flopr_art`, `egui`)**: менеджер проектов, опциональные анимации запуска и открытия проектов, иерархия с drag-and-drop, группами и сортировкой, гизмо Move/Rotate/Scale, редактор тайлов и заливка, инспектор сцены/сущностей/компонентов, редактор скриптов Rhai с подсветкой синтаксиса, live-профайлер, встроенный пиксель-арт редактор, встроенная SFX Studio, процедурный пиксель-арт (`flopr_pixel`), стилизованный HD 2D SDF/векторный арт (`flopr_art`), дифф-Undo/Redo, окно экспорта и настраиваемые экраны загрузки игры в `flopr_player` без искусственных задержек.
- **MCP-сервер и AI-скиллы (`flopr_mcp`)**: stdio JSON-RPC MCP-сервер и скиллы в [`skills/flopr-engine`](skills/flopr-engine/SKILL.md) и [`skills/flopr-engine-dev`](skills/flopr-engine-dev/SKILL.md).

## Архитектура workspace

| Крейт | Назначение |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS-мир (`hecs`), компоненты, 2D-физика, тайлмапы и A*, ввод, упаковщик `game.fpk` |
| [`crates/flopr_render`](crates/flopr_render) | 2D/UI-рендерер на `wgpu`, свет, постобработка, атлас шрифтов, чанки тайлмапов, оверлей загрузки |
| [`crates/flopr_script`](crates/flopr_script) | Хост Rhai, `SceneSnapshot`, загрузчик модулей и полный API скриптов |
| [`crates/flopr_audio`](crates/flopr_audio) | Асинхронный аудио-движок на `rodio` со стерео-панорамированием, кроссфейдом и воспроизведением `.sfx.ron`/`.music.ron` |
| [`crates/flopr_sfx`](crates/flopr_sfx) | Процедурный синтезатор SFX с 16 пресетами, осцилляторами, огибающими и DSP-эффектами |
| [`crates/flopr_music`](crates/flopr_music) | Процедурный композитор и синтезатор бесшовной стерео-музыки с 8 жанровыми пресетами, секвенсором и драм-сеткой |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Процедурный генератор пиксель-арта по палитрам, примитивам, дизерингу, selective outlines и спрайтшитам |
| [`crates/flopr_art`](crates/flopr_art) | Процедурный рендерер стилизованного HD 2D SDF/векторного арта с SSAA, шейдингом и анимацией |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Runtime движка, MCP-инструменты, экспортёр под Desktop / WASM / Android |
| [`crates/flopr_editor`](crates/flopr_editor) | Визуальный редактор на `egui`, Project Hub, редактор спрайтов и SFX Studio |
| [`crates/flopr_player`](crates/flopr_player) | Автономный раннер игры (десктопный exe и Android `NativeActivity` `cdylib`) |

## Быстрый старт

### Скачать готовую сборку (Windows)

Готовые исполняемые файлы для Windows x86_64 (`Flopr.exe`, `flopr_player.exe`, `flopr_mcp.exe` и пример `projects/demo_sandbox`) доступны на странице [GitHub Releases](https://github.com/MeowFlopr/FloprEngine/releases/latest).

### Системные требования

- **Готовый редактор и плеер (Windows)**: Windows 10/11 (x86_64), видеокарта с поддержкой Vulkan, DirectX 12 или OpenGL 3.3+, ~200 МБ ОЗУ, ~100 МБ на диске.
- **Сборка из исходников (Windows / Linux / macOS)**: Rust toolchain (`rustup` / `cargo`, edition 2024) и драйвер GPU с поддержкой Vulkan / DX12 / Metal / OpenGL.
- **Экспорт под Android (APK)**: цель Rust `aarch64-linux-android`, `cargo-ndk`, Android SDK + NDK, JDK 17 или 21 и Gradle 8.7+.

### Запуск из исходников

```bash
cargo run --release --bin flopr_editor
```

В репозитории есть тестовый проект [`projects/demo_sandbox`](projects/demo_sandbox) — его можно открыть в Project Hub или сразу запустить через плеер:

```bash
cargo run --release --bin flopr_player -- --project projects/demo_sandbox
```

### Прогон тестов

```bash
cargo test --workspace
```

### Сборка релизного бандла под Windows

```powershell
./scripts/build_release.ps1
```

Скрипт собирает `flopr_editor`, `flopr_player` и `flopr_mcp` и складывает готовый комплект в `dist/Flopr/`.

## Процесс разработки и объём кода

Flopr создавался в формате итеративной AI-assisted разработки на чистом Rust: движок разбит на 11 независимых крейтов поверх `wgpu`, `egui`, `hecs`, `rhai`, `rodio` и `winit`, а стабильность проверяется набором из **88 автотестов** (2D-физика и CCD, OBB-столкновения, поиск пути `A*`, Rhai-рантайм, headless-рендер на GPU, пространственный звук, процедурный синтез SFX и музыки, генератор пиксель-арта и HD 2D SDF-арта, экспорт под Android/WASM).

Текущий объём кодовой базы в `crates/`: **57 663 строки** в **75 исходных файлах** (`72` файла `.rs` — `57 504` строки и `3` WGSL-шейдера — `159` строк):

| Крейт | Файлов | Строк |
| --- | --- | --- |
| `flopr_editor` | 18 | 14 849 |
| `flopr_core` | 7 | 9 334 |
| `flopr_render` | 13 | 7 314 |
| `flopr_script` | 6 | 6 191 |
| `flopr_mcp` | 3 | 4 901 |
| `flopr_sfx` | 8 | 4 733 |
| `flopr_art` | 6 | 2 771 |
| `flopr_pixel` | 4 | 2 762 |
| `flopr_music` | 6 | 2 558 |
| `flopr_audio` | 1 | 1 155 |
| `flopr_player` | 3 | 1 095 |
| **Итого** | **75** | **57 663** |

## Документация

- [Туториал по созданию 2D-игр](docs/TUTORIAL.ru.md) ([English](docs/TUTORIAL.md))
- [Гайд по сборке под Android и мультитачу](docs/ANDROID.ru.md) ([English](docs/ANDROID.md))
- [Скилл для AI-агентов (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## Лицензия

MIT — подробнее в [LICENSE](LICENSE).
