# Quality Bar, Anti-AI-Slop Rules, and Spatial Craft

Follow every checklist below before calling any Flopr game complete. Never ship one-shot prototypes, generic dark SaaS UI clones, or uninspected assets.

## 1. Mandatory Art Direction Contract (`set_art_direction`)

- Before generating any sprite, 3D model, or UI entity, call `set_art_direction` to write `art_direction.ron` in the project root.
- Commit to a cohesive **palette** (background, surface, primary/secondary accents, primary/muted text with WCAG >= 4.5 contrast), **typography**, **scale unit**, and a **non-generic `ui_archetype`** fitted to the game's world:
  1. **`full_bleed_diegetic`**: atmospheric live 2D/3D scene fills 100% of the viewport; title floats directly over the world with crisp text shadows and minimal borderless action triggers.
  2. **`handcrafted_nineslice`**: bespoke 9-slice parchment, wood, stone, brass, or stitched fabric frames generated via `generate_art` / `generate_pixel_sprite`.
  3. **`editorial_poster`**: high-contrast asymmetric typography, stark solid color planes, zero rounded glass cards, crisp rule dividers.
  4. **`retro_terminal`**: CRT scanline/bezel framing, phosphor monospace labels, sharp 0px-radius rectangular selectors.
  5. **`comic_cutout`**: bold ink outlines, offset solid drop shadows, tilted/staggered badges, high-saturation playful contrast.
  6. **`minimal_edge_hud`**: ultra-clean edge-anchored numeric readouts and icon pills with generous negative space over gameplay.
- **Anti-AI-Slop Blacklist (strictly forbidden across games):**
  - Never replicate the generic left-docked dark translucent card/rail (`rgba(0.1, 0.14, 0.18, 0.85)`, whether bordered/rounded OR borderless gradient overlay) + eyebrow/pill + 2-line title + stacked buttons + slash/dot-separated footer hints (`WASD - move / Shift - dash`). `audit_slop` checks both card monoculture (`saas_card_panels`) and left-rail clones (`saas_left_rail_detected`), as well as label backdrop contrast (`low_contrast_labels`), hoverless buttons (`hoverless_buttons`), flat font hierarchy (`flat_typography`), and `"Showcase"` / `"Prototype"` placeholder copy.
  - Never mix conflicting 2D rendering styles in one scene (do not mix `pixel_art: true` sprites from `generate_pixel_sprite` with smooth `pixel_art: false` vector/art sprites from `generate_art` in the same gameplay world).
  - Never stack generic LLM-speak cliché names/dialogue/titles (avoid tired stock phrases like *"Echoes of..."*, *"Chronicles of..."*, *"Legacy of..."*, *"Veil of..."*, *"Whispering..."*, *"Shattered Realm"*, *"Neon Nexus"*, *"Fragment of Signal"*, *"Эхо..."*, *"Хроники..."*, *"По ту сторону..."*, *"Обрывок сигнала"*, *"Осколки..."*, *"Забытый архипелаг"*, *"Неоновый..."*); author grounded, game-specific nouns and voice.
  - Never allow modal dialogs, journals, or overlays to bleed over active HUD widgets (`inspect_ui_layout` reports `panel_overlaps`).
  - Never leave `default_font` unset when rendering stylized menus or dialogue.

## 2. 3D Craft, Stylization, Decals & Turnaround Verification

### Modular character workflow

Use `generate_model3d` with ordered `spec_files` for featured characters. The paths are relative to the project root. The first file is a normal `Model3DSpec` and owns global settings such as `character`, `world_coords`, `anchor_to_ground` and `target_triangles`. Each later RON file is a record containing any of `materials`, `skeleton`, `parts` and `animations`. A fragment may reference a parent, material, bone or animation target from another source. Define each name once within its collection.

```json
{
  "path": "assets/models/hero-draft.glb",
  "spec_files": [
    "assets/character_sources/hero/base.ron",
    "assets/character_sources/hero/face.ron",
    "assets/character_sources/hero/hair.ron"
  ],
  "save_spec": false,
  "preview_mode": "character_sheet"
}
```

1. Compare base proportions with the reference while the character still has few parts. Check head-to-body ratio, overall silhouette, and feet in the front and profile views. Keep positions and pivots in the same model space across all sources.
2. Add the face texture and hair fragments. Compare eye placement, how much of the eyes the bangs cover, and the depth of the hair and ears in profile. Use the small view to check whether the expression survives at gameplay size.
3. Build clothing and accessories on the assembled base. Check overlap at sleeves and boots, and use contours and material contrast to make the outfit readable in the small view.
4. Add bones and animation when needed. Inspect front and side motion, foot contact, and intersections at joints. Export the final GLB with all sources and keep the source files as the editable originals.

Use a draft output path while iterating and pass the current set of sources plus their dependencies. For a moving character, use `preview_mode: "anim_strip_dual"` and a clip from the assembly. If the installed MCP schema lacks `spec_files`, upgrade the server and start a fresh session to expose the updated schema. The optional exported `.model3d.ron` is a flattened copy for round trips. Compare the rendered character with the reference before calling it ready. Triangle count and `character_quality` can confirm technical checks only.

- Use `world_coords: true`, `anchor_to_ground: true`, and `attach` on `Model3DSpec` for articulated props and characters so every part's `position`/`pivot` is authored in unified model space or attached declaratively to a parent mesh (`attach: { Surface: { target, azimuth_deg, elevation_deg, offset, align_normal } }` raycasts onto the parent surface in topological root-to-leaf order; `attach: { Socket: { target, anchor, norm_pos, offset } }` locks directly onto a parent socket such as `Top`, `Bottom`, `Front`, `Left`, `Right`), eliminating manual gap/overlap trial-and-error (`bottom_y == 0.0`). Read the returned `aabb_min`, `aabb_max`, `size`, and `warnings` (fix every negative signed volume, floating part, or unparented animated limb warning).
- Choose the right geometry tool per part (see `references/model3d-craft.md` for the full selection matrix and recipes) instead of stacking raw primitives or writing thousands of raw vertex coordinates:
  - **`BevelBox`, `BevelCylinder`, `PanelFrame`, `OpticLens` + `Bevel` modifier**: use these polygonal builders for crisp hard-surface props, vehicles, armor plates, and visor optics with `PanelLines` / `CarbonFiber` / `BrushedMetal`, `clearcoat`, and `edge_wear`/`cavity_strength` (prefer over low-res sharp SDF cubes).
  - **`HumanoidBody` (`auto_rig: true`) + `Garment` (`Top`/`Pants`/`Boot`/`Cape`/`Belt`) + named `Socket`s + `ConformSurface`**: build clothed articulated humans with automatic 19-bone skinning and fitted attire in minutes.
  - **`StylizedHead`**: builds a clean quad/subdivisible anime/chibi head with subtle cheek fullness, tapered chin, and flattened front plane (`subdivisions: 0..2`).
  - **`HairLayer`, `HairAhoge` & `HairLock` (or `Loft` with `HairPlump`/`HairBlade`)**: use `HairStyle` (`Default`/`SpikyBob`/`SoftBob`/`ShortCrop`/`Long`), `bangs_gap_deg`, `flare_curve`, and `profile: "Plump"` + `subdivisions: 1` for smooth rounded locks, or `"Blade"` for crisp anime strands.
  - **`PleatedSkirt` (`Knife`/`Box`/`SoftWave`, `waistband_height`) & `AnimalEar` (`Full|OuterShell|InnerCavity|InnerTuft`) + `EarTuft`**: radial pleated skirts and curved cat/fox ears with inner fur tuft inserts.
  - **`EyePair` (`Sclera`/`Iris`/`Highlight`/`Eyelid`/`Lash`/`Brow`) & `StylizedMuzzle` (`CatW|Smile|OpenSmile|Smirk|Flat`)**: multi-part curved eyes with dual catchlights, lashes, and brows.
  - **`Lathe` (`thickness > 0`)**: creates open flared sleeves, collars, boot cuffs, and hollow rims with clean inner walls so arms emerge naturally from sleeves instead of pinching at the shoulder.
  - **`SectionLoft`**: shapes closed native-quad subdivision cages from ascending horizontal rings for torsos, limbs, and boots.
  - Choose `target_triangles` for the intended camera distance and level of detail. When supplied, the budget includes repeated, mirrored, and subdivided geometry. Give silhouette-critical parts more weight with `detail_weight`. Check `triangle_count` and any budget warning, then inspect the front and profile for flat surfaces, clean bevels, and intentional seams.
  - Standalone `RoundedCylinder`, `Sphere`, `Ellipsoid` and constant-radius `Capsule` parts without mesh modifiers use regular rings and surface normals calculated from their profiles. Use `Lathe` for custom stepped profiles and SDF combinations for blended volumes.
  - **`SubdMesh` (`mirror_x: true`, `solidify`, `creases`, `subdivisions: 2`)**: sculpted stylized armor plates, props, and hard-surface garments with clean quad topology.
  - **`Loft` (`smooth_spine: true` Catmull-Rom, `HairPlump`/`HairBlade`/`Ribbon`/`Ellipse`/`RoundedRect`/`Polygon`, `scale_xy`, `twist_deg`)**: curved straps, scarves, tails, plump bangs, and foliage fronds.
  - **`Sdf` (`resolution >= 28` or per-part `resolution`, `smooth_iterations: 1..2`, `Material`, `MaterialZone`, `Paint`, `PaintZone`, `CappedCone`, `Extrude2D`, `Revolve2D`, `ChamferUnion`, `ChamferSubtract`, inline `rotate_deg`, `Wedge`, `RoundedCylinder`, `EllipticalCone`, `SmoothUnion`, `SmoothSubtract`, `SmoothIntersect`, `SplineTube { smooth: true }`)**: author cohesive sculpted bodies, creatures, clothing, and hard-surface props with crisp chamfered seams, 2D-extruded guards/blades/brackets, turned vessels/thrusters, sub-voxel split multi-material regions, and soft linear vertex-painted blush/shading inside ONE seamless mesh rather than floating kitbashed pieces.
  - **`BranchLoft` (`nodes`, `profile_sides`, `subdivisions`)**: build continuous watertight branching quad-cages for articulated humans, creatures, 5-finger hands, and trees with zero sphere-capsule shoulder/hip gaps; pair with `AutoSmooth` to inherit topological branch skinning automatically.
  - **`modifiers` (`Subdivide { levels, crease_angle_deg }`, `MirrorX`, `Solidify`, `CreaseNormals`, `Weld`, `Bend`, `Taper`) & `repeat` / `mirror_copy`**: quad-preserving Catmull-Clark smoothing (`Subdivide` before triangulation/AO), symmetric clothing/armor, bent blades, and radial ornaments without duplicating parts.
- **PBR Surface Patterns, Micro-Normal/Roughness Maps, & Crisp Decals:**
  - Use `Fabric`, `Leather`, `Fur`, `Wood`, `Stone`, `Brick`, `BrushedMetal`, or `Noise` (`pattern_scale`, `pattern_amount`, optional `pattern_color`) whenever surfaces need tactile detail: textured materials automatically generate matching `normalTexture` + `metallicRoughnessTexture` maps (keep `Solid` or `Gradient` for smooth vinyl/skin).
- **Faces, Eyes & Emblems (Volumetric `EyePair` + `StylizedMuzzle` OR `decals` + `generate_art`, NO raw floating spheres):**
  - Never slap raw uncurved `Sphere`/`Ellipsoid` blobs onto a head (they look detached and cause z-fighting). Instead, choose either:
    1. **Volumetric 3D Clay/Chibi Face (`EyePair` + `StylizedMuzzle`)**: split materials by sub-part (`EyePair` with `part_mode: "Sclera" | "Iris" | "Highlight" | "Eyelid"`, curved via `wrap_curve` to hug `StylizedHead` with explicit iris protrusion to avoid z-fighting; `StylizedMuzzle` with `style: "CatW" | "Smile" | "Smirk" | "Flat"` and `part_mode: "MouthLine" | "Puff" | "Nose"`).
    2. **Painted HD Face (`decals` + `generate_art`)**: paint a crisp stylized face/emblem PNG (`cel_anime` palette over transparent background) and project via `decals: [{ texture_path, projection: "FrontSpherical", center: [0.5, 0.52], size: [0.52, 0.42] }]` (`FrontSpherical` on curved heads, `Front` on flat chests/shields).
  - Use `Cylindrical` or `Spherical` `uv_projection` on limbs, skirts, and organic capsules; reserve `Triplanar` for stone, terrain, and rocky architecture.
- **Materials, Clay/Vinyl Wrap, Cel Shading, Shadow Tint & Contact AO:**
  - **Soft Clay / Vinyl Figurine Look** (smooth gradient without outlines): set `toon_steps: 0` (or `1`), `diffuse_wrap: 0.45..0.75`, warm/tinted `shadow_color` (for example warm peach `#dfc2ab` on skin, cool slate-blue `#ccd5e6` on white cloth, warm amber `#d9a868` on blonde hair), `outline_width: 0.0`, `roughness: 0.42..0.72`, and gentle `rim_strength` (`0.12..0.30`). Keep whites pure (`#ffffff`)—`pbr.wgsl` preserves luminous whites under ACES without graying out.
  - **Hard Cel Anime Look**: set `toon_steps` (`2..4`) + tinted `shadow_color` + inverted-hull `outline_width` (`0.004..0.010`) and `outline_color` (`#241b1c`). Reserve `unlit: true` for emissives or flat 2D UI/graphics.
  - **Cross-Part Contact AO (`ao_mode`)**: `ao_mode: "Auto"` automatically runs assembled world-space `Fast` Contact AO across all parts when `character: true` (casting soft colored contact shadows under bangs onto eyes, under ears onto hair, and under sleeves/skirt onto limbs without black seams); use `"Quality"` for hero close-ups or `"Off"` to disable.
  - Vary PBR `roughness` across skin/cloth/clay (`0.55..0.85`), brushed vinyl/irises (`0.25..0.48`), wood (`0.72..0.88`), stone (`0.85..0.95`), and metal (`0.2..0.35`) — never leave all materials at default `roughness: 0.5`.
  - Per-material `toon_steps`, `diffuse_wrap`, `shadow_color`, `outline_width`, `outline_color`, `rim_strength`, `rim_color`, `alpha_mode`, and `double_sided` bake into glTF `extras` and render with 4x MSAA automatically.
- **Skeletal Skinning & Expressive Motion (`skeleton`, `skin_bind`, presets):**
  - Author `skeleton: [{ name, parent, head, tail, radius }]` and bind body parts with `skin_bind: { AutoSmooth: { falloff: 0.18, max_bones: 4, bones: [...] } }` (or `RigidBone("...")` for rigid helmets/weapons) so elbows, knees, waist, and shoulders bend smoothly without seams or detached joints; `AutoSmooth` automatically isolates mirrored L/R limbs across X=0 and accepts an optional `bones` allowlist for strict clothing/sleeve isolation.
  - For a biped, place one joint at each hip, knee and ankle. Parent the shin to the thigh, the boot to the shin and the sole to the boot. Set `left_foot` and `right_foot` to the ankle-pivot nodes in both gait presets. In the side strip, check heel contact, sole roll, bent swing knee and toe clearance. In play, match stride timing to movement speed and inspect the transition into the next clip.
  - Use `WalkBiped` (with optional `left_knee`, `right_knee`, `left_elbow`, `right_elbow`, `pelvis`, `head`, `secondary_parts`), `RunBiped`, `Jump`, `Interact`, `SecondarySway`, and `IdleBreathe` (with `looping: false` on one-shot clips), plus Rhai `crossfade_anim_3d`, `play_anim_3d_layer`, and `set_bone_rotation_3d` for responsive runtime blending and aiming.
- **Mandatory 3-Pass Visual Inspection:**
  - Inspect `generate_model3d` with `preview: true` (`preview_mode: "turnaround"`, `1024x1024` 4-view sheet) for overall silhouette, proportions, and zero inside-out faces.
  - Use `preview_mode: "character_sheet"` when iterating on a character or lowering its triangle budget. Compare the front close-up and full front in the top row, then the profile and small three-quarter view in the bottom row. Check that the same features remain readable in the small view.
  - Inspect characters and hero props with `preview_mode: "closeup"` (`1024x1024` upper/front close-up) to verify eye/face decal sharpness, bangs/hair volume, and zero back-head decal leakage.
  - Inspect animated models with `preview_anim: "<clip>"` (`preview_mode: "anim_strip"` or `"anim_strip_dual"` for `2048x1024` front+side verification) and verify transitions in-game via `Animator3D`.

## 3. Spatial Alignment & Prop Placement (2D & 3D)

- Define an explicit coordinate grid and room metrics in scene coordinates before spawning walls, floors, furniture, or props.
- Use `snap_to_surface: true` (and optional `surface_offset`) when placing 3D props, trees, crates, and furniture so bottoms rest cleanly on floors/terrains/tables, and use `auto_collider3d: true` (or `"box"`/`"cylinder"`/`"capsule"`/`"sphere"`) so collider bounds match the real mesh/GLB dimensions.
- Use `scatter_entities` for foliage, rocks, crates, or decorative 2D/3D prop clusters with deterministic spacing (`min_spacing`, `seed`, `avoid_overlap: true`, `snap_to_surface: true`) instead of random overlapping coordinates.
- Run `inspect_scene_layout` (optionally with `grid_size`) after placing walls, props, or level rooms and fix every reported floating/sunken entity, overlapping pair, collider mismatch, or 2D `y_sort` issue (`passed: true`).
- Also inspect `screenshot` with `show_grid: true` and `show_colliders: true`:
  - wall and floor edges meet seamlessly with zero unintended seams or floating objects;
  - furniture colliders block only solid footprints, never corridors, doorways, or trigger zones;
  - interaction/door triggers overlap only the intended reachable zone around the object.

## 4. Top-Down Depth Sorting (`y_sort`) & Walk-Behind Occlusion

- Top-down characters, trees, desks, pillars, crates, and interactive props that the player can walk behind MUST share the same gameplay `layer` (for example `layer: 0`) so `y_sort` can compare them.
- Set `y_sort: true` on both the player and every tall/standee prop, and anchor visual bottoms with `pivot: [0.5, 0.0]` or `y_sort_offset`.
- Give furniture/tall props a **lower-footprint static collider** covering only the floor base, and verify in clean runtime screenshots walking both **above** (behind) and **below** (in front of) tall furniture.

## 5. Camera Framing & Aspect Ratios

- Configure `virtual_height` (and `virtual_width` for exact target aspect) on 2D `Camera`s and set `aspect_mode` deliberately (`"fit"` for framed rooms/pixel art, `"expand"` only when surrounding terrain covers extra width cleanly).
- Inspect `screenshot` captures at both 16:9 (`1280x720`) and a mismatched aspect ratio (`1600x720` or `1024x768`) to verify zero void gaps or cropped HUD widgets.

## 6. Sprite Craft, Motion, Cinematics & Audio

- Never ship placeholder solid-color rectangles or 1-frame sliding characters. Inspect every `generate_pixel_sprite` (`preview_scale: 4` or `8`) and `generate_art` output before placing it.
- When using `generate_art`, author multi-layer sprites with explicit `fill` (`solid` / `linear_gradient` / `radial_gradient`, never top-level `color` which `ArtLayer` ignores), `shading` (`cel`, `soft_bevel`, or `metallic`), `outline`, `texture`, or `inner_ao` instead of spawning flat single-color mask PNGs tinted via `Sprite2D.color`. Check `art_quality.warnings` from `generate_art` and `audit_slop.metrics.monochrome_2d_sprites`.
- Maintain 2D figure-ground readability and clear visual rules: keep pickups and actors distinct in value/outline from bright background discs (e.g. moons/suns), give 2D puzzles visible target indicators and rule/coupling cues between linked tiles, and confirm key 2D interactions trigger tangible gameplay feedback (`spawn_particle_burst`, entity tweens/scale/tilt, `SpriteAnimation`, or `camera_shake`) rather than only a startup UI fade.
- Give characters multi-frame `idle`, `walk`, and `action` clips, and give UI/transitions real motion:
  - On servers supporting `transition_ms`, `build_ui_screen` fades title menus in 200 ms, pause modals in 160 ms and dialogue boxes in 140 ms. Buttons ease into focus and respond to a press. Keep these defaults or tune the screen or individual elements. Use 0 for an intentional cut. Avoid stacking a second alpha tween on the same entrance. Offer `set_global("ui_reduced_motion", true)` to disable these built-in effects.
  - Test entering, dismissing and quickly reopening a modal while paused. Check keyboard focus, a short click and hidden controls. Use the `motion` checks in `rhai-and-testing.md` at 30 and 60 fps. Inspect the result visually for timing and readability.
  - UI panels support `gradient_bottom_color`, octagonal `chamfer` corners, and `ui_scale` tweening (`tween_ui(..., "ui_scale", ...)`), alongside `tween_ui_offset` / `tween_ui_alpha`.
  - Smooth scene & beat transitions use `fade_in` / `fade_out` / `fade_screen`, `wipe_screen`, `set_letterbox`, and declarative `cutscene_clear` -> `cutscene_camera_3d` / `cutscene_camera_2d` / `cutscene_fade` / `cutscene_letterbox` / `cutscene_wait` / `cutscene_event` -> `cutscene_play` (plus `set_camera_3d_pose` & `world_to_screen_3d` for world markers/prompts).
  - Animate 3D entities smoothly via `tween_entity` (`pos_z`, `rot_x`, `rot_y`, `scale_z`, `camera_fov`, `camera_target_x/y/z`, `light_intensity`), `camera_shake`, `transition_to_scene`, and particle bursts.
- Pair actions, footsteps, UI hovers/clicks, pickups, and ambience with `generate_sfx` / `generate_music` audio.

## 7. Closed-Loop Critique Gate (Mandatory, Max 3 Passes)

Never declare a build done after a single smoke run. Complete this verification gate:

1. Run `audit_slop`, `validate_project`, and `inspect_ui_layout` — fix every blocker (`passed: true`, zero `panel_overlaps`, zero asset/script errors).
2. Capture and visually inspect **Title / Menu**, **Gameplay with overlays** (`show_grid: true, show_colliders: true`), **Clean gameplay**, and **HUD / Dialogue / Modal states** (verifying no modal bleeds through or overlaps HUD).
3. Test gameplay flows in one compact `run_input_sequence` + `get_logs`, fix every visual or gameplay flaw found, re-save the scene, and re-verify (capping refinement loops at 2–3 passes).

## 8. Narrative Craft, Pacing Math & Full-Game Assembly (`set_story_bible`, `set_pacing_spec`, `simulate_pacing`)

Prevent AI prototypes from collapsing a planned 30–40 minute game into 4 boring minutes or a 2,000-line single-file script:

- **Story Bible & Titles (`set_story_bible` -> `story_bible.ron`)**:
  - Preserve an explicit user title verbatim with `title_from_user: true` when supported. For generated names, create at least five distinct `title_candidates` in the game's language. Draw one each from an action, a line of dialogue, an object, a rule and a consequence. Discard interchangeable genre phrases, numbered variants and reordered copies. Pick one candidate and give its `note` a specific moment the player can experience. Reassess after the first playable scene. Pass the selected title to the menu.
  - Write `premise`, `central_conflict`, `ending_hook` and three distinct tangible `grounded_details`. Let a concrete detail change what the player can do. For example, the only cassette holds a family recording. Recording a departure order on it secures a ride home. Keeping the recording means walking the flooded track. Bring the cost back in the ending. Invent details for this project.
  - Give each act a `name`, `summary`, `goal`, `obstacle`, `cost`, `core_verb` (player action) and `world_change` (what visibly changes next). Ask what makes each option tempting and what the player gives up. Show the difference in a route, a response, an available interaction or a later objective.
  - Bind `outcomes` to those changes. Use one for a linear act or one per mutually exclusive result. Give each a project-wide unique `id` and concrete `checks`. Prefer visible consequences alongside flags. Play every route with `expect_outcome` and revisit the world after the decision. For older servers use equivalent explicit assertions.
  - Give each speaker a `role`, a private need in `subtext` and specific `voice_rules`. Write a line that tries to get something from the player. Cover speaker labels and rewrite lines that could be swapped between characters. Run `audit_slop` in each dialogue scene and check links, speakers and repeated choice effects.
  - Enforce per-character `voice_rules`, `subtext`, and concise `max_words` (`<= 26` default); avoid AI-slop names (*Elara*, *Kaelen*, *Lyra*, *Aria*, *Zephyr*, *Orion*) and exposition dumps.
  - Wire conversations and objectives natively via `Interactable`, `Dialogue`, and `QuestTracker` components instead of ad-hoc globals and 60-word walls of text.
- **Playtime Math & Pacing Simulation (`set_pacing_spec` -> `pacing_spec.ron`, `simulate_pacing`)**:
  - Explicitly verify **traversal math** (`playable_span / move_speed` — never put a 10 m/s runner inside a 50 m island for a "40-minute" game), **combat TTK** (`enemy.hp / player_dps` — keep trash >= 0.75s, bosses >= 4.0s), and **economy Sources vs Sinks** (never start with `start_amount >= first_sink_cost` or let rewards cap out in the first third of the run).
  - Structure multi-minute runs into `>= 3` phases with alternating tension and recovery valleys (`tension_spread >= 0.20`), `>= 2` distinct `primary_verb` modes, and mid/late `rule_breaker` shifts.
  - Declare `progression_graph` (`start_scene`, `victory_flags`, `scenes` with `requires_flags`/`grants_flags`/`next_scenes`) and run `simulate_pacing` to confirm no scene or victory flag is unreachable by BFS and `estimated_median_minutes` matches `target_playtime_minutes`.
- **Vertical Slice -> Data Tables -> Multi-Scene Architecture**:
  - Ship and verify a complete 1-scene vertical slice (`verify_playtest` passing) BEFORE expanding to multiple acts/biomes.
  - Connect acts, hubs and endings via `transition_to_scene(...)`. Use a single `verify_playtest` session per route and assert the destination and consequences after each transition. `simulate_pacing(multi_scene_chain: [...])` loads each scene independently.
  - Keep enemy/item/wave/recipe tables in `data/*.ron` loaded via `load_ron("data/...")` instead of giant hardcoded arrays; keep `.rhai` scripts modular (`<= 500` target, `audit_slop` warns above `750` lines and flags broken `transition_to_scene` / `load_scene` targets).
