# 3D asset validation and export

Save edited scenes and prefabs before exporting. Use `validate_project` to check the
live scene (or `scene_path`), saved scenes and prefabs. Its `stats.assets_3d` block reports:

- `unique_models`: distinct referenced mesh asset paths, including missing meshes.
- `unique_files` and `missing_files`: distinct present or missing 3D files.
- `source_bytes`, `largest_file`, `largest_file_bytes`: sizes on disk, counting a shared
  resource once. These numbers **are not** decoded texture memory, VRAM, or final bundle size.

The checks cover the mesh, glTF buffers and images, the environment HDRI, five PBR
texture slots including material slot overrides, custom shaders, billboards and 3D
particles. They flag missing paths; they do not compile shaders, decode every image or
simulate every script. A nonempty `rt:feed` texture is not a disk file. A camera
dedicated to a feed is not a substitute for an active camera on the main viewport.

## Portable projects

Keep assets under the project and use relative paths with exact filename case.
`scenes/`, `prefabs/`, `scripts/`, `assets/`, `data/` and `project.ron` form the basic
manifest. Both loose and FPK1 export add recognized, quoted file references in
project/scene/prefab/script data, including WGSL and HDR. Keep dynamically built
script paths under `assets/`; an exporter cannot infer arbitrary string expressions.
Do not place build output inside input directories.

For a mesh at `studio/models/set.gltf`, its URI `set.bin` resolves to
`studio/models/set.bin` and `../images/lamp.png` resolves to `studio/images/lamp.png`.
The same applies to external images in a GLB. Keep relative URI filenames literal;
the resolver does not fetch URLs. Embedded data URIs need no sidecar.
Packed models with unreadable JSON, unsupported GLB headers, missing sidecars or
external URI references outside the project fail export rather than silently losing
resources. Avoid linked folders under export roots. Move unused draft assets with
incomplete dependencies outside the packaged directories.

Native loose exports require a fresh destination and preflight top-level file and
directory collisions. FPK1 export writes a temporary sibling, streams raw or zlib
payloads one at a time and renames the completed file. The wire format remains
FPK1 with unsigned 32-bit sizes per entry. File-based loading no longer reads the
whole archive into an additional buffer; it still keeps decoded entries resident.
This is **not** per-room runtime streaming.

## Reproduce

From the workspace root with a release MCP binary and cached dependencies:

```powershell
cargo test --release --locked --offline -p flopr_core --lib -- pack::
cargo test --release --locked --offline -p flopr_mcp --lib -- loose_and_fpk missing_3d_files export_game
python -B scripts/verify_pack3d.py target/release/flopr_mcp.exe --textures 128
```

Add `--baseline path/to/earlier/flopr_mcp.exe` to compare two processes on the
same source project. Repeat with `--candidate-first` to reverse order. The probe creates disposable files in `target/`, writes
about 1 MiB per synthetic PNG, verifies decoded pack contents against the source
and compares the manifests, independent of zlib layout. On Windows with optional
`psutil`, peak working set includes MCP startup, not just the exporter. Times
vary with disk caching and other work. Finally, the probe detects and repairs a
missing glTF image, then compares loose and packed data, without bundling a Player.
