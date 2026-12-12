## Plan and review the deployed model

Include `models` in the initial `set_art_direction` call. Supply mesh entity names and optional scene paths for multi-scene projects.

```json
{"models":[
  {"entity":"Porter","scene":"scenes/quay.ron","role":"character","silhouette":"wide hood, sloping satchel","grounded":true,"clips":["walk","idle"]},
  {"entity":"Bell","role":"key_prop","silhouette":"flared lip and hanging pull cord"},
  {"entity":"Beacon","role":"key_prop","silhouette":"single luminous ring","stylization":"The open centre is the alignment target"},
  {"entity":"Paving","role":"environment"},
  {"entity":"GateTrigger","role":"technical"}
]}
```

Pass `role` to `generate_model3d` for new inline recipes. Read `model_quality.review` and refine the shape before adding surface detail. A grounded object needs a static collider below it. Use `mesh: {"asset_path":"assets/models/bell.glb"}` and place `animator3d` on that entity. Reserve `stylization` for an intentional design you can identify in the frame.

Run `inspect_models` with the target width and height, optionally `entity` and `screenshot_path`. The unfiltered check compares up to eight featured meshes against the same view with that mesh excluded. Shadows and bloom can affect changed pixels. Check the returned image and interactions in play. Report missing GPU evidence if `rendered` is false. Use `audit_slop.metrics.model_review` for static checks.

# 3D Model Craft & Primitive Selection Guide

Follow this guide whenever creating 3D characters, props, weapons, or vehicles with `generate_model3d`.

## 1. Workflow Selection Matrix

| Workflow | Subject | Key Builders & Functions | Material & Finish |
| --- | --- | --- |
| Stylized / Chibi Characters & Mascots | **`.model3d.rhai` (`script` / `script_file`)** | `subdiv_cube(4).deform(...)` head & ball/mitten hands, `shell(...)` or `.solidify(...)` cohesive bob hair + `sweep(..., "blade")` spiky bangs & tufts, `loft(...)` ears/torso/sleeves/skirt/boots, `extrude_2d(...)` inner ear tufts, 3D eye pillows or flat `project_poly`/`project_stroke` | `cel_mat` (anime cel + native `outline_width`) or `clay_mat` (soft vinyl/toy `diffuse_wrap`), `ink_mat` for unlit face lines, `model_ao_mode("Fast")` |
| Articulated Humans & Custom Hero Creatures | **`.model3d.rhai` (`script` / `script_file`)** | `branch_loft(...)` + `.subdivide(...)` for seamless shoulders/hips/limbs (instead of boxy hand-indexed joint rings), shared joint coordinates driving `loft(...)` garments, `add_bone`, analytical `bind_weights(\|p\| #{...})`, `add_anim` + `set_anim_interp("cubic_spline")` | `mat(...)` with `subsurface` on skin, `sheen` + `Fabric` on cloth, `Leather` on boots/belts, varied roughness (`0.22..0.88`) |
| PS1 / Low-Poly Textured Characters | **`.model3d.rhai` (`script` / `script_file`)** | `loft` / `subdiv_cube` / `mesh_vfu` with `.uv_cylindrical()` / `.uv_box()` / `.uv_rect(rect, aw, ah)` + `.flat_normals()`, paired with a `generate_pixel_sprite` atlas | `mat(..., #{ texture_path: ..., pixel_art: true })` (native `NEAREST` sampling, never manually 4x-upscale textures) |
| Simple Hard-Surface Sci-Fi Prop / Weapon / Bot | JSON/RON (`parts`) or `.model3d.rhai` | `BevelBox`/`bevel_box`, `BevelCylinder`/`bevel_cylinder`, `PanelFrame`, `OpticLens`, polygonal `Bevel`, `mirror_copy` | `BrushedMetal`, `PanelLines`, `CarbonFiber`, `clearcoat`, `edge_wear` + `cavity_strength`, HDR `emissive` (`emissive_strength > 1.0`) |
| Organic Rock / Tree / Blended Prop | JSON/RON (`Sdf`) | `SmoothUnion`, `CappedCone`, `SplineTube`, `MaterialZone` / `PaintZone` | `Wood`/`Fur`/`Stone`, `subsurface`, `ao_mode: "Quality"` |

## 2. Rhai 3D Modeling Craft (`.model3d.rhai`)

Prefer `.model3d.rhai` (`script` or `script_file`) for **all 3D characters, mascots, creatures, and custom hero assets**. Programmable variables, loops, and analytical weights eliminate disconnected tube seams, floating offsets, and cross-limb skinning webs.

### Coordinate & Camera Convention
- Right-handed **Y-up**, meters: `+Y` is up, `+Z` is front (facing the front camera), `+X` is the character's left (viewer's right in front view), `-X` is the character's right (viewer's left in front view).
- Set `model_character(true)`, `model_anchor_to_ground(true)`, and `model_ao_mode("Fast")` (or `model_bake_ao(false)` for pure flat cel-shaded anime).
- Remember `subdiv_cube(cuts)` normalizes vertices onto the unit sphere before passing `p` to `.deform(|p| ...)`.

### Exact Typed Signatures & Gotchas

All numeric params accept both `int` (`i64`) and `float` (`f64`). Vector params accept `v3(x, y, z)` or `[x, y, z]`.

| Category | Signature | Notes / Defaults |
| --- | --- | --- |
| Meta | `model_name(name)`, `model_character(bool)`, `model_anchor_to_ground(bool)`, `model_bake_ao(bool)`, `model_ao_mode("Auto"\|"Fast"\|"Quality"\|"Off")`, `model_target_triangles(n)` | Set `model_character(true)` for characters/mascots |
| Math & Curves | `v3(x,y,z)`, `v3_lerp/norm/dot/cross/len/dist`, `pow`, `min`, `max`, `atan2`, `asin`, `acos`, `clamp`, `lerp`, `smoothstep`, `deg`, `pi`, `tau`, `catmull_rom(pts, steps)`, `bezier3(p0, h0, h1, p1, t)`, `superellipse(cx, cy, rx, ry, pow, segs, tilt_deg)` | `superellipse` returns `[[x, y], ...]` |
| Geometry | `loft(rings, cap_bot?, cap_top?)`, `shell(outer, inner)`, `ribbon(spine, widths, thick, outward, notches?, n_u?)`, `sweep(spine, rx, rz?, profile?, sides?)`, `branch_loft(nodes, sides?, subdivs?)`, `subdiv_cube(cuts)`, `extrude_2d(pts2d, depth)`, `bevel_box(size, bevel, segs)`, `bevel_cylinder(rb, rt, ri, h, bevel, bsegs, sides)`, `cylinder(rb, rt, h, segs)`, `uv_sphere(r, segs, rings)`, `mesh_vf(verts, faces)`, `mesh_vfu(verts, faces, uvs)` | `sweep` profiles: `"round"`, `"blade"` (crisp spiky hair locks), `"diamond"`, `"rect"`. `branch_loft` nodes: `[#{name, parent?, pos, radius?, rx?, ry?, rz?, flat_cap?}]` |
| Projection | `project_poly(target, pts2d, ray_dir, offset, rings?)`, `project_stroke(target, pts2d, hw, closed?, ray_dir, offset)`, `raycast(target, origin, dir)` | `pts2d`: `[[x, y], ...]`. `project_poly` defaults `rings=4`. `project_stroke` accepts scalar or `[num]` `hw`, defaults `closed=false`. |
| Mesh Methods | `.deform(\|p\| ...)`, `.translate(x,y,z \| v3)`, `.rotate_deg(rx,ry,rz \| v3)`, `.scale(sx,sy,sz \| s \| v3)`, `.mirror_x()`, `.join(other)`, `.recompute_normals()`, `.flat_normals()`, `.outline(t)`, `.subdivide(levels, crease?)`, `.solidify(thick, offset?)`, `.crease_normals(deg)`, `.weld(eps?)`, `.bend(deg, axis)`, `.taper(factor, axis)`, `.uv_planar(axis?)`, `.uv_cylindrical()`, `.uv_box()`, `.uv_rect(rect, aw, ah)`, `.uv_front_tile(face_rect, back_rect?, aw, ah)` | Non-mutating (return new `ScriptMesh`). `.uv_front_tile(...)` projects the front face 1:1 into `face_rect` without pinching eyes/mouth, and box-projects sides/back into `back_rect`. |
| Materials | `cel_mat(name, lit, shadow, out_w?, out_hex?)`, `clay_mat(name, color, shadow, wrap)`, `ink_mat(name, hex)`, `mat(name, #{...})` | `out_w=0.0`. Set `pixel_art: true` (or `filter: "nearest"`) in `mat` for crisp PS1 textures. |
| Rig & Anim | `add_part(name, mesh, mat)`, `add_part_outlined(name, mesh, mat, t, out_mat)`, `add_bone(name, parent, head, tail, radius?)`, `bind_rigid(part, bone)`, `bind_weights(part, \|p\| #{...})`, `add_anim(clip, dur, looping?)`, `set_anim_interp(clip, interp)`, `key_rot/key_pos/key_scale(clip, target, t, x,y,z \| v3)` | `add_bone` default `radius=0.08`. `bind_weights` is a **free function** (not a `ScriptMesh` method). `add_anim` default `looping=true`. `key_rot` is in **degrees**. |

### Minimal Working `.model3d.rhai` Skeleton

```rhai
model_name("MiniMascot"); model_character(true); model_ao_mode("Fast");
cel_mat("skin", "#ffe6d0", "#d6a098", 0.002);
ink_mat("ink", "#221512");

let body = loft([
    [v3(0.08, 0.0, 0.0), v3(0.0, 0.0, 0.08), v3(-0.08, 0.0, 0.0), v3(0.0, 0.0, -0.08)],
    [v3(0.06, 0.22, 0.0), v3(0.0, 0.22, 0.06), v3(-0.06, 0.22, 0.0), v3(0.0, 0.22, -0.06)]
]);
let head = subdiv_cube(4).deform(|p| v3(p.x * 0.14, p.y * 0.12 + 0.34, p.z * 0.13));
let eyes = project_poly(head, superellipse(0.05, 0.35, 0.03, 0.035, 2.2, 16, 0), v3(0, 0, -1), 0.003);
let mouth = project_stroke(head, [[-0.03, 0.29], [0, 0.28], [0.03, 0.29]], 0.003, v3(0, 0, -1), 0.004);

add_part("body", body, "skin"); add_part("head", head, "skin");
add_part("eyes", eyes.join(eyes.mirror_x()), "ink"); add_part("mouth", mouth, "ink");

add_bone("Root", "", v3(0, 0, 0), v3(0, 0.22, 0), 0.08);
add_bone("Head", "Root", v3(0, 0.22, 0), v3(0, 0.44, 0));
bind_weights("body", |p| { let w = smoothstep(0.14, 0.22, p.y); #{ Root: 1.0 - w, Head: w } });
bind_rigid("head", "Head"); bind_rigid("eyes", "Head"); bind_rigid("mouth", "Head");

add_anim("idle", 1.2); set_anim_interp("idle", "cubic_spline");
key_rot("idle", "Head", 0, v3(0, 0, 0));
key_rot("idle", "Head", 0.6, v3(5, 0, 0));
key_rot("idle", "Head", 1.2, v3(0, 0, 0));
```

### Anatomy, Proportions, Garments & Hair Without Seams
- **2-Pass Character Workflow (Blockout -> Detail):** Never write 500 lines of laces, zippers, and walk cycles on the first pass.
  1. **Blockout (~60–100 lines):** build only head, hair silhouette, torso, and limbs; inspect `character_sheet_full` / `head_sheet` in **neutral rest pose** (do NOT pass `preview_anim` to `character_sheet` or `head_sheet`) and pass `reference_path` if matching a reference image. Check `proportions` in the tool JSON output.
  2. **Detail & Rig:** only after proportions and head profile look right, add clothes trim, decals, bones, and animations.
- **Human Head & Body Proportions Cheatsheet:**
  - Stylized human head: `width : height : depth ≈ 1 : 1.25 : 1.15` (typical `rx=0.11..0.13`, `ry=0.14..0.16`, `rz=0.125..0.15`).
  - **Profile silhouette (no beak nose / no receding chin):** keep forehead nearly vertical (never slope upper face backward with `-k * max(0, y)`), keep nose protrusion modest (`0.010..0.015 m`, localized strictly between brow and upper lip, never `>= 0.020 m`), give the **cranium/occiput backward depth (`-Z`)** behind the neck, and define a clear jaw corner + forward chin with a clean under-chin step into the neck.
  - **Natural shoulder width:** for a `~1.75 m` human or PS1 character, keep torso `rx` around `0.15..0.18 m` and total character width around `2.2..2.8×` head width (check `proportions.total_width_to_head_ratio`; never exceed `3.0×` unless intentionally hulking). Torso depth in profile is `~0.6–0.7` of shoulder width.
  - **Seamless shoulders & hips via `branch_loft`:** instead of tacking separate cylinder sleeves onto a wide torso, use `branch_loft` for natural sloped shoulders:
    ```rhai
    let body = branch_loft([
        #{ name: "hips", pos: [0, 0.92, 0], rx: 0.14, rz: 0.10 },
        #{ name: "chest", parent: "hips", pos: [0, 1.38, 0], rx: 0.16, rz: 0.11 },
        #{ name: "arm_l", parent: "chest", pos: [0.22, 1.34, 0], radius: 0.055 },
        #{ name: "wrist_l", parent: "arm_l", pos: [0.29, 0.92, 0.02], radius: 0.042 },
        #{ name: "arm_r", parent: "chest", pos: [-0.22, 1.34, 0], radius: 0.055 },
        #{ name: "wrist_r", parent: "arm_r", pos: [-0.29, 0.92, 0.02], radius: 0.042 }
    ], 4, 2);
    ```
  - Chibi / Mascot proportions: head is `~1/2.5` to `1/3` of total height and usually **wider than tall** (`width > height`), with oversized hands/boots and short flared sleeves/torso.
- **Share exact joint coordinates** in variables across body rings, clothing rings, `add_bone`, and `bind_weights(|p| #{...})` so sleeves, torso, skirt/pants, boots, and bones meet identically with zero gaps.
- **Keep limbs strictly separated across `X = 0`** and bind left/right limbs explicitly to `.L`/`.R` bones using `smoothstep(...)` along `Y` or limb distance — never rely on naive distance skinning for adjacent legs.
- **Cohesive spiky or soft hair silhouettes:** build the main hair volume as a continuous `shell(outer, inner)` (or `.solidify(...)`) bob/cap with a sawtooth or curved lower hem (so profile and 3/4 views have zero gaps between strands), then layer overlapping `sweep(..., "blade")` (for sharp anime/chibi spikes) or `ribbon(...)` bangs, side cheek locks, and Bezier `ahoge` spikes on top. Avoid building an entire hairstyle out of separated round sausages.
- **Concave 2D details:** use `extrude_2d(pts_2d, depth)` for jagged inner ear tufts, collar badges, fins, and mechanical cutouts.

### Eyes & Stylized Faces (3D Plush Pillows vs Flat Anime Projection)
- **3D Toy / Plush / Chibi Eyes (e.g., Neco-Arc, sculpted mascots):** when the reference shows bulging/rounded 3D eyes, build plump ovoid eye pillows (`subdiv_cube(3).deform(...)`) tucked slightly into the face, then project the irises/pupils **onto the eye pillows** with `project_poly(eye_pillow, ..., v3(0, 0, -1), 0.003, 5)`.
- **Flat 2D Anime / Drawn Eyes:** for flat-shaded anime faces, project 2D sclera (`superellipse(...)`), pupils, lashes, brows, and `:3` / smile Bezier curves (`bezier3(...)`) directly onto the curved head using `project_poly(head, pts_2d, v3(0, 0, -1), offset, rings)` and `project_stroke(...)`.
- Use `rings >= 4` and staggered `offset` (`0.0028` sclera -> `0.0036` outline -> `0.0044` pupil) so curved surfaces never poke through.
- **Consolidate face parts** via `.join(...)` by material (`eye_sclera`, `eye_pupils`, `face_ink`) so `character_quality` sees `<= 3` eye/face nodes and emits 0 warnings.

### Finish & PS1 Recipes
- **Anime Cel (`cel_mat`):** `cel_mat("hair", "#f3cfa5", "#ce9c73", 0.0018)` computes exact linear shadow tint and sets clean `outline_width`; use `ink_mat("ink", "#221512")` (`unlit: true`) for flat projected strokes.
- **Soft Vinyl / Toy Clay (`clay_mat`):** `clay_mat("skin", "#f4d3b6", "#c7a38c", 0.50)` (zero outline, soft terminator bleed via `diffuse_wrap`; pair with `model_ao_mode("Fast")` for soft contact shadows under bangs, ears, and sleeves).
- **PS1 Low-Poly (`pixel_art: true`):** generate a compact pixel-art atlas via `generate_pixel_sprite` (keep cargo pants/fabric folds subtle — avoid high-contrast vertical stripes), assign `mat("atlas", #{ color: "#ffffff", texture_path: "assets/textures/atlas.png", pixel_art: true, roughness: 0.92 })`. For a PS1 head (`subdiv_cube(2)` or `loft`), use `.uv_front_tile(face_rect, skin_rect, atlas_w, atlas_h)` instead of manual UV `spans` so eyes and mouth map 1:1 without pinching toward the nose; map clothing/limbs with `.uv_cylindrical()` / `.uv_box()` / `.uv_rect(rect, atlas_w, atlas_h)` + `.flat_normals()`. Never manually copy 4x upscaled preview PNGs over textures.
- **Hard-Surface PBR (`mat`):** pair `bevel_box` / `bevel_cylinder` with `pattern: "PanelLines"` or `"CarbonFiber"`, `edge_wear: 0.25..0.40`, and `cavity_strength: 0.30..0.45`.

## 3. Hard-Surface Rules (JSON or Rhai)

- Never build mechanical silhouettes from low-resolution sharp SDF cubes (`resolution < 32`); SDF stair-steps angled planes.
- Use `BevelBox`/`bevel_box`, `BevelCylinder`/`bevel_cylinder` (`inner_r > 0` for hollow thrusters/barrels), `PanelFrame`, and `OpticLens` (`Housing` + glowing `Lens`).

## 4. Visual Verification & Acceptance Bar

- Target **~4,000–15,000 triangles** for stylized characters (never 50k+ bloated meshes), **~1,500–3,000** for PS1 low-poly, and **0 `warnings`**. Use `part_triangles` and `proportions` from the `generate_model3d` JSON output instead of writing custom Python scripts to inspect `.glb` files.
- Always inspect:
  - `preview_mode: "head_sheet"` (front, profile, 3/4, back of head) or `"character_sheet_full"` (3x2 with side head closeup and back view), passing `reference_path` whenever a reference image was given;
  - `preview_mode: "anim_strip_dual"` (for walk/run/action clips);
  - `preview_mode: "turnaround"` (for props).
- Check every quadrant critically against the target silhouette/reference (not just against your previous broken draft!): head profile/occiput depth, eye volume vs flatness, spiky vs rounded hair silhouette, shoulder slope, garment seams, and foot/ground contact.
