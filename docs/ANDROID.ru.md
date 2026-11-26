# Гайд по сборке под Android и мультитачу

[English](ANDROID.md) | [Русский](ANDROID.ru.md)

На Android (`arm64-v8a`) плеер `flopr_player` собирается как нативная библиотека `cdylib` (`android_main` через `android-activity` + `winit` + `wgpu`) и загружает всю игру напрямую из `app/src/main/assets/game.fpk`.

## 1. Настройки Android в проекте

Откройте **Project -> Project Settings -> Android** в редакторе (или секцию `android` в `project.ron`):
- **Package ID**: идентификатор пакета (например `com.yourstudio.mygame`)
- **Version**: строка `version_name` (например `"1.0.0"`) и целое `version_code`
- **SDK**: `min_sdk` (по умолчанию `26`, Android 8.0+) и `target_sdk` (по умолчанию `35`)
- **Orientation**: `landscape`, `portrait` или `sensor`
- **Icon Path**: необязательный путь к PNG-иконке приложения (если не указан, генерируется иконка FloprEngine)

## 2. Мультитач и определение платформы в Rhai

На Android:
- Первое касание автоматически обновляет `mouse_x()`, `mouse_y()` и левую кнопку мыши — UI-кнопки и простое управление кликами работают сразу.
- Для полноценного мультитача (виртуальные стики, две зоны экрана, свайпы) используйте функции Rhai:
  - `touch_count() -> int`
  - `touches() -> [#{ id, x, y, world_x, world_y, start_x, start_y, dx, dy }]`
  - `touches_just_started() -> [...]`
  - `touches_just_ended() -> [...]`
  - `get_touch(id) -> map | ()`
  - `is_touch_down(id) -> bool`
  - `is_mobile() -> bool` (`true` на Android)
  - `platform() -> string` (`"android"`, `"windows"`, `"linux"`, `"macos"`, `"wasm"`)

Пример разделения экрана на зоны управления:

```rhai
fn on_update(dt) {
    if is_mobile() {
        let vw = viewport_width();
        let vx = 0.0;
        let jump = false;
        for t in touches() {
            if t.x < vw * 0.5 {
                if t.x - t.start_x > 16.0 { vx = 220.0; }
                else if t.x - t.start_x < -16.0 { vx = -220.0; }
            } else {
                jump = true;
            }
        }
    }
}
```

Сохранения через `save_user_data` / `load_user_data` (и `save_data` / `load_data` при запуске из `.fpk`) автоматически пишутся во внутренний приватный каталог приложения на устройстве (`internal_data_path`).

## 3. Подготовка окружения (делается один раз)

1. Добавьте цель Rust под ARM64 Android:
   ```bash
   rustup target add aarch64-linux-android
   ```
2. Установите `cargo-ndk`:
   ```bash
   cargo install cargo-ndk
   ```
3. Установите **Android Studio** (или Android SDK), а в **SDK Manager -> SDK Tools** установите:
   - **Android SDK Platform** (например Android 14/15/16)
   - **Android NDK (Side by side)**
4. Установите **JDK 17 или JDK 21** и **Gradle** (8.7+ / 9.x).

## 4. Экспорт и сборка APK

### Через редактор
1. Сохраните сцену (`Ctrl+S`).
2. Откройте **File -> Export Game...**
3. Выберите **Android (APK)**.
4. При установленных NDK и Gradle отметьте **Compile native lib & Debug APK automatically**.
5. Нажмите **Export Android Project**.

Экспортёр упакует `game.fpk`, сгенерирует Gradle-проект и соберёт `app/build/outputs/apk/debug/app-debug.apk`. Если NDK ещё не установлен, проект всё равно экспортируется полностью готовым для последующей сборки.

### Из командной строки

В экспортированной папке есть готовые скрипты:
- Windows PowerShell: `.\build_android.ps1`
- Linux / macOS: `./build_android.sh`

Установка собранного APK на телефон по USB:

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
```
