# Туториал по созданию 2D и 3D-игр в Flopr

[English](TUTORIAL.md) | [Русский](TUTORIAL.ru.md)

Flopr поддерживает разработку как **2D-игр** (`Mode2D` + `Ortho2D`), так и **3D-игр** (`Mode3D` + `Perspective3D`) с собственной 2D/3D-физикой на Rust, встроенными контроллерами персонажей и нарратива, процедурной генерацией 2D/3D-ассетов и скриптингом на Rhai.

## 1. Создание проекта

Запустите редактор (`cargo run --release --bin flopr_editor`), нажмите **New Project**, выберите шаблон (Empty, Top-Down или Platformer) либо откройте готовые примеры [`projects/demo_2d_lantern`](../projects/demo_2d_lantern) (2D-платформер в пиксель-арте) и [`projects/demo_3d_outpost`](../projects/demo_3d_outpost) (3D-мини-приключение).

Структура проекта:

```text
my_game/
  project.ron
  scenes/main.ron
  scripts/
  prefabs/
  assets/
    textures/
    audio/
```

В **Project -> Project Settings** задаются название игры, `start_scene`, частота симуляции (`60 Hz` или `120 Hz`), гравитация (`[0.0, -920.0]` для платформера, `[0.0, 0.0]` для top-down), размер окна, `VSync`, `ui_reference_size` (`[1280.0, 720.0]`) и привязки клавиш в `Input Map`.

## 2. Камера, спрайты и тайлмапы

1. **Камера**: В каждой игровой сцене должна быть активная сущность с компонентом `Camera` (`mode: Ortho2D`, `active: true`). Укажите `follow_target` (например `"Player"`), `follow_smooth`, а для пиксель-арта удобно задать `virtual_height` (например `360.0`), чтобы масштаб оставался одинаковым на любом разрешении.
2. **TileMap2D**: Создайте сущность с `TileMap2D`, выберите текстуру тайлсета и сетку, после чего рисуйте прямо во вьюпорте (**Paint tiles - T**). Если `solid_tiles` пустой при `solid: true`, твёрдыми считаются все поставленные тайлы; чтобы смешивать декор и стены на одном слое, укажите ID твёрдых тайлов в инспекторе.
3. **Спрайты и анимации**: В `Sprite2D` включите `pixel_art: true` для чётких пикселей, задайте `layer` (или `y_sort: true` для сортировки глубины по Y в top-down играх). Для покадровой анимации используйте `SpriteAnimation`, а для ключевых кадров и плавного кроссфейда — `AnimationPlayer`.

## 3. Настройка 2D-физики

Движущемуся физическому телу нужны:
- `Transform`
- `Velocity`
- `Collider2D` (`Box` с `half_extents` или `Circle` с `radius`)
- `RigidBody2D` (`gravity_scale: 1.0` для платформера, `0.0` для top-down; ставьте `drag: 0.0`, если скрипт каждый кадр напрямую перезаписывает `set_velocity`)

Для монеток, чекпоинтов и зон урона включайте `is_trigger: true` на `Collider2D`. Для быстрых пуль включайте `ccd: true`.

## 4. Скриптинг на Rhai

Прикрепите компонент `Script` со ссылкой на `scripts/player.rhai`. В Rhai для координат, скоростей, таймеров и цветов обязательно используйте числа с точкой (`0.0`, `220.0`, `1.0`).

```rhai
fn on_start() {
    set_state("hp", 100);
}

fn on_update(dt) {
    let speed = get_param_or("speed", 220.0);
    let vx = 0.0;
    if is_action_down("move_left") { vx -= speed; }
    if is_action_down("move_right") { vx += speed; }

    let vy = get_vel_y();
    if is_action_just_pressed("jump") && is_grounded() {
        vy = 420.0;
        play_sfx("assets/audio/jump.wav", 0.8);
    }
    set_velocity(vx, vy);

    if is_action_down("move_left") { set_flip_x(true); }
    if is_action_down("move_right") { set_flip_x(false); }
}

fn on_trigger_enter(other) {
    if other.tag == "coin" {
        despawn_by_id(other.id);
        let score = get_global_or("score", 0) + 1;
        set_global("score", score);
        set_ui_text("ScoreLabel", "SCORE: " + score);
    }
}
```

Общие функции можно выносить в `scripts/utils.rhai` и подключать через:

```rhai
import "scripts/utils" as utils;
```

## 5. Свет, шейдеры и UI

- **Свет и постобработка**: Нажмите кнопку **Scene** сверху инспектора в редакторе, чтобы задать `light2d_ambient` (затемнение сцены) и эффекты постобработки (bloom, виньетка, хроматическая аберрация, tint). К факелам, пулям и персонажу прикрепляйте `PointLight2D`.
- **Кастомные шейдеры**: Укажите путь к `.wgsl` фрагментному шейдеру в `Sprite2D.shader` и передавайте параметры через `shader_params` или функцию `set_entity_shader_params(id, x, y, z, w)`.
- **HUD и меню**: Размещайте `Panel`, `Label`, `Button`, `ProgressBar`, `Slider`, `Toggle`, `TextInput` через якоря `anchor` или контейнеры (`HBox`, `VBox`, `GridContainer`, `ScrollContainer`). Нажатия кнопок удобно обрабатывать в `on_event(name, data)` или через `is_ui_button_clicked("play_btn")`.

## 6. Сохранение прогресса

Чтобы сохранения корректно работали и в редакторе, и в упакованном `game.fpk`, и на Android:

```rhai
save_user_data("slot1", #{ level: 2, coins: 15 });
let data = load_user_data("slot1");
if data != () {
    log("Загружен уровень: " + data["level"]);
}
```

## 7. 3D-сцены, встроенные контроллеры и нарратив

- **Режим 3D**: переключите сцену в `Mode3D` (`set_view_mode("3d")`), добавьте активную камеру `Camera` (`mode: Perspective3D`), настройте `Environment3D` (пресет неба, облака, туман, тонмаппинг) и при необходимости `Terrain3D`, а модели `.glb` сгенерируйте через `generate_model3d` (`.model3d.rhai` DSL или SDF/hard-surface спецификации) с `Material3D`, `Light3D`, `Collider3D`, `RigidBody3D` и `Animator3D`. Подробнее в [архитектуре 3D-подсистемы](3D_ARCHITECTURE.md).
- **Встроенные контроллеры и нарратив**: используйте `PlatformerController2D`, `TopDownController2D` или `ThirdPersonController3D` для готового управления с coyote time, jump buffer и переключением анимаций, а также `Interactable`, ветвящиеся диалоги `Dialogue` и `QuestTracker`.

## 8. Экспорт игры

В редакторе откройте **File -> Export Game...**:
- **Native Desktop**: копирует `flopr_player` и ресурсы (с галочкой `Pack project into single game.fpk bundle` вся игра упаковывается в один архив `game.fpk`).
- **Web (WASM Bundle)**: создаёт `game.fpk`, `index.html`, `wasm_loader.js` и инструкцию для сборки через `wasm-bindgen`.
- **Android (APK)**: пакует `game.fpk`, генерирует готовый Gradle-проект и при наличии NDK и Gradle сразу собирает `app-debug.apk`. Подробнее в [гайде по Android](ANDROID.ru.md).

## 9. Работа через AI-агента (MCP)

Запустите `flopr_mcp` как MCP-сервер по stdio и подключите скилл [`skills/flopr-engine`](../skills/flopr-engine/SKILL.md). Агент сможет вызывать `get_engine_api`, рисовать спрайты, собирать сцены, тестировать управление и физику по скриншотам и экспортировать готовые билды.
