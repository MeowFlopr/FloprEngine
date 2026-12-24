# glTF 2.0 import in Flopr

For predictable results, export a GLB with one UV layout per material, tangents for normal-mapped meshes, and up to four effective bone influences per vertex. A .gltf with separate buffers and images also works when its relative file paths resolve. The import path borrows a GLB's BIN chunk while decoding; the finished scene owns its meshes and image bytes.

## PBR textures and UVs

Flopr stores **one UV pair per vertex**. Base color, metallic-roughness, normal, occlusion and emissive maps all sample that pair. The importer chooses a mapping separately for each primitive, considering all declared texture slots:

1. If all slots agree on an effective `TEXCOORD_n` and transform, use that attribute. `KHR_texture_transform.texCoord` overrides the slot's `texCoord` (default 0). Bake scale, rotation in radians, then offset into the UVs.
2. If the mappings differ or that attribute is absent, retry with the ordinary slot `texCoord` values and no extension transforms. This supports a shared fallback layout baked by the exporter.
3. Otherwise use unmodified `TEXCOORD_0`. Vertices without usable coordinates receive `(0,0)`.

A single texture on UV1 works, as do five textures sharing UV1 and the same transform. **Independent UVs or transforms per slot are not supported.** For example, an AO atlas on UV1 with albedo on UV0 will sample UV0 for both. Bake AO onto the albedo layout before export. The importer does not change the renderer ABI, vertex layout or serialized scene schema.

Base-color and emissive images are sRGB; normal, metallic-roughness and AO images are linear data. glTF color factors are linear and converted to Flopr's sRGB material representation. Vertex `COLOR_0` stays linear. Normal scale and AO strength remain separate from UV transforms.

## Geometry, skinning and animation

- Triangles, strips and fans import as triangle lists. Conversion preserves winding and skips repeated-index faces in strips and fans. Point and line modes are skipped. Missing normals and tangents are generated.
- Dense and sparse accessors are supported for mesh attributes, indices, inverse bind matrices and node translation/rotation/scale animation. A sparse stream may patch either a strided base or implicit zeroes. This does not add morph-target animation.
- Supply contiguous `JOINTS_n`/`WEIGHTS_n` pairs. Flopr keeps the four strongest influences and renormalizes nonzero weights. Extra influences are not evaluated on the GPU.
- Invalid sparse ranges, non-increasing or out-of-range sparse indices, truncated GLB chunks and out-of-range triangle references return import errors. A sparse accessor is limited to 16,777,216 elements and 256 MiB of expanded component data. These checks are not a full glTF validator.

Run the loader regression tests from the workspace root with `cargo test --release --locked --offline -p flopr_core --lib gltf_io` when dependencies are already cached.
