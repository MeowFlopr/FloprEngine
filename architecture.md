# Архитектура проекта

## Стек и окружение
- Язык: Rust `edition = "2024"`, `resolver = "2"`, целевая платформа: Windows PC (плюс WASM/Android экспорт).
- Графика и математика: `wgpu 30`, `glam 0.34`, `hecs 0.11`, `egui 0.37`, `winit 0.30`, `rhai 1.27`, `rodio 0.22`, `ron 0.12`, `image 0.25`.

## Структурная схема
- `flopr_core` + `flopr_physics3d` -> `flopr_render`, `flopr_script`, `flopr_audio` -> `flopr_editor`, `flopr_mcp`, `flopr_player`.
- Генераторы (`flopr_sfx`, `flopr_music`, `flopr_pixel`, `flopr_art`, `flopr_mesh`) подключаются в `flopr_mcp` и `flopr_editor`.

## Модули и границы ответственности
- `crates/flopr_core`: ECS, компоненты 2D/3D, сцены, `.fpk`, glTF 2.0 парсер, встроенные контроллеры движения (`controllers/`), система интерактива, диалогов и квестов (`narrative/`), процедурный 3D-ландшафт с `flatten_zones` (`scene3d/terrain3d.rs`), кинематографичный `ScreenOverlayState` + `CutscenePlayer` (`cinematics.rs`), 2D/3D пространственные хелперы (`scene3d/spatial3d.rs`), 2D-физика и мост к 3D-физике (`scene3d/physics3d_bridge.rs`).
- `crates/flopr_physics3d`: чистая 3D-физика на Rust + `glam` (BVH, GJK/EPA, солвер, CCD, `CharacterController3D`, без сторонних физ-крейтов).
- `crates/flopr_mesh`: процедурная генерация 3D-моделей из `.model3d.ron` в `.glb` (SDF/Lathe/Extrude/Loft, 256px паттерны, `Triplanar`/`FrontPlanar`/`TopPlanar` UV, встраивание внешних PNG-декалей через `texture_path`, анимационные пресеты и `anchor_to_ground`).
- `crates/flopr_render`: 2D-рендер и изолированный `render3d/` (GPU instancing непрозрачных мешей, PBR + процедурные 256px материалы в `procedural_materials.rs`, toon/cel квантование, Fresnel rim, CSM-тени, GTAO, Sky/IBL с облаками и дымкой, HDR bloom/tonemap, бесконечная 3D-сетка), UI-проход с градиентами, `chamfer`-углами, `ui_scale` и `screen_overlay`.
- `crates/flopr_editor`: IDE в теме Material 3 Expressive (`theme.rs`, `icon.rs`, `hub.rs`, `ai_activity.rs`), 2D и `editor3d/` (вьюпорт, гизмо, пикинг, 3D-инспектор с «Fit to Mesh» и «Snap to Surface»).
- `crates/flopr_script`: Rhai API (`api.rs`, `api3d.rs`, `api_cinematics.rs`, `api_gameplay.rs`).
- `crates/flopr_mcp`: MCP-инструменты, композитные билдеры сцен/UI (`composite.rs`), автоматический playtest-верификатор (`playtest.rs`), геймплейные/нарративные схемы (`gameplay.rs`), превью 3D-моделей (`preview3d.rs`), симуляция ввода (`sim_seq.rs`), система Анти-ИИ-Слоп (`anti_slop.rs`) и пространственный аудит/скаттер (`spatial.rs`).
- `crates/flopr_audio`: 2D и 3D пространственный звук.

## Архитектурные инварианты (Не нарушать)
- 1. Жесткий лимит размера новых файлов: 300-900 строк (абсолютный потолок 1500 строк).
- 2. Запрет на комментарии в коде и эмодзи (`no-comments-no-emoji`).
- 3. Все цвета в данных хранятся в sRGB; конвертация в linear выполняется один раз перед загрузкой на GPU; `egui` использует `unorm_view`; 3D рисуется в `Rgba16Float` HDR -> tonemap -> `Rgba8UnormSrgb`.
- 4. Полная обратная совместимость RON-схем через `#[serde(default)]` и сохранение всех 2D-тестов.
- 5. Строгая изоляция пространств 2D и 3D: в `Mode3D` не рендерятся пиксельные `Sprite2D`/`TileMap2D`/`ParticleEmitter2D`.
- 6. Вся 3D-физика пишется самостоятельно в `flopr_physics3d` без внешних физ-крейтов.
