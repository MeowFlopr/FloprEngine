# FloprEngine

[English](README.md) | [Русский](README.ru.md)

Лёгкий 2D игровой движок на Rust с визуальным редактором, автономным плеером, процедурным генератором пиксель-арта, скриптингом на Rhai, экспортом под Desktop / Web / Android и встроенным MCP-сервером для AI-агентов.

> [!WARNING]
> **Только 2D (статус 3D):** Над 3D-частью движка работа вообще не велась. Переключатель 3D-режима и базовые заготовки существуют исключительно для галочки, и полноценную 3D-игру на них сейчас сделать нельзя. FloprEngine на текущем этапе — это **движок для 2D-игр**.

## Основные возможности

- **2D-рендерер (`flopr_render`, `wgpu`)**: батчинг спрайтов, Y-сортировка, 9-slice спрайты, `clip_rect` scissor-клиппинг, параллакс-слои, аддитивные частицы, чанковый кэш `TileMap2D`, 2D-освещение (`PointLight2D` + лайтмапа), постобработка (bloom, виньетка, хроматическая аберрация, tint), кастомные `.wgsl` фрагментные шейдеры с параметрами на сущность, а также рендер TTF/OTF и растровых шрифтов с поддержкой кириллицы.
- **2D-физика и мир (`flopr_core`, `hecs`)**: spatial hash broadphase, повёрнутые OBB `Box` и `Circle` коллайдеры, односторонние платформы, триггеры, маски и слои столкновений, `restitution` (отскок) для динамики и статики, `mass` и `friction`, перенос игрока движущимися платформами, per-body CCD, DDA-рейкаст по тайлмапам, поиск пути `A*`, импорт карт из Tiled/LDtk JSON, аддитивные сцены, `persistent`-сущности и иерархические префабы.
- **Скриптинг на Rhai (`flopr_script`)**: колбэки `on_start`, `on_update`, `on_collision_*`, `on_trigger_*`, `on_event`, `on_destroy`; кэшируемый `import` модулей; `ExtraScripts` (несколько скриптов на одну сущность) с общим мультислотовым state; таймеры, твины, управление анимациями, запросы `A*`/`overlap`/`raycast`, управление окном/VSync/курсором/камерой, ввод с клавиатуры, мыши, мульти-геймпада и мультитача, сохранения в JSON/RON.
- **Система UI (`ui_pass` + `flopr_core`)**: адаптивное масштабирование через `ui_reference_size` и якоря (`anchor`), `Panel`, `Label` (перенос строк, выравнивание, печатная машинка `visible_chars`, `[color=...]` rich-text), `Image`, `Button`, `ProgressBar`, `Slider`, `Toggle`, `TextInput`, контейнеры `HBox`, `VBox`, `GridContainer`, `ScrollContainer`, `Margin` и навигация фокусом с клавиатуры/геймпада.
- **Аудиосистема (`flopr_audio`, `rodio`)**: неблокирующий аудиопоток, воспроизведение WAV и OGG Vorbis, раздельные каналы громкости (Master / SFX / Music), плавный кроссфейд музыки, эмбиент-каналы, ограничение числа одновременных голосов SFX и стерео-панорамирование пространственных звуков.
- **Визуальный редактор и Sprite Editor (`flopr_editor`, `flopr_pixel`, `egui`)**: менеджер проектов, иерархия с drag-and-drop и группами, гизмо Move/Rotate/Scale, редактор тайлов и заливка, инспектор сцены/сущностей/компонентов, редактор скриптов Rhai с подсветкой синтаксиса, live-профайлер, встроенный пиксель-арт редактор, дифф-Undo/Redo и окно экспорта.
- **MCP-сервер и AI-скилл (`flopr_mcp`)**: stdio JSON-RPC MCP-сервер, позволяющий AI-агентам собирать сцены, проверять скриншоты, симулировать ввод (клавиатура, мышь, мультитач), шагать симуляцию, читать логи, рисовать пиксель-арт и экспортировать сборки. Готовый скилл находится в [`skills/flopr-engine`](skills/flopr-engine/SKILL.md).

## Архитектура workspace

| Крейт | Назначение |
| --- | --- |
| [`crates/flopr_core`](crates/flopr_core) | ECS-мир (`hecs`), компоненты, 2D-физика, тайлмапы и A*, ввод, упаковщик `game.fpk` |
| [`crates/flopr_render`](crates/flopr_render) | 2D/UI-рендерер на `wgpu`, свет, постобработка, атлас шрифтов, чанки тайлмапов |
| [`crates/flopr_script`](crates/flopr_script) | Хост Rhai, `SceneSnapshot`, загрузчик модулей и полный API скриптов |
| [`crates/flopr_audio`](crates/flopr_audio) | Асинхронный аудио-движок на `rodio` со стерео-панорамированием и кроссфейдом |
| [`crates/flopr_pixel`](crates/flopr_pixel) | Процедурный генератор пиксель-арта по палитрам, примитивам и спрайтшитам |
| [`crates/flopr_mcp`](crates/flopr_mcp) | Runtime движка, MCP-инструменты, экспортёр под Desktop / WASM / Android |
| [`crates/flopr_editor`](crates/flopr_editor) | Визуальный редактор на `egui`, Project Hub и встроенный редактор спрайтов |
| [`crates/flopr_player`](crates/flopr_player) | Автономный раннер игры (десктопный exe и Android `NativeActivity` `cdylib`) |

## Быстрый старт

### Требования

- Установленный Rust toolchain (`rustup` / `cargo`, edition 2024)
- Десктопный GPU с поддержкой Vulkan, DX12, Metal или OpenGL

### Запуск редактора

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

Скрипт собирает `flopr_editor`, `flopr_player` и `flopr_mcp` и складывает готовый комплект в `dist/FloprEngine/`.

## Документация

- [Туториал по созданию 2D-игр](docs/TUTORIAL.ru.md) ([English](docs/TUTORIAL.md))
- [Гайд по сборке под Android и мультитач-управлению](docs/ANDROID.ru.md) ([English](docs/ANDROID.md))
- [Скилл для AI-агентов (`skills/flopr-engine`)](skills/flopr-engine/SKILL.md)

## Лицензия

MIT — подробнее в [LICENSE](LICENSE).
