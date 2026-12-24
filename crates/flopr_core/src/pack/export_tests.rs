use super::*;
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "flopr_pack_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn active_plugin_pack_keeps_runtime_metadata_and_only_needed_files() {
    let dir = Fixture::new("plugins");
    let root = &dir.0;
    for id in ["tools", "base", "unused"] {
        let path = root.join("plugins").join(id);
        fs::create_dir_all(&path).unwrap();
        let deps = if id == "tools" { r#"["base"]"# } else { "[]" };
        fs::write(
            path.join("plugin.ron"),
            format!(
                r#"(api_version:1,id:"{id}",dependencies:{deps},modules:{{"math":"math.rhai"}},prefabs:{{"box":"box.ron"}})"#
            ),
        )
        .unwrap();
        fs::write(path.join("box.ron"), format!(r#""plugins/{id}/box.png""#)).unwrap();
        fs::write(path.join("box.png"), b"pixels").unwrap();
        fs::write(path.join("math.rhai"), "").unwrap();
        fs::write(path.join("unrelated.rhai"), "").unwrap();
        fs::write(path.join("unrelated.dll"), b"not a game asset").unwrap();
    }
    fs::write(root.join("plugins/enabled.ron"), r#"["tools","base"]"#).unwrap();
    fs::write(
        root.join("plugins/tools/math.rhai"),
        r#"import "plugin:base/math" as base; let texture = "plugins/tools/ui.png";"#,
    )
    .unwrap();
    fs::write(root.join("plugins/tools/ui.png"), b"pixels").unwrap();
    let dest = root.join("game.fpk");
    AssetPack::pack_project_dir(root, &dest).unwrap();
    let pack = AssetPack::from_file(&dest).unwrap();
    let registry = crate::plugins::discover_packed_plugins(&pack);
    assert_eq!(
        registry.module_path("tools", "math").unwrap(),
        "plugins/tools/math.rhai"
    );
    assert_eq!(
        registry.prefab_path("base", "box").unwrap(),
        "plugins/base/box.ron"
    );
    assert!(pack.contains("plugins/tools/ui.png"));
    assert!(pack.contains("plugins/tools/box.png"));
    assert!(pack.contains("plugins/base/box.png"));
    assert!(
        pack.list_paths()
            .iter()
            .all(|p| !p.contains("unrelated") && !p.contains("unused"))
    );
    assert!(verify_project_dependencies(root, Some(&pack)).is_empty());

    fs::write(root.join("plugins/enabled.ron"), "[]").unwrap();
    fs::create_dir(root.join("scenes")).unwrap();
    fs::write(
        root.join("scenes/room.ron"),
        r#"(prefab_source: Some("plugins/tools/box.ron"))"#,
    )
    .unwrap();
    let files = project_export_files(root).unwrap();
    assert!(files.contains("plugins/tools/box.ron"));
    assert!(files.contains("plugins/tools/box.png"));
    assert!(!files.contains("plugins/tools/math.rhai"));
    assert!(!files.contains("plugins/tools/plugin.ron"));
    assert!(!files.contains("plugins/enabled.ron"));
}

#[test]
fn streamed_fpk_matches_disk_and_memory_with_raw_and_zlib_entries() {
    let dir = Fixture::new("stream");
    let root = &dir.0;
    fs::create_dir(root.join("assets")).unwrap();
    let bytes = vec![0x95u8; 2_500_000];
    fs::write(root.join("assets/compress.bin"), &bytes).unwrap();
    fs::write(root.join("assets/empty.txt"), []).unwrap();
    fs::write(root.join("assets/raw.png"), &bytes).unwrap();
    fs::write(root.join("assets/z.ron"), b"x").unwrap();
    let dest = root.join("game.fpk");
    let (count, size) = AssetPack::pack_project_dir(root, &dest).unwrap();
    let fpk = fs::read(&dest).unwrap();
    assert_eq!(count, 4);
    assert_eq!(size as usize, fpk.len());
    assert!(fpk.len() > bytes.len() && fpk.len() < bytes.len() + 10_000);
    assert!(fpk.ends_with(b"x"));
    for pack in [
        AssetPack::from_bytes(&fpk).unwrap(),
        AssetPack::from_file(&dest).unwrap(),
    ] {
        assert_eq!(pack.read_bytes("assets/compress.bin").unwrap(), &bytes);
        assert_eq!(pack.read_bytes("assets/empty.txt").unwrap().len(), 0);
        assert_eq!(pack.read_bytes("./assets/raw.png").unwrap(), &bytes);
        assert_eq!(pack.read_bytes(r"assets\z.ron").unwrap(), b"x");
    }
    assert!(AssetPack::from_bytes(&fpk[..fpk.len() - 1]).is_err());
    AssetPack::pack_project_dir(root, &dest).unwrap();
    assert_eq!(fpk, fs::read(dest).unwrap());
}

#[test]
fn glb_external_files_are_checked_without_replacing_a_good_archive() {
    let dir = Fixture::new("glb");
    let root = &dir.0;
    fs::create_dir(root.join("scenes")).unwrap();
    fs::create_dir(root.join("models")).unwrap();
    fs::write(root.join("scenes/room.ron"), r#""models/room.glb""#).unwrap();
    let mut json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4},{"uri":"data:application/octet-stream;base64,IA=="}],"images":[{"uri":"../lamp.png"}]}"#.to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut model = b"glTF".to_vec();
    model.extend(2u32.to_le_bytes());
    model.extend((20 + json.len() as u32 + 12).to_le_bytes());
    model.extend((json.len() as u32).to_le_bytes());
    model.extend(b"JSON");
    model.extend(json);
    model.extend(4u32.to_le_bytes());
    model.extend(b"BIN\0abcd");
    fs::write(root.join("models/room.glb"), model).unwrap();
    fs::write(root.join("lamp.png"), b"lamp").unwrap();
    let dest = root.join("game.fpk");
    assert_eq!(AssetPack::pack_project_dir(root, &dest).unwrap().0, 3);
    let pack = AssetPack::from_file(&dest).unwrap();
    assert_eq!(pack.read_bytes("models/../lamp.png").unwrap(), b"lamp");
    assert!(!pack.contains("../lamp.png"));
    fs::write(root.join("sky.hdr"), b"sky").unwrap();
    fs::write(root.join("scenes/sky.ron"), r#""sky.hdr""#).unwrap();
    assert_eq!(verify_project_dependencies(root, Some(&pack)), ["sky.hdr"]);
    assert!(verify_project_dependencies(root, None).is_empty());
    let original = fs::read(&dest).unwrap();
    fs::remove_file(root.join("lamp.png")).unwrap();
    assert_eq!(verify_project_dependencies(root, None), ["lamp.png"]);
    let err = AssetPack::pack_project_dir(root, &dest).unwrap_err();
    assert!(err.to_string().contains("lamp.png"));
    assert_eq!(fs::read(dest).unwrap(), original);
    fs::write(root.join("models/room.glb"), b"glTF").unwrap();
    assert!(gltf_project_dependencies(root, "models/room.glb").is_err());
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(
        root.join("assets/bad.gltf"),
        br#"{"buffers":[{"uri":"../../outside.bin"}]}"#,
    )
    .unwrap();
    assert!(gltf_project_dependencies(root, "assets/bad.gltf").is_err());
}

#[test]
fn fpk_corrupt_headers_are_rejected_without_trusting_declared_sizes() {
    let mut entry = b"FPK1".to_vec();
    entry.extend(1u32.to_le_bytes());
    entry.extend(1u32.to_le_bytes());
    entry.extend(b"a\0");
    entry.extend(1u32.to_le_bytes());
    entry.extend(1u32.to_le_bytes());
    entry.push(b'+');
    assert_eq!(
        AssetPack::from_bytes(&entry)
            .unwrap()
            .read_bytes("a")
            .unwrap(),
        b"+"
    );
    for (offset, value) in [(12, b'/'), (13, 9), (14, 2), (18, 2)] {
        let mut bad = entry.clone();
        bad[offset] = value;
        assert!(AssetPack::from_bytes(&bad).is_err());
    }
    entry[4] = 2;
    entry.extend_from_within(8..);
    assert!(AssetPack::from_bytes(&entry).is_err());
    assert!(u32_field(u32::MAX as u64 + 1, "mesh.glb").is_err());
}
