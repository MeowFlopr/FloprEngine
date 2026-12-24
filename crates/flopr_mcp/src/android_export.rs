use flopr_core::{AndroidConfig, AssetPack, ProjectConfig};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub struct AndroidExportOptions {
    pub package_id: Option<String>,
    pub orientation: Option<String>,
    pub build_apk: bool,
    pub rebuild_native: bool,
}

pub fn export_android_project(
    root: &Path,
    out_dir: &Path,
    project_config: Option<&ProjectConfig>,
    opts: &AndroidExportOptions,
) -> Result<Value, String> {
    let default_android = AndroidConfig::default();
    let base_android = project_config
        .map(|c| &c.android)
        .unwrap_or(&default_android);
    let game_title = project_config
        .map(|c| c.name.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("FloprGame");
    let raw_pkg = opts
        .package_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&base_android.package_id);
    let package_id = sanitize_package_id(raw_pkg);
    let raw_orient = opts
        .orientation
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&base_android.orientation);
    let manifest_orientation = map_manifest_orientation(raw_orient);
    let min_sdk = base_android.min_sdk.max(21);
    let target_sdk = base_android.target_sdk.max(min_sdk);
    let version_code = base_android.version_code.max(1);
    let version_name = if base_android.version_name.trim().is_empty() {
        "1.0.0"
    } else {
        base_android.version_name.trim()
    };

    let assets_dir = out_dir.join("app/src/main/assets");
    let res_values_dir = out_dir.join("app/src/main/res/values");
    let res_mipmap_dir = out_dir.join("app/src/main/res/mipmap-xxxhdpi");
    let jni_dir = out_dir.join("app/src/main/jniLibs/arm64-v8a");
    fs::create_dir_all(&assets_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&res_values_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&res_mipmap_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&jni_dir).map_err(|e| e.to_string())?;

    let pack_path = assets_dir.join("game.fpk");
    let (files_packed, pack_bytes) =
        AssetPack::pack_project_dir(root, &pack_path).map_err(|e| e.to_string())?;

    let icon_dst = res_mipmap_dir.join("ic_launcher.png");
    let custom_icon = base_android
        .icon_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            project_config
                .and_then(|c| c.icon_path.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .map(|rel| {
            let p = PathBuf::from(rel);
            if p.is_absolute() { p } else { root.join(p) }
        })
        .filter(|p| p.is_file());
    if let Some(src_icon) = custom_icon {
        if let Ok(img) = image::open(&src_icon) {
            img.save_with_format(&icon_dst, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
        } else {
            fs::copy(&src_icon, &icon_dst).map_err(|e| e.to_string())?;
        }
    } else {
        write_default_launcher_icon(&icon_dst)?;
    }

    let sdk_dir = detect_android_sdk();
    let ndk_dir = sdk_dir.as_deref().and_then(detect_android_ndk);
    let java_home = detect_valid_java_home();
    let gradle_major = detect_gradle_major_version(java_home.as_deref());
    let agp_version = if gradle_major.is_some_and(|v| v >= 9) {
        "9.1.0"
    } else {
        "8.7.3"
    };

    fs::write(
        out_dir.join("settings.gradle"),
        format!(
            "pluginManagement {{\n    repositories {{\n        google()\n        mavenCentral()\n        gradlePluginPortal()\n    }}\n}}\ndependencyResolutionManagement {{\n    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)\n    repositories {{\n        google()\n        mavenCentral()\n    }}\n}}\nrootProject.name = \"{}\"\ninclude(\":app\")\n",
            escape_gradle_string(game_title)
        ),
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        out_dir.join("build.gradle"),
        format!("plugins {{\n    id 'com.android.application' version '{agp_version}' apply false\n}}\n"),
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        out_dir.join("gradle.properties"),
        "org.gradle.jvmargs=-Xmx2048m -Dfile.encoding=UTF-8\nandroid.useAndroidX=false\n",
    )
    .map_err(|e| e.to_string())?;

    if let Some(sdk) = &sdk_dir {
        let escaped_sdk = sdk.display().to_string().replace('\\', "\\\\");
        fs::write(
            out_dir.join("local.properties"),
            format!("sdk.dir={escaped_sdk}\n"),
        )
        .map_err(|e| e.to_string())?;
    }

    fs::write(
        out_dir.join("app/build.gradle"),
        format!(
            "plugins {{\n    id 'com.android.application'\n}}\nandroid {{\n    namespace '{package_id}'\n    compileSdk {target_sdk}\n    defaultConfig {{\n        applicationId '{package_id}'\n        minSdk {min_sdk}\n        targetSdk {target_sdk}\n        versionCode {version_code}\n        versionName '{}'\n        ndk {{\n            abiFilters 'arm64-v8a'\n        }}\n    }}\n    buildTypes {{\n        release {{\n            minifyEnabled false\n        }}\n    }}\n    androidResources {{\n        noCompress += ['fpk']\n    }}\n    packaging {{\n        jniLibs {{\n            useLegacyPackaging = true\n        }}\n    }}\n}}\n",
            escape_gradle_string(version_name)
        ),
    )
    .map_err(|e| e.to_string())?;

    let manifest_path = out_dir.join("app/src/main/AndroidManifest.xml");
    fs::write(
        &manifest_path,
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    <uses-feature android:name=\"android.hardware.vulkan.level\" android:required=\"false\" />\n    <uses-feature android:glEsVersion=\"0x00030000\" android:required=\"false\" />\n    <application\n        android:label=\"@string/app_name\"\n        android:icon=\"@mipmap/ic_launcher\"\n        android:hasCode=\"false\"\n        android:theme=\"@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen\">\n        <activity\n            android:name=\"android.app.NativeActivity\"\n            android:exported=\"true\"\n            android:screenOrientation=\"{manifest_orientation}\"\n            android:configChanges=\"orientation|keyboardHidden|keyboard|screenSize|screenLayout|smallestScreenSize|uiMode\">\n            <meta-data\n                android:name=\"android.app.lib_name\"\n                android:value=\"flopr_player\" />\n            <intent-filter>\n                <action android:name=\"android.intent.action.MAIN\" />\n                <category android:name=\"android.intent.category.LAUNCHER\" />\n            </intent-filter>\n        </activity>\n    </application>\n</manifest>\n"
        ),
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        res_values_dir.join("strings.xml"),
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <string name=\"app_name\">{}</string>\n</resources>\n",
            escape_xml(game_title)
        ),
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        out_dir.join("build_android.ps1"),
        "$ErrorActionPreference = 'Stop'\nif ([string]::IsNullOrWhiteSpace($env:ANDROID_HOME) -and $env:LOCALAPPDATA -and (Test-Path \"$env:LOCALAPPDATA\\Android\\Sdk\")) {\n    $env:ANDROID_HOME = \"$env:LOCALAPPDATA\\Android\\Sdk\"\n    $env:ANDROID_SDK_ROOT = $env:ANDROID_HOME\n}\nif ($env:LOCALAPPDATA -and (Test-Path \"$env:LOCALAPPDATA\\Android\\Sdk\\ndk\")) {\n    $ndk = Get-ChildItem \"$env:LOCALAPPDATA\\Android\\Sdk\\ndk\" -Directory | Sort-Object Name -Descending | Select-Object -First 1\n    if ($ndk) { $env:ANDROID_NDK_HOME = $ndk.FullName }\n}\nif ([string]::IsNullOrWhiteSpace($env:JAVA_HOME) -or !(Test-Path $env:JAVA_HOME)) {\n    $jdk = Get-ChildItem 'C:\\Program Files\\Java' -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^jdk-(17|21|22|23)' } | Sort-Object Name -Descending | Select-Object -First 1\n    if ($jdk) { $env:JAVA_HOME = $jdk.FullName }\n}\nWrite-Host 'Building libflopr_player.so for arm64-v8a...'\ncargo ndk -t arm64-v8a -P 26 -o app/src/main/jniLibs build -p flopr_player --lib --release\nWrite-Host 'Building Debug APK...'\ngradle assembleDebug\nWrite-Host 'APK output: app\\build\\outputs\\apk\\debug\\app-debug.apk'\n",
    )
    .map_err(|e| e.to_string())?;

    fs::write(
        out_dir.join("build_android.sh"),
        "#!/usr/bin/env bash\nset -euo pipefail\ncargo ndk -t arm64-v8a -P 26 -o app/src/main/jniLibs build -p flopr_player --lib --release\ngradle assembleDebug\necho \"APK: app/build/outputs/apk/debug/app-debug.apk\"\n",
    )
    .map_err(|e| e.to_string())?;

    let workspace_root = find_workspace_root();
    let dst_so = jni_dir.join("libflopr_player.so");
    if !dst_so.is_file() {
        if let Some(prebuilt_so) = find_prebuilt_android_so(workspace_root.as_deref()) {
            let _ = fs::copy(prebuilt_so, &dst_so);
        }
    }

    let mut missing_tools: Vec<String> = Vec::new();
    let mut build_notes: Vec<String> = Vec::new();
    let has_cargo_ndk = command_succeeds("cargo", &["ndk", "--version"], None, None);
    let has_gradle = command_succeeds("gradle", &["--version"], java_home.as_deref(), None);

    if sdk_dir.is_none() {
        missing_tools.push(String::from("Android SDK"));
    }
    if ndk_dir.is_none() {
        missing_tools.push(String::from("Android NDK"));
    }
    if !has_cargo_ndk {
        missing_tools.push(String::from("cargo-ndk"));
    }
    if !has_gradle {
        missing_tools.push(String::from("gradle / valid JDK"));
    }

    let mut native_lib_bundled = dst_so.is_file();
    let mut apk_built = false;
    let mut apk_file: Option<String> = None;

    if opts.build_apk {
        if (!native_lib_bundled || opts.rebuild_native)
            && let (Some(ws), Some(ndk)) = (&workspace_root, &ndk_dir)
            && has_cargo_ndk
        {
            let jni_root = out_dir.join("app/src/main/jniLibs");
            let ndk_platform = min_sdk.max(26).to_string();
            let mut cmd = crate::hidden_command("cargo");
            cmd.current_dir(ws)
                .env("ANDROID_NDK_HOME", ndk)
                .args([
                    "ndk",
                    "-t",
                    "arm64-v8a",
                    "-P",
                    &ndk_platform,
                    "-o",
                    &jni_root.display().to_string(),
                    "build",
                    "-p",
                    "flopr_player",
                    "--lib",
                    "--release",
                ]);
            match cmd.output() {
                Ok(out) if out.status.success() => {
                    native_lib_bundled = dst_so.is_file();
                    build_notes.push(String::from("Built libflopr_player.so (arm64-v8a)"));
                }
                Ok(out) => {
                    build_notes.push(format!(
                        "cargo ndk failed: {}",
                        summarize_tool_error(&out.stderr, &out.stdout)
                    ));
                }
                Err(e) => {
                    build_notes.push(format!("cargo ndk spawn error: {e}"));
                }
            }
        }

        if native_lib_bundled && sdk_dir.is_some() && has_gradle {
            let mut cmd = crate::hidden_command("gradle");
            cmd.current_dir(out_dir).arg("assembleDebug");
            if let Some(sdk) = &sdk_dir {
                cmd.env("ANDROID_HOME", sdk);
                cmd.env("ANDROID_SDK_ROOT", sdk);
            }
            if let Some(jh) = &java_home {
                cmd.env("JAVA_HOME", jh);
            }
            match cmd.output() {
                Ok(out) if out.status.success() => {
                    let debug_apk = out_dir.join("app/build/outputs/apk/debug/app-debug.apk");
                    if debug_apk.is_file() {
                        apk_built = true;
                        apk_file = Some(debug_apk.display().to_string());
                        build_notes.push(String::from("Built app-debug.apk"));
                    }
                }
                Ok(out) => {
                    build_notes.push(format!(
                        "gradle assembleDebug failed: {}",
                        summarize_tool_error(&out.stderr, &out.stdout)
                    ));
                }
                Err(e) => {
                    build_notes.push(format!("gradle spawn error: {e}"));
                }
            }
        } else if !native_lib_bundled {
            build_notes.push(String::from(
                "Skipped APK build: libflopr_player.so unavailable (install Android NDK to compile)",
            ));
        }
    }

    let readme_path = out_dir.join("README_ANDROID.txt");
    let readme = format!(
        "Flopr Android Export ({game_title})\nPackage ID: {package_id}\nOrientation: {manifest_orientation}\n\n1. Install Android SDK + Android NDK (via Android Studio SDK Manager -> SDK Tools -> NDK).\n2. Add Rust target: rustup target add aarch64-linux-android\n3. Install cargo-ndk: cargo install cargo-ndk\n4. Compile player library from the engine workspace:\n   cargo ndk -t arm64-v8a -P 26 -o \"{}\" build -p flopr_player --lib --release\n5. Build APK inside this folder:\n   gradle assembleDebug\n6. Install on phone over USB:\n   adb install -r app/build/outputs/apk/debug/app-debug.apk\n",
        out_dir.join("app/src/main/jniLibs").display()
    );
    fs::write(&readme_path, readme).map_err(|e| e.to_string())?;

    let build_status = if build_notes.is_empty() {
        String::from("Generated Android Gradle project + game.fpk assets")
    } else {
        build_notes.join("; ")
    };

    Ok(json!({
        "target": "android",
        "exported_dir": out_dir.display().to_string(),
        "package_id": package_id,
        "orientation": manifest_orientation,
        "files_copied": files_packed,
        "packed": true,
        "pack_file": pack_path.display().to_string(),
        "pack_bytes": pack_bytes,
        "manifest_file": manifest_path.display().to_string(),
        "readme_file": readme_path.display().to_string(),
        "native_lib_bundled": native_lib_bundled,
        "apk_built": apk_built,
        "apk_file": apk_file,
        "sdk_detected": sdk_dir.as_ref().map(|p| p.display().to_string()),
        "ndk_detected": ndk_dir.as_ref().map(|p| p.display().to_string()),
        "java_home_detected": java_home.as_ref().map(|p| p.display().to_string()),
        "missing_tools": missing_tools,
        "build_status": build_status,
        "player_bundled": native_lib_bundled
    }))
}

fn write_default_launcher_icon(dst: &Path) -> Result<(), String> {
    const ICON_BYTES: &[u8] = include_bytes!("../../../assets/brand/flopr_logo_512.png");
    fs::write(dst, ICON_BYTES).map_err(|e| e.to_string())
}

fn sanitize_package_id(raw: &str) -> String {
    let mut parts: Vec<String> = raw
        .split('.')
        .map(|seg| {
            let mut clean: String = seg
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if clean.is_empty() {
                return String::new();
            }
            if !clean.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                clean.insert(0, 'a');
            }
            clean
        })
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        parts = vec![
            String::from("com"),
            String::from("flopr"),
            parts.pop().unwrap_or_else(|| String::from("game")),
        ];
    }
    parts.join(".")
}

fn map_manifest_orientation(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "portrait" | "sensorportrait" => "sensorPortrait",
        "sensor" | "fullsensor" | "auto" => "fullSensor",
        _ => "sensorLandscape",
    }
}

fn escape_gradle_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\'', "\\'")
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn detect_android_sdk() -> Option<PathBuf> {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(val) = std::env::var_os(var) {
            let p = PathBuf::from(val);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("Android/Sdk");
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        for rel in ["Android/Sdk", "Library/Android/sdk"] {
            let p = PathBuf::from(&home).join(rel);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

fn detect_android_ndk(sdk_dir: &Path) -> Option<PathBuf> {
    for var in ["ANDROID_NDK_HOME", "NDK_HOME"] {
        if let Some(val) = std::env::var_os(var) {
            let p = PathBuf::from(val);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    let ndk_root = sdk_dir.join("ndk");
    if ndk_root.is_dir()
        && let Ok(rd) = fs::read_dir(&ndk_root)
    {
        let mut versions: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest);
        }
    }
    let legacy = sdk_dir.join("ndk-bundle");
    legacy.is_dir().then_some(legacy)
}

fn detect_valid_java_home() -> Option<PathBuf> {
    if let Some(val) = std::env::var_os("JAVA_HOME") {
        let p = PathBuf::from(val);
        if p.join("bin/java").is_file() || p.join("bin/java.exe").is_file() {
            return Some(p);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for root in [
        PathBuf::from("C:/Program Files/Java"),
        PathBuf::from("C:/Program Files/Eclipse Adoptium"),
        PathBuf::from("/usr/lib/jvm"),
    ] {
        if root.is_dir()
            && let Ok(rd) = fs::read_dir(&root)
        {
            for entry in rd.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if p.is_dir()
                    && (name.contains("jdk-21") || name.contains("jdk-17") || name.contains("jdk-22"))
                    && (p.join("bin/java.exe").is_file() || p.join("bin/java").is_file())
                {
                    candidates.push(p);
                }
            }
        }
    }
    candidates.push(PathBuf::from("C:/Program Files/Android/Android Studio/jbr"));
    candidates.into_iter().find(|p| {
        p.join("bin/java.exe").is_file() || p.join("bin/java").is_file()
    })
}

fn find_workspace_root() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("crates/flopr_player/Cargo.toml").is_file()
    {
        return Some(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(Path::to_path_buf);
        while let Some(dir) = cur {
            if dir.join("crates/flopr_player/Cargo.toml").is_file() {
                return Some(dir);
            }
            cur = dir.parent().map(Path::to_path_buf);
        }
    }
    if let Some(ws) = std::env::var_os("FLOPR_WORKSPACE") {
        let p = PathBuf::from(ws);
        if p.join("crates/flopr_player/Cargo.toml").is_file() {
            return Some(p);
        }
    }
    #[cfg(debug_assertions)]
    {
        let manifest_ws = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        if manifest_ws.join("crates/flopr_player/Cargo.toml").is_file() {
            return Some(manifest_ws);
        }
    }
    None
}

fn find_prebuilt_android_so(workspace_root: Option<&Path>) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for rel in ["libflopr_player.so", "android/arm64-v8a/libflopr_player.so"] {
            let beside = dir.join(rel);
            if beside.is_file() {
                return Some(beside);
            }
        }
    }
    let ws = workspace_root?;
    for rel in [
        "target/aarch64-linux-android/release/libflopr_player.so",
        "target/aarch64-linux-android/debug/libflopr_player.so",
    ] {
        let p = ws.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn detect_gradle_major_version(java_home: Option<&Path>) -> Option<u32> {
    let mut cmd = crate::hidden_command("gradle");
    cmd.arg("--version");
    if let Some(jh) = java_home {
        cmd.env("JAVA_HOME", jh);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines() {
        if let Some(rest) = line.trim().strip_prefix("Gradle ") {
            let major = rest.split('.').next()?.trim().parse::<u32>().ok()?;
            return Some(major);
        }
    }
    None
}

fn summarize_tool_error(stderr: &[u8], stdout: &[u8]) -> String {
    let err_txt = String::from_utf8_lossy(stderr);
    let out_txt = String::from_utf8_lossy(stdout);
    let combined: Vec<&str> = err_txt
        .lines()
        .chain(out_txt.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let highlights: Vec<&str> = combined
        .iter()
        .copied()
        .filter(|l| {
            l.starts_with('>')
                || l.starts_with("FAILURE:")
                || l.contains("error:")
                || l.contains("ERROR:")
                || l.contains("Exception")
        })
        .take(4)
        .collect();
    if !highlights.is_empty() {
        return highlights.join(" | ");
    }
    combined
        .last()
        .copied()
        .unwrap_or("unknown error")
        .to_string()
}

fn command_succeeds(
    program: &str,
    args: &[&str],
    java_home: Option<&Path>,
    cwd: Option<&Path>,
) -> bool {
    let mut cmd = crate::hidden_command(program);
    cmd.args(args);
    if let Some(jh) = java_home {
        cmd.env("JAVA_HOME", jh);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.output().is_ok_and(|o| o.status.success())
}
