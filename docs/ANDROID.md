# Android Export & Touch Controls Guide

[English](ANDROID.md) | [Русский](ANDROID.ru.md)

FloprEngine runs on Android (`arm64-v8a`) via `flopr_player` compiled as a native `cdylib` (`android_main` / `android-activity` + `winit` + `wgpu`), loading all assets and scripts directly from `app/src/main/assets/game.fpk`.

## 1. Configure Android Settings

In the Editor, open **Project -> Project Settings -> Android** (stored under `android` in `project.ron`):
- **Package ID**: Reverse-domain identifier (for example `com.yourstudio.mygame`)
- **Version**: `version_name` (e.g. `"1.0.0"`) and integer `version_code`
- **SDK**: `min_sdk` (default `26`, Android 8.0+) and `target_sdk` (default `35`)
- **Orientation**: `landscape`, `portrait`, or `sensor`
- **Icon Path**: Optional relative path to a PNG launcher icon (a default FloprEngine icon is generated if omitted)

## 2. Multi-Touch & Platform API in Rhai

On Android:
- Touch #1 automatically updates `mouse_x()`, `mouse_y()`, and `"left"` mouse button state, so simple UI buttons and tap controls work out of the box.
- For multi-touch (virtual joysticks, dual-thumb controls, gestures), use the dedicated Rhai touch API:
  - `touch_count() -> int`
  - `touches() -> [#{ id, x, y, world_x, world_y, start_x, start_y, dx, dy }]`
  - `touches_just_started() -> [...]`
  - `touches_just_ended() -> [...]`
  - `get_touch(id) -> map | ()`
  - `is_touch_down(id) -> bool`
  - `is_mobile() -> bool` (`true` on Android)
  - `platform() -> string` (returns `"android"`, `"windows"`, `"linux"`, `"macos"`, or `"wasm"`)

Example dual-zone touch control:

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

User saves written with `save_user_data` or `save_data` (when running from `game.fpk`) automatically use Android's private internal app directory (`internal_data_path`).

## 3. Build Prerequisites (One-Time Setup)

1. Install the Rust Android target:
   ```bash
   rustup target add aarch64-linux-android
   ```
2. Install `cargo-ndk`:
   ```bash
   cargo install cargo-ndk
   ```
3. Install **Android Studio** (or Android command-line tools) with:
   - **Android SDK Platform** (e.g. Android 14/15/16)
   - **Android NDK (Side by side)** (in SDK Manager -> SDK Tools -> NDK)
4. Install **JDK 17 or JDK 21** and **Gradle** (8.7+ / 9.x).

## 4. Exporting and Building the APK

### From the Editor UI
1. Save your scene (`Ctrl+S`).
2. Open **File -> Export Game...**
3. Select **Android (APK)**.
4. Check **Compile native lib & Debug APK automatically** (or uncheck to generate only the Gradle project + `game.fpk`).
5. Click **Export Android Project**.

If NDK and Gradle are detected, `flopr_mcp` / `flopr_editor` automatically compiles `libflopr_player.so` (`arm64-v8a`) and runs `gradle assembleDebug`, producing `app/build/outputs/apk/debug/app-debug.apk`.

### From the Generated Folder (CLI)

Inside any exported Android folder:
- Windows PowerShell: `.\build_android.ps1`
- Linux / macOS: `./build_android.sh`

Install directly onto a connected phone with USB debugging enabled:

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
```
