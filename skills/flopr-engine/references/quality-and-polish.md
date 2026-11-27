# Quality Bar, Spatial Craft, and Anti-Shortcut Rules

Follow every checklist below before calling any Flopr game complete. Never stop at the first "compiles and runs" prototype or leave visual, spatial, animation, or UI shortcuts unresolved.

## 1. Spatial Alignment & Prop Placement

- Define an explicit coordinate grid and room metrics in scene coordinates before spawning walls, floors, furniture, or props (for example tile size `16` or `32`, floor surface bounds, and wall heights).
- Align every prop cleanly to its floor, wall, table, or track anchor. Never place props with guessed floating offsets, unaligned gaps, or accidental overlap against adjacent props or boundaries.
- After building or editing any room or level, call `screenshot` with `show_grid: true` and `show_colliders: true` and inspect the returned image (or the saved PNG via your image-viewing tool). Check that:
  - wall and floor edges meet seamlessly with zero unintended seams or floating objects;
  - furniture colliders block only solid footprints, never corridors, doorways, or trigger zones;
  - interaction/door triggers overlap only the intended reachable zone around the object.

## 2. Top-Down Depth Sorting (`y_sort`) & Walk-Behind Occlusion

- Top-down characters, trees, desks, pillars, crates, and interactive props that the player can walk behind MUST share the same gameplay `layer` (for example `layer: 0`) so `y_sort` can compare them; putting furniture on a higher layer breaks `y_sort` and makes the player walk either always in front or always behind.
- Set `y_sort: true` on both the player and every tall/standee prop.
- Anchor visual bottoms cleanly using either:
  - `pivot: [0.5, 0.0]` (bottom-center) on standee sprites so `transform.position[1]` is the floor contact line, or
  - `y_sort_offset` equal to the local Y offset of the sprite's foot/base contact line relative to its `pivot`.
- Give furniture/tall props a **lower-footprint static collider** (`collider2d.offset` pushed downward toward the base and small `half_extents`) covering only the floor base, leaving the upper sprite area walkable so the player visibly passes **behind** the upper half when above its baseline and **in front** when below its baseline.
- Mandatory verification during playtesting: move the character both **above** (behind) and **below** (in front of) at least one tall prop, capture clean `screenshot` frames at both positions, and inspect them visually to confirm proper occlusion.

## 3. Camera Framing & Aspect Ratios

- Configure `virtual_height` (and `virtual_width` for exact target aspect, such as `[640, 360]` or `[480, 270]` for pixel-art games) on the active `Camera`.
- Set `aspect_mode` deliberately:
  - Use `"fit"` for crisp framed rooms/scenes or pixel-art games where stretching, clipping, or exposing off-map void on ultra-wide/fullscreen monitors is unacceptable (`"fit"` renders pure-black letterbox/pillarbox bars and anchors UI inside the safe `fit` rect).
  - Use `"expand"` only when surrounding tilemaps/backgrounds cover extra aspect width cleanly without exposing empty void.
- Inspect `screenshot` captures at both standard 16:9 (e.g. `1280x720`) and a mismatched aspect ratio (e.g. `1600x720` ultra-wide or `1024x768`) to confirm zero unwanted borders, cropped HUD widgets, or clipped camera edges.

## 4. Sprite Craft & Animation Polish

- Never ship placeholder solid-color rectangles or crude 2-primitive blocks for playable characters, enemies, props, or key UI icons. Use `generate_pixel_sprite` (for pixel-art) or `generate_art` (for stylized HD sprites) with deliberate cohesive palettes, shading, highlights, and `auto_outline` / `selective_outline`.
- Always pass `preview_scale: 4` or `8` to `generate_pixel_sprite` and inspect the returned preview image or saved `preview_path` PNG before wiring the asset into the scene. Regenerate or refine if silhouette, readability, proportions, or palette contrast look muddy or flat.
- Build real multi-frame animation clips rather than rigid 1-frame sliding:
  - Characters need distinct `idle` (subtle breathing/bobbing), directional or mirrored `walk` cycle with clear leg/arm/body alternation, and `action`/`interact` feedback frames where relevant.
  - Interactive scene objects (lamps, monitors, beacons, switches, doors, water, dust motes) should have animated clips, shader/light pulsing, particle bursts, or `anim_player` / `tween` feedback.
- Pair visual actions, footsteps, UI hovers/clicks, pickups, and scene ambience with `generate_sfx` / `generate_music` audio.

## 5. Menu & HUD Craft

- Set a clean project-wide typography baseline early via `set_project_settings` (`default_font` to a bundled project font or `"system"`, plus `ui_reference_size: [1280.0, 720.0]`). Never rely on bare raw bitmap fallback text for main menus or stylized dialogue unless intentionally retro-chunky.
- Never build a menu out of plain flat rectangles stacked on a static void. Give title/pause/settings screens:
  - a composed atmospheric backdrop (layered environment, subtle animated lighting, drifting particles, or camera motion);
  - structured `Panel` containers using `corner_radius`, `border_width` + `border_color`, subtle `shadow_color` + `shadow_offset`, or custom `texture` + `nine_slice`;
  - clear typographic hierarchy (subtitle, styled title with `shadow_color`/`shadow_offset`, crisp button contrast, subtle footer hints);
  - tactile `Button` polish (`hover_color`, `pressed_color`, `border_color`/`border_width`, `corner_radius`), hover sound + accent/slide animation via `is_ui_hovered` + `set_ui_color`/`set_ui_offset`, plus full mouse AND keyboard/gamepad focus support;
  - intentional focus ring styling (`show_focus_ring: false` when custom hover/selected bars already indicate selection, or tuned `focus_color`).
- Verify menu and dialog legibility with `screenshot` and inspect the rendered image, testing hover/focus visual states and checking text never overflows or clips panels.

## 6. Iterative Visual Critique Loop (Mandatory)

Never declare a build done after a single smoke run. Complete this critique cycle after scene, UI, and script assembly:

1. Capture and inspect the **Title / Menu** screen with `screenshot` — critique typography, contrast, margins, focus highlight, and backdrop composition.
2. Capture and inspect **Gameplay with overlays** (`show_grid: true, show_colliders: true`) — verify prop alignment, room bounds, trigger placement, and lower-footprint furniture colliders.
3. Capture and inspect **Clean gameplay** (`show_colliders: false, show_grid: false`) at runtime — walk near walls and both behind and in front of furniture to verify `y_sort` occlusion, lighting readability, and sprite animations.
4. Capture and inspect **HUD / Dialogue / Overlay states** — verify text wrapping, `visible_chars` typewriter readability, contrast shadows, and safe margins across aspect ratios.
5. Check `get_logs` — confirm zero script, audio, asset, or engine errors/warnings, fix every visual or gameplay flaw found, re-save the scene, and re-verify changed states.
