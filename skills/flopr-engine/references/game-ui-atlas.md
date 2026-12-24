# Authentic Game UI Reference Atlas

Practical visual grammar and concrete FloprEngine recipes across six game genre families. Use this atlas to design unmistakable game UI grounded in genre heritage instead of generic web/SaaS templates.

All colors below are sRGB `[r, g, b, a]` in `[0.0..1.0]` (matching FloprEngine RON and MCP schemas).

## Non-Negotiable Anti-Slop Rules

Reject these patterns immediately when designing game UI:
- Generic indigo-violet gradients (`#4F46E5 -> #7C3AED`) with glowing white pill buttons.
- Purposeless frosted glassmorphism cards stacked on top of bright gameplay scenes.
- Identical `rounded-2xl` centered SaaS dashboards with uniform drop shadows and padding.
- Unmotivated neon cyan borders around fantasy, cozy, historical, or horror interfaces.
- Proportional digits for live HP, ammo, score, speed, or timer counters (causes horizontal jitter).
- Tiny low-contrast body text (`< 4.5:1` contrast) floating directly over noisy backgrounds with neither `text_shadow` nor `text_outline`.
- Walls of generic chrome covering the center 60% of the viewport during active play.

Rules that immediately make UI feel authored:
- Pick one strong material metaphor per game (printed dossier, brass dial, phosphor CRT, cut paper, helmet glass, chalked slate).
- Anchor HUD elements to viewport edges (`top_left`, `bottom_center`, `top_right`) or directly into 3D space (`world_anchor_3d` / `world_anchor_entity`).
- Pair structural typography with deliberate contrast: uppercase tracked section headers (`letter_spacing: 1.5..4.0`) over clean crisp values with `tabular_nums: true`.
- Give bars physical weight with `trail_value` (damage lag), `segments` (discrete pips or notches), and optional `slant_deg` (dynamic forward momentum).
- Respond to every combat/pickup/input beat with short micro-interactions: `ui_punch_scale`, `ui_shake`, and `ui_flash` (typically `0.10..0.22s`).

---

## 1. RPG / JRPG / CRPG

Landmark references:
- **Persona 5 / Metaphor: ReFantazio**: High-energy diagonal slabs, ink black + signal crimson + paper off-white, bold rotated/slanted geometry, aggressive negative space, kinetic state flips.
- **Disco Elysium**: Editorial vertical column pinned to the right edge, paper cream body on dark ink, razor-thin accent rules, tracked uppercase speaker headers, generous reading measure.
- **Baldur's Gate 3**: Ornate brass-rimmed dark obsidian frames, restrained filigree dividers, clear iconography separating action bars from log readouts.
- **Elden Ring**: Minimal floating serif labels, hairline gold rules, stark black scrims only on modal transitions, near-total viewport silence during exploration.

FloprEngine recipe (`editorial_dialogue` preset + bespoke combat meters):
- Palette:
  - Ink backing: `[0.06, 0.055, 0.065, 0.94]` (`#0F0E11`)
  - Paper body text: `[0.93, 0.90, 0.83, 1.0]` (`#EDE6D4`)
  - Vermilion accent: `[0.84, 0.19, 0.16, 1.0]` (`#D63029`)
  - Aged brass rule: `[0.76, 0.62, 0.34, 1.0]` (`#C29E57`)
- Geometry & type:
  - Sharp panels (`corner_radius: 0.0`, `chamfer: 0.0` or `chamfer: 4.0` on JRPG callouts), `border_width: 1.0`.
  - Speaker header with `letter_spacing: 2.5`, uppercase, accent color.
  - Dialogue body with `wrap: true`, generous horizontal padding, `text_shadow: { offset: [0, 1], color: [0, 0, 0, 0.7] }`.
  - Combat HP/SP bars: `slant_deg: 18.0`, `trail_value` in warm cream `[0.96, 0.90, 0.78, 0.88]`, `segments: 0` or `segments: 4` for SP blocks.
- Juice: `ui_punch_scale("ChoiceBtn", 1.08, 0.12)` on hover/confirm, `ui_flash("PartyHp", [0.95, 0.2, 0.18, 0.9], 0.16)` on hit.

---

## 2. Shooters / Tactical / Sci-Fi / Diegetic

Landmark references:
- **Dead Space**: True diegetic gauges mounted onto the rig/world; zero floating HUD boxes.
- **Metroid Prime**: Curved visor framing at screen edges, muted steel-teal readouts, clean reticle feedback, quiet ambient telemetry.
- **Half-Life 2**: Translucent warm amber numeric blocks tucked low at left/right corners; zero decorative box clutter.
- **Titanfall 2**: Crisp chamfered micro-brackets, stark white + tactical amber warnings, high-speed numeric updates.
- **Returnal**: Ultra-thin horizontal integrity bar with trailing damage lag, clean white outlined glyphs, minimal corner compass/ammo.

FloprEngine recipe (`tactical_visor` and `diegetic_prompt` presets):
- Palette:
  - Visor slate: `[0.07, 0.10, 0.12, 0.78]` (`#121A1F`)
  - Tactical steel border: `[0.38, 0.48, 0.52, 0.9]` (`#617A85`)
  - Phosphor readout: `[0.84, 0.93, 0.91, 1.0]` (`#D6EDE8`)
  - Hazard amber: `[0.95, 0.63, 0.16, 1.0]` (`#F2A129`)
  - Critical red: `[0.90, 0.24, 0.20, 1.0]` (`#E63D33`)
- Geometry & type:
  - `chamfer: 8.0..12.0`, `border_width: 1.5`, zero `corner_radius`.
  - Ammo/velocity/distance counters MUST set `tabular_nums: true` and `letter_spacing: 1.2`.
  - Integrity/shield bars: `slant_deg: 12.0`, `segments: 8..10`, `trail_value` lagging damage.
  - World prompts: `UiKind::Keycap` with `world_anchor_entity: "Interactable01"` and `world_anchor_offset: [0.0, 1.4, 0.0]`; automatically culled behind camera.
- Juice: `ui_shake("AmmoCounter", 4.0, 0.12)` on empty click; `ui_flash("ShieldBar", [0.95, 0.63, 0.16, 0.9], 0.18)` on break.

---

## 3. Horror / Analog / Survival

Landmark references:
- **Signalis**: Cold archival gray + dried crimson + stark monochrome labels, industrial CRT borders, oppressive typographic restraint.
- **Silent Hill / Resident Evil**: Bare inventory grids on near-black velvet scrims, clinical off-white type, heartbeat-style status colors (fine/caution/danger).
- **Alien: Isolation**: Thick phosphor green/amber terminal bezels, hard 1px scanline dividers, uppercase bracketed system commands.
- **Subnautica**: Clean crisp technical cyan-white only where underwater instrumentation justifies it, high contrast against deep sea darkness.
- **Darkwood**: Raw stained-paper scraps, charcoal borders, zero shiny UI polish.

FloprEngine recipe (`analog_terminal` preset):
- Palette (Amber CRT):
  - Tube black: `[0.04, 0.035, 0.025, 0.94]` (`#0A0906`)
  - Phosphor amber: `[0.94, 0.64, 0.18, 1.0]` (`#F0A32E`)
  - Dim amber border: `[0.46, 0.31, 0.09, 0.95]` (`#754F17`)
  - Alert rust: `[0.82, 0.25, 0.14, 1.0]` (`#D14024`)
- Alternate Palette (Green Phosphor):
  - Tube black: `[0.025, 0.045, 0.03, 0.94]`
  - CRT green: `[0.45, 0.92, 0.48, 1.0]`
  - Muted bezel: `[0.18, 0.38, 0.20, 0.95]`
- Geometry & type:
  - `corner_radius: 0.0`, `chamfer: 0.0`, `border_width: 1.5`.
  - Bracketed headers (`[ SYS // SECTOR 04 ]`) with `letter_spacing: 2.0`.
  - Status telemetry with `tabular_nums: true`, `text_shadow: { offset: [0, 0], color: [0.94, 0.64, 0.18, 0.35] }` for subtle phosphor bloom.
  - Signal/power meter: `segments: 12`, `slant_deg: 0.0`.
- Juice: brief `ui_shake("TerminalPanel", 2.5, 0.15)` + `ui_flash` on fault/static spike. Avoid bouncy spring scales in dread scenes.

---

## 4. Roguelikes / Deckbuilders / Strategy

Landmark references:
- **Hades**: Sharp beveled obsidian-bronze frames, punchy gold-crimson state accents, instant clarity on boon/health numbers.
- **Slay the Spire**: Distinct color coding per card class, immediate cost badges in top-left corners, unmistakable end-turn button contrast.
- **Balatro**: Tactile high-contrast playing card surfaces, explosive punch-scale & color-flash feedback on every scoring trigger.
- **Into the Breach**: Razor-clean tactical grid callouts, zero ornamental fluff, instant readable threat previews.
- **Factorio / Frostpunk**: Dense steel-framed telemetry bars with `tabular_nums`, clear segmented capacity gauges, restrained warm/cool temperature coding.
- **Inscryption**: Diegetic tabletop ink/wood/bone props with zero modern digital chrome.

FloprEngine recipe (`roguelike_card_bar` preset):
- Palette:
  - Obsidian tray: `[0.08, 0.08, 0.10, 0.88]` (`#14141A`)
  - Aged gold trim: `[0.84, 0.67, 0.28, 1.0]` (`#D6AB47`)
  - Bone text: `[0.95, 0.92, 0.85, 1.0]` (`#F2EBD9`)
  - Ember highlight: `[0.88, 0.32, 0.22, 1.0]` (`#E05238`)
- Geometry & type:
  - Compact bottom-center tray with 3-5 chamfered ability cards (`chamfer: 6.0`).
  - Each slot pairs a `UiKind::Keycap` hotkey (`1`, `2`, `3`, `4`) with crisp verb text and cost/cooldown `tabular_nums`.
  - Use `border_width: 1.5` colored per school/type (strike crimson, guard steel, arcane ochre).
- Juice: `ui_punch_scale("CardSlot1", 1.18, 0.14)` on trigger; `ui_flash("ScoreLabel", [0.98, 0.84, 0.28, 1.0], 0.16)` on combo.

---

## 5. Platformers / Metroidvania / Action

Landmark references:
- **Hollow Knight**: Ornate monochrome ivory/charcoal vessel pips, zero rectangular HUD box backing, world breathing around sparse corner glyphs.
- **Celeste**: Zero permanent HUD clutter; crisp outlined numbers pop in only when relevant and exit cleanly.
- **Cuphead**: Period-authentic ink-outlined shapes, warm vintage paper tints, playful squash/stretch hits.
- **Tunic**: In-world illustrated manual layout, crisp iconic bars with zero prose clutter.
- **Hyper Light Drifter**: Silent neon-free stark geometric health pips with instantaneous hit-flash and zero text boxes.
- **Zelda: BotW / TotK**: Pure translucent floating bars and stamina wheels anchored near the character (`world_anchor_entity`), whisper-quiet off-white typography with hairline drop shadow.

FloprEngine recipe (`minimal_action_hud` preset):
- Palette:
  - Background panel: fully transparent `[0.0, 0.0, 0.0, 0.0]`, `border_width: 0.0`!
  - Health fill: `[0.86, 0.22, 0.20, 1.0]` (`#DB3833`)
  - Damage lag trail: `[0.96, 0.91, 0.78, 0.90]` (`#F5E8C7`)
  - Stamina fill: `[0.34, 0.82, 0.56, 1.0]` (`#57D18F`)
  - Track dark backing: `[0.07, 0.07, 0.09, 0.82]` (`#121217`)
  - Crisp text: `[0.97, 0.96, 0.93, 1.0]` with `text_outline: { width: 1.5, color: [0.04, 0.04, 0.06, 0.92] }`
- Geometry & type:
  - Primary HP bar: `slant_deg: 18.0`, `segments: 5`, `trail_value` updated via `set_ui_progress_trail`.
  - Thin stamina bar tucked directly underneath, `slant_deg: 18.0`, `segments: 0`.
  - Floating numeric counter with `tabular_nums: true`.
  - Compact `Keycap` ability hint (`Space`, `Shift`, `E`) pinned near bottom corner.
- Juice: `ui_shake("ActionHpBar", 5.0, 0.16)` + `ui_flash("ActionHpBar", [1.0, 0.92, 0.85, 0.95], 0.10)` on player damage.

---

## 6. Sims / Cozy / Unique

Landmark references:
- **Outer Wilds**: Friendly analog aerospace instrumentation, warm cream + rust orange + muted teal dials, hand-crafted clear diagram feel.
- **Papers, Please**: Bureaucratic stamped paper forms, drab olive-gray ink, heavy border dividers, unmistakable tactile desk metaphor.
- **Return of the Obra Dinn**: Stark 1-bit dithering, crisp antique serif typography, rigid book-plate layouts.
- **Hypnospace Outlaw**: Authentic retro OS bevels, intentional period palettes, tactile window chrome.
- **Stardew Valley**: Warm parchment panels (`#F5E6C8`), umber wooden borders (`#5A3B22`), dark walnut text (`#352315`), readable icons.
- **Animal Crossing**: Rounded cream speech balloons, friendly high-contrast charcoal ink, warm leaf/sky accents.
- **Citizen Sleeper**: Editorial flat dice/clock layout on deep slate-ink, crisp geometric rings and vertical rhythm bars.

FloprEngine recipe (`cozy_parchment_menu` preset):
- Palette:
  - Parchment surface: `[0.94, 0.88, 0.76, 0.98]` (`#F0E0C2`)
  - Umber border: `[0.38, 0.25, 0.15, 1.0]` (`#614026`)
  - Walnut ink text: `[0.20, 0.13, 0.08, 1.0]` (`#332114`)
  - Warm ochre button: `[0.84, 0.69, 0.44, 1.0]` (`#D6B070`)
  - Moss accent: `[0.34, 0.54, 0.30, 1.0]` (`#578A4D`)
- Geometry & type:
  - `corner_radius: 4.0`, `border_width: 2.0`, subtle warm drop shadow (`shadow_color: [0.12, 0.08, 0.04, 0.40]`, `shadow_offset: [0.0, 4.0]`).
  - Keep title generous with `letter_spacing: 1.5`, crisp horizontal ink divider rule, tactile hover darkening on buttons.
  - Zero black-glass neon glow.
- Juice: gentle `ui_punch_scale("StartBtn", 1.06, 0.14)` on click/confirm.

---

## FloprEngine Quick Primitive Checklist

| Visual Need | Field / Kind | Notes |
| --- | --- | --- |
| Tactile key prompt | `UiKind::Keycap` | Outer border, 3px recessed lip, centered `key`, optional right `label`. |
| World-space floating prompt | `world_anchor_3d` / `world_anchor_entity` + `world_anchor_offset` | Projected in `Mode3D` via `world_to_screen_3d`; auto-culled behind camera. |
| Anti-jitter numeric counter | `tabular_nums: true` | Uniform max digit advance across `'0'..='9'`, centered in cell. |
| Tracked uppercase headers | `letter_spacing: 1.5..3.5` | Extra horizontal tracking in logical px. |
| Text readability over busy art | `text_shadow` / `text_outline` | Use 8-dir outline for borderless action HUDs; subtle shadow on panels. |
| Damage lag / rally bar | `ProgressBar.trail_value` + `trail_color` | Normalized `0.0..=1.0`; drawn between `value/max` and `trail_value`. |
| Notched / pipped bars | `ProgressBar.segments` | `0` smooth, `> 1` crisp slanted/vertical dividers. |
| Angled action bars | `ProgressBar.slant_deg` | Clamped `-35.0..=35.0` degrees horizontal shear. |
| Instant Rhai juice | `ui_punch_scale`, `ui_shake`, `ui_flash`, `set_ui_progress_trail` | Respects `ui_reduced_motion` global automatically. |

## Built-In `build_ui_screen` Presets

- Classic (kept for compatibility): `hud_minimal`, `dialogue_box`, `quest_hud`, `title_menu`, `pause_modal`
- Genre-authentic: `diegetic_prompt`, `tactical_visor`, `analog_terminal`, `editorial_dialogue`, `minimal_action_hud`, `cozy_parchment_menu`, `roguelike_card_bar`
