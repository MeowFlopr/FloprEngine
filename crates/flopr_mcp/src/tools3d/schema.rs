use serde_json::{Value, json};

pub(crate) fn tool_definition_generate_model3d() -> Value {
    json!({
        "name": "generate_model3d",
        "description": "Procedurally build a multi-part 3D model and export binary glTF 2.0 (.glb). Works standalone without an open game project (accepts absolute path, optional output_dir, or saves under FloprExports/models). Primary workflow for characters, stylized mascots, creatures, and custom hero assets: pass 'script' or 'script_file' (.model3d.rhai programmable bmesh-style Rhai DSL with variables, loops, loft, shell, ribbon, subdiv_cube.deform, extrude_2d, bevel_box, bevel_cylinder, mesh_vf/mesh_vfu, raycast project_poly/project_stroke, cel_mat/clay_mat/ink_mat/mat, analytical bind_weights, and bone animation). Also supports declarative JSON/RON specs (BevelBox, BevelCylinder, PanelFrame, OpticLens + Bevel for crisp hard-surface props, Surface Nets SDF with MaterialZone/PaintZone, SectionLoft, Lathe, PBR maps, contact AO, decals, skeleton skinning).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Output .glb path (project-relative, absolute, or filename with optional output_dir)" },
                "output_dir": { "type": "string", "description": "Optional base directory for relative output paths (works with or without an open project)." },
                "script": { "type": "string", "description": "Recommended for 3D characters, creatures, and hero assets: Rhai 3D modeling script (.model3d.rhai DSL with v3, math/curves, loft, shell, ribbon, sweep, branch_loft, subdiv_cube, extrude_2d, bevel_box, bevel_cylinder, mesh_vf/mesh_vfu, project_poly, project_stroke, .subdivide/.solidify/.crease_normals/.weld/.bend/.taper, .uv_planar/.uv_cylindrical/.uv_box/.uv_rect, cel_mat/clay_mat/ink_mat/mat with pixel_art, analytical bind_weights, and bone animation)." },
                "script_file": { "type": "string", "description": "Path to a .model3d.rhai modeling script file (project-relative or absolute)." },
                "spec_files": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "Ordered project-relative RON sources. First file is the base Model3DSpec. Later fragments add materials, skeleton, parts and animations. Use in place of inline model fields or spec_ron." },
                "role":{"type":"string","enum":["character","key_prop","environment"],"description":"Defaults to a featured prop for new inline recipes. Use character for actors. Check model_quality and inspect_models after placing."},
                "character": { "type": "boolean", "description": "Set true for playable characters and NPCs. Saves the editable spec by default, marks the exported GLB for audit and reports character_quality." },
                "spec_ron": { "type": "string", "description": "Optional Model3DSpec in RON format instead of JSON fields" },
                "name": { "type": "string" },
                "resolution": { "type": "integer" },
                "target_triangles": { "type": "integer", "description": "Optional soft budget for exported triangles, including repeats and mirrors." },
                "smooth_iterations": { "type": "integer" },
                "bake_ao": { "type": "boolean" },
                "ao_mode": { "type": "string", "enum": ["Auto", "Fast", "Quality", "Off"], "description": "Cross-part contact AO mode (Auto uses Fast 8-ray contact AO on characters)" },
                "anchor_to_ground": { "type": "boolean", "description": "Shift root parts so assembled model bottom_y aligns to 0.0" },
                "world_coords": { "type": "boolean", "description": "Author part positions and pivots in unified model space; automatically converts child positions to parent-relative glTF node translations" },
                "palette": { "type": "string" },
                "skeleton": { "type": "array", "description": "Optional skeletal bones [{ name, parent, head: [x,y,z], tail: [x,y,z], radius }] for glTF skinning" },
                "auto_rig": { "type": "boolean", "description": "When using HumanoidBody without a manual skeleton, auto-generate a standard 19-bone humanoid rig and topological skin_bind" },
                "materials": { "type": "object", "description": "Map of material key -> { color, metallic, roughness, clearcoat, clearcoat_roughness, subsurface, subsurface_color, sheen, edge_wear, cavity_strength, emissive, emissive_strength, pattern, pattern_color, pattern_scale, pattern_amount, texture_path, decals, unlit, toon_steps, diffuse_wrap, rim_strength, rim_color, shadow_color, outline_width, outline_color, alpha_mode, alpha_cutoff, double_sided }. Decals on the same material can target independent part-local Front, FrontSpherical, Back, Left, Right and Top projections." },
                "parts": { "type": "array", "description": "Array of parts { name, parent, attach, pivot, position, rotation_deg, scale, material, uv_projection, resolution, detail_weight, modifiers, repeat, mirror_copy, skin_bind, geometry }" },
                "animations": { "type": "object", "description": "Map of clip name -> { duration, looping, tracks, preset }" },
                "save_spec": { "type": "boolean" },
                "preview": { "type": "boolean" },
                "preview_mode": { "type": "string", "enum": ["turnaround", "single", "closeup", "head_sheet", "character_sheet", "character_sheet_full", "anim_strip", "anim_strip_dual"], "description": "Use character_sheet (2x2), character_sheet_full (3x2 with side head closeup and back view), or head_sheet (front/profile/3-4/back head closeups). Passing reference_path composes a 3x2 sheet with the reference image side-by-side." },
                "reference_path": { "type": "string", "description": "Optional path to a reference image (PNG/JPEG, project-relative or absolute) composited side-by-side into the preview sheet for direct visual comparison." },
                "preview_anim": { "type": "string", "description": "Clip name to render as an animation strip. In closeup and character_sheet, uses the clip's first pose." },
                "preview_dual_angle": { "type": "boolean", "description": "Render 4x2 dual-angle (front 3/4 + side) animation strip" },
                "preview_tonemap": { "type": "string", "enum": ["agx", "aces", "neutral", "reinhard", "none"], "description": "Optional preview tonemap override (defaults to agx in studio preview)" },
                "preview_toon_steps": { "type": "integer", "description": "Optional cel-shading toon_steps override during preview render" },
                "preview_diffuse_wrap": { "type": "number", "description": "Optional soft Clay/Vinyl diffuse_wrap override (0..1) during preview render" },
                "preview_rim_strength": { "type": "number", "description": "Optional Fresnel rim_strength override during preview render" },
                "preview_outline_width": { "type": "number", "description": "Optional inverted-hull outline_width override during preview render" },
                "preview_path": { "type": "string" }
            },
            "required": ["path"]
        }
    })
}

pub(crate) fn mesh_schema(nullable:bool)->Value {
    let mut schema=json!({"type":"object","properties":{
        "kind":{"type":"string","enum":["cube","plane","pyramid","sphere","capsule","cylinder","cone","torus","asset","gltf","glb"]},
        "color":{"type":"array","items":{"type":"number"},"minItems":3,"maxItems":4},"unlit":{"type":"boolean"},
        "asset_path":{"type":["string","null"],"description":"Project-relative GLB. Implies asset kind."},
        "submesh":{"type":"integer","minimum":0},"cast_shadows":{"type":"boolean"},"receive_shadows":{"type":"boolean"}
    }});
    if nullable { schema["type"]=json!(["object","null"]); }
    schema
}

pub(crate) fn engine_api_3d_section() -> Value {
    json!({
        "spawn_entity_3d_fields": {
            "mesh": { "kind": "cube|plane|pyramid|sphere|capsule|cylinder|cone|torus|asset|gltf|glb", "color": "[r, g, b, a]", "unlit": "bool", "asset_path": "string|null", "submesh": "u32", "cast_shadows": "bool", "receive_shadows": "bool" },
            "terrain3d": { "preset": "flat|rolling_hills|alpine_valley|island|canyon|mesa", "width": "f32", "depth": "f32", "height_scale": "f32", "resolution_x": "u32 (4..192)", "resolution_z": "u32 (4..192)", "seed": "u32", "noise_frequency": "f32", "octaves": "1..8", "uv_tile": "f32", "flatten_zones": "[{ center: [x, z], radius, height, blend }]", "low_color": "[r,g,b]", "mid_color": "[r,g,b]", "slope_color": "[r,g,b]", "high_color": "[r,g,b]", "cast_shadows": "bool", "receive_shadows": "bool", "collider": "bool (auto TriMesh physics collider)" },
            "material3d": { "base_color": "[r, g, b, a]", "albedo_texture": "string|null", "metallic": "0..1", "roughness": "0.04..1", "clearcoat": "0..1", "clearcoat_roughness": "0.04..1", "subsurface": "0..1", "subsurface_color": "[r, g, b]", "sheen": "0..1", "metallic_roughness_texture": "string|null", "normal_texture": "string|null", "normal_scale": "f32", "ao_texture": "string|null", "ao_strength": "f32", "emissive": "[r, g, b]", "emissive_strength": "f32", "emissive_texture": "string|null", "alpha_mode": "opaque|mask|blend", "alpha_cutoff": "f32", "double_sided": "bool", "unlit": "bool", "uv_scale": "[u, v]", "uv_offset": "[u, v]", "pattern": "none|grass|stone|brick|wood|metal|sand|snow|cobble|grid", "pattern_scale": "f32", "pattern_strength": "f32 (0..2 normal relief)", "toon_steps": "u8 (0=PBR/Clay, 2..16=cel)", "diffuse_wrap": "f32 (0..1, soft Clay/Vinyl wrap lighting when toon_steps<=1)", "rim_strength": "f32", "rim_color": "[r, g, b]", "shadow_color": "[r, g, b]|null", "outline_width": "f32", "outline_color": "[r, g, b]" },
            "light3d": { "kind": "directional|point|spot|area", "color": "[r, g, b]", "intensity": "f32", "range": "f32", "inner_cone_deg": "f32", "outer_cone_deg": "f32", "width": "f32 (area)", "height": "f32 (area)", "double_sided": "bool (area)", "cast_shadows": "bool (sun, spot, point)", "shadow_bias": "f32", "volumetric": "f32 (spot/sun god-rays)", "enabled": "bool" },
            "billboard3d": { "size": "[w, h]", "color": "[r, g, b, a]", "texture": "string|null", "pixel_art": "bool", "cylindrical": "bool", "unlit": "bool" },
            "particles3d": { "emitting": "bool", "one_shot": "bool", "rate": "f32", "max_particles": "u32", "lifetime": "[min, max]", "speed": "[min, max]", "spread_deg": "f32", "direction": "[x,y,z]", "gravity": "[x,y,z]", "size_start": "f32", "size_end": "f32", "color_start": "[r,g,b,a]", "color_end": "[r,g,b,a]", "local_space": "bool" },
            "animator3d": { "current_clip": "string", "playing": "bool", "looping": "bool", "speed": "f32" },
            "collider3d": { "shape": "box|sphere|capsule|cylinder|trimesh", "half_extents": "[hx, hy, hz]", "radius": "f32", "half_height": "f32", "offset": "[x, y, z]", "is_static": "bool", "is_trigger": "bool", "ccd": "bool", "restitution": "f32", "friction": "f32", "layer": "u32", "mask": "u32" },
            "rigidbody3d": { "body_type": "dynamic|static|kinematic", "gravity_scale": "f32", "linear_damping": "f32", "angular_damping": "f32", "mass": "f32", "max_speed": "f32", "lock_rotation": "[bool, bool, bool]" },
            "character3d": { "radius": "f32", "half_height": "f32", "max_slope_deg": "f32", "step_height": "f32", "skin_width": "f32", "ground_snap": "f32", "enabled": "bool" },
            "camera_3d_extras": { "mode": "perspective3d", "fov_deg": "f32", "target": "[x, y, z]", "near": "f32", "far": "f32", "use_transform_rotation": "bool" },
            "spatial_spawn_options": { "snap_to_surface": "bool (snap world bottom onto static surface below or y=0)", "surface_offset": "f32", "auto_collider3d": "bool | 'box'|'sphere'|'cylinder'|'capsule'|'trimesh'" }
        },
        "env3d_fields": env3d_fields_docs(),
        "model3d": model3d_api_docs()
    })
}

fn env3d_fields_docs() -> Value {
    let entries: &[(&str, &str)] = &[
        ("preset", "optional studio|daylight|stylized|scifi|golden_hour|noir|neon_club (applied before individual overrides)"),
        ("sky_mode", "procedural|gradient|solid_color|hdri"),
        ("hdri_path", "optional .hdr (Radiance RGBE) or panorama image path for IBL & sky"),
        ("hdri_rotation_deg", "f32"),
        ("sky_top_color", "[r, g, b]"),
        ("sky_horizon_color", "[r, g, b]"),
        ("sky_ground_color", "[r, g, b]"),
        ("sun_direction", "[x, y, z]"),
        ("sun_color", "[r, g, b]"),
        ("sun_intensity", "f32"),
        ("ambient_intensity", "f32"),
        ("ibl_intensity", "f32"),
        ("fog_enabled", "bool"),
        ("fog_color", "[r, g, b]"),
        ("fog_density", "f32"),
        ("fog_start", "f32"),
        ("fog_end", "f32"),
        ("fog_height_falloff", "f32"),
        ("fog_base_height", "f32"),
        ("volumetric_intensity", "f32"),
        ("volumetric_anisotropy", "f32 (-0.85..0.92)"),
        ("volumetric_steps", "u32 (8..48)"),
        ("dof_enabled", "bool"),
        ("dof_focus_distance", "f32"),
        ("dof_focus_range", "f32"),
        ("dof_bokeh_radius", "f32 (0..24)"),
        ("grade_temperature", "f32 (-1..1)"),
        ("grade_tint", "f32 (-1..1)"),
        ("grade_saturation", "f32 (0..3)"),
        ("grade_contrast", "f32 (0.2..3)"),
        ("grade_lift", "[r, g, b]"),
        ("grade_gamma", "[r, g, b]"),
        ("grade_gain", "[r, g, b]"),
        ("film_grain", "f32 (0..0.4)"),
        ("exposure", "f32"),
        ("tonemap", "agx|aces|neutral|reinhard|none"),
        ("shadows_enabled", "bool"),
        ("shadow_distance", "f32"),
        ("shadow_bias", "f32"),
        ("cloud_coverage", "f32 (0..1 procedural clouds in Procedural sky)"),
        ("cloud_speed", "f32 (cloud drift speed)"),
        ("horizon_haze", "f32 (0..1 atmospheric horizon scatter)"),
    ];
    let map: serde_json::Map<String, Value> = entries
        .iter()
        .map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string())))
        .collect();
    Value::Object(map)
}

fn model3d_api_docs() -> Value {
    json!({
        "tool": "generate_model3d",
        "rhai_script_mode": {
            "summary": "Primary recommended path for 3D characters, mascots, organic creatures, and custom hero models: pass 'script' or 'script_file' (.model3d.rhai). Right-handed Y-up meters (+Y up, +Z front, +X character left).",
            "conventions": {
                "types": "Numeric arguments accept both int (i64) and float (f64). Vector arguments accept v3(x,y,z) or [x,y,z]. Array-or-scalar arguments (ribbon widths/thicknesses, project_stroke half_widths) accept either a single number or an array of numbers.",
                "loft_winding": "Rings in loft(rings[, cap_bottom, cap_top]) should be ordered bottom-to-top, with ring vertices wound CCW when viewed from +Y (top). All rings must share the same point count (>= 3).",
                "pts2d_format": "2D point lists (extrude_2d, project_poly, project_stroke, superellipse output) are [[x, y], ...]. For front projection ray_dir=v3(0,0,-1), x maps to +X and y maps to +Y.",
                "shell_grid": "shell(outer, inner) takes two 2D grids [nv][nu] of V3/[x,y,z] with identical dimensions (nv >= 2 rows, nu >= 2 columns).",
                "key_rot_units": "key_rot rotation values are Euler degrees [rx, ry, rz] (YXZ order), relative to the bone/part bind pose.",
                "bind_weights_fn": "bind_weights(part_name, |p| #{ Bone: weight }) is a free function taking part_name: string and a closure returning a map of bone weights (not a ScriptMesh method)."
            },
            "signatures": {
                "meta": [
                    "model_name(name: string)",
                    "model_character(flag: bool)",
                    "model_anchor_to_ground(flag: bool)",
                    "model_bake_ao(flag: bool)",
                    "model_ao_mode(mode: 'Auto'|'Fast'|'Quality'|'Off')",
                    "model_target_triangles(budget: int)"
                ],
                "math_and_curves": [
                    "v3(x: num, y: num, z: num) -> V3 (supports .x/.y/.z get/set, +, -, *, /)",
                    "v3_lerp(a: V3, b: V3, t: num) -> V3",
                    "v3_norm(a: V3) -> V3",
                    "v3_dot(a: V3, b: V3) -> f64",
                    "v3_cross(a: V3, b: V3) -> V3",
                    "v3_len(a: V3) -> f64",
                    "v3_dist(a: V3, b: V3) -> f64",
                    "pi() -> f64, tau() -> f64, deg(d: num) -> f64",
                    "pow(b, e), min(a, b), max(a, b), atan2(y, x), asin(x), acos(x), clamp(x, lo, hi), lerp(a, b, t), smoothstep(e0, e1, x)",
                    "catmull_rom(pts: [V3], steps: int) -> [V3]",
                    "bezier3(p0: V3, h0: V3, h1: V3, p1: V3, t: num) -> V3",
                    "superellipse(cx: num, cy: num, rx: num, ry: num, power: num, segs: int, tilt_deg: num) -> [[x, y], ...]"
                ],
                "geometry": [
                    "loft(rings: [[V3]], cap_bottom?: bool = true, cap_top?: bool = true) -> ScriptMesh",
                    "shell(outer: [[V3]], inner: [[V3]]) -> ScriptMesh",
                    "ribbon(spine: [V3], widths: num|[num], thicknesses: num|[num], outward: V3, tip_notches?: [num] = [], n_u?: int = 5) -> ScriptMesh",
                    "sweep(spine: [V3], rx: num|[num], rz?: num|[num], profile?: 'round'|'blade'|'diamond'|'rect', sides?: int = 10) -> ScriptMesh",
                    "branch_loft(nodes: [#{name, parent?, pos, radius?, rx?, ry?, rz?, flat_cap?, front_depth?, back_depth?, offset_xz?, bone?}], sides?: int = 4, subdivisions?: int = 2) -> ScriptMesh",
                    "subdiv_cube(cuts: int) -> ScriptMesh (unit-sphere-normalized vertices)",
                    "bevel_box(size: V3, bevel: num, segments: int) -> ScriptMesh",
                    "bevel_cylinder(r_bot: num, r_top: num, inner_r: num, height: num, bevel: num, bevel_segs: int, sides: int) -> ScriptMesh",
                    "cylinder(r_bot: num, r_top: num, height: num, segs: int) -> ScriptMesh",
                    "uv_sphere(radius: num, segs: int, rings: int) -> ScriptMesh",
                    "extrude_2d(pts2d: [[x,y]], depth: num) -> ScriptMesh",
                    "mesh_vf(verts: [V3], faces: [[int]]) -> ScriptMesh",
                    "mesh_vfu(verts: [V3], faces: [[int]], uvs: [[u,v]]) -> ScriptMesh"
                ],
                "surface_projection": [
                    "project_poly(target: ScriptMesh, pts2d: [[x,y]], ray_dir: V3, offset: num, rings?: int = 4) -> ScriptMesh",
                    "project_stroke(target: ScriptMesh, pts2d: [[x,y]], half_widths: num|[num], closed?: bool = false, ray_dir: V3, offset: num) -> ScriptMesh",
                    "raycast(target: ScriptMesh, origin: V3, dir: V3) -> #{ hit: bool, pos: V3, normal: V3 }"
                ],
                "mesh_methods": [
                    ".deform(|p| -> V3) -> ScriptMesh",
                    ".translate(x, y, z) | .translate(v: V3) -> ScriptMesh",
                    ".rotate_deg(rx, ry, rz) | .rotate_deg(v: V3) -> ScriptMesh",
                    ".scale(sx, sy, sz) | .scale(s: num|V3) -> ScriptMesh",
                    ".mirror_x() -> ScriptMesh",
                    ".join(other: ScriptMesh) -> ScriptMesh",
                    ".recompute_normals() -> ScriptMesh",
                    ".flat_normals() -> ScriptMesh",
                    ".outline(thickness: num) -> ScriptMesh",
                    ".subdivide(levels: int, crease_angle_deg?: num = 180) -> ScriptMesh",
                    ".solidify(thickness: num, offset?: num = 0) -> ScriptMesh",
                    ".crease_normals(angle_deg: num) -> ScriptMesh",
                    ".weld(epsilon?: num = 1e-4) -> ScriptMesh",
                    ".bend(angle_deg: num, axis: 'x'|'y'|'z') -> ScriptMesh",
                    ".taper(factor: num, axis: 'x'|'y'|'z') -> ScriptMesh",
                    ".uv_planar(axis?: 'front'|'side'|'top') -> ScriptMesh",
                    ".uv_cylindrical() -> ScriptMesh",
                    ".uv_box() -> ScriptMesh",
                    ".uv_rect(rect: [x,y,w,h], atlas_w: num, atlas_h: num) -> ScriptMesh",
                    ".uv_front_tile(face_rect: [x,y,w,h], back_rect?: [x,y,w,h], atlas_w: num, atlas_h: num) -> ScriptMesh"
                ],
                "materials": [
                    "cel_mat(name: string, lit_hex: string, shadow_hex: string, outline_width?: num = 0.0, outline_hex?: string)",
                    "clay_mat(name: string, color_hex: string, shadow_hex: string, wrap: num)",
                    "ink_mat(name: string, hex: string)",
                    "mat(name: string, props: #{ color, metallic, roughness, clearcoat, subsurface, sheen, edge_wear, cavity_strength, emissive, emissive_strength, pattern, pattern_color, pattern_scale, pattern_amount, texture_path, pixel_art, filter: 'nearest'|'linear', unlit, double_sided, toon_steps, diffuse_wrap, rim_strength, rim_color, shadow_color, outline_width, outline_color, alpha_mode, alpha_cutoff })"
                ],
                "assembly_rig_anim": [
                    "add_part(name: string, mesh: ScriptMesh, mat_name: string)",
                    "add_part_outlined(name: string, mesh: ScriptMesh, mat_name: string, thickness: num, outline_mat: string)",
                    "add_bone(name: string, parent: string, head: V3, tail: V3, radius?: num = 0.08)",
                    "bind_rigid(part_name: string, bone_name: string)",
                    "bind_weights(part_name: string, |p| #{ BoneName: weight })",
                    "add_anim(clip_name: string, duration: num, looping?: bool = true)",
                    "set_anim_interp(clip_name: string, interp: 'linear'|'step'|'cubic_spline')",
                    "key_rot(clip_name: string, bone_or_part: string, t: num, rx, ry, rz) | key_rot(clip, target, t, v: V3)",
                    "key_pos(clip_name: string, bone_or_part: string, t: num, x, y, z) | key_pos(clip, target, t, v: V3)",
                    "key_scale(clip_name: string, bone_or_part: string, t: num, sx, sy, sz) | key_scale(clip, target, t, v: V3)"
                ]
            },
            "minimal_example": "model_name(\"MiniMascot\"); model_character(true); model_ao_mode(\"Fast\");\ncel_mat(\"skin\", \"#ffe6d0\", \"#d6a098\", 0.002);\nink_mat(\"ink\", \"#221512\");\nlet body = loft([[v3(0.08,0,0), v3(0,0,0.08), v3(-0.08,0,0), v3(0,0,-0.08)], [v3(0.06,0.22,0), v3(0,0.22,0.06), v3(-0.06,0.22,0), v3(0,0.22,-0.06)]]);\nlet head = subdiv_cube(4).deform(|p| v3(p.x*0.14, p.y*0.12 + 0.34, p.z*0.13));\nlet eyes = project_poly(head, superellipse(0.05, 0.35, 0.03, 0.035, 2.2, 16, 0), v3(0,0,-1), 0.003);\nlet mouth = project_stroke(head, [[-0.03, 0.29], [0, 0.28], [0.03, 0.29]], 0.003, v3(0,0,-1), 0.004);\nadd_part(\"body\", body, \"skin\"); add_part(\"head\", head, \"skin\");\nadd_part(\"eyes\", eyes.join(eyes.mirror_x()), \"ink\"); add_part(\"mouth\", mouth, \"ink\");\nadd_bone(\"Root\", \"\", v3(0,0,0), v3(0,0.22,0), 0.08);\nadd_bone(\"Head\", \"Root\", v3(0,0.22,0), v3(0,0.44,0));\nbind_weights(\"body\", |p| { let w = smoothstep(0.14, 0.22, p.y); #{ Root: 1.0 - w, Head: w } });\nbind_rigid(\"head\", \"Head\"); bind_rigid(\"eyes\", \"Head\"); bind_rigid(\"mouth\", \"Head\");\nadd_anim(\"idle\", 1.2); set_anim_interp(\"idle\", \"cubic_spline\");\nkey_rot(\"idle\", \"Head\", 0, v3(0,0,0)); key_rot(\"idle\", \"Head\", 0.6, v3(5,0,0)); key_rot(\"idle\", \"Head\", 1.2, v3(0,0,0));"
        },
        "spec_files": "Ordered project-relative RON sources. The first file is the base Model3DSpec. Later fragments contain any of materials, skeleton, parts and animations. Names must be unique within each collection. Rebuild a draft using a subset with its dependencies, then build the final GLB from all sources.",
        "spec_fields": {
            "name": "string",
            "resolution": "u32 (default 32)",
            "target_triangles": "optional soft budget for exported triangles across parts, repeats and mirrors. Choose for the target camera and check triangle_count and warnings",
            "character": "bool; mark playable characters and NPCs for GLB quality checks",
            "smooth_iterations": "u32 (default 1)",
            "bake_ao": "bool (default true); bakes assembled cross-part contact AO into linear COLOR_0",
            "ao_mode": "Auto|Fast|Quality|Off (Auto selects Fast 8-ray contact AO on characters)",
            "anchor_to_ground": "bool",
            "world_coords": "bool (author parts/pivots in unified model space)",
            "auto_rig": "bool (auto-generate standard 19-bone humanoid rig and weights for HumanoidBody)",
            "skeleton": "[{ name, parent, head: [x,y,z], tail: [x,y,z], radius }]"
        },
        "material_fields": {
            "color": "string ('#rrggbb' or 'wood'/'gold'/'stone') or [r, g, b, a]",
            "metallic": "0..1",
            "roughness": "0.04..1",
            "clearcoat": "0..1 (secondary dielectric gloss coat, e.g. eyes/visored armor/car paint)",
            "clearcoat_roughness": "0.04..1 (default 0.12)",
            "subsurface": "0..1 (soft skin/wax/leaf terminator bleed)",
            "subsurface_color": "optional string '#rrggbb' or [r, g, b]",
            "sheen": "0..1 (grazing velvet sheen on fabric/hair)",
            "edge_wear": "0..1 (vertex-baked convex highlight)",
            "cavity_strength": "0..1 (vertex-baked concave darkening)",
            "emissive": "optional string '#rrggbb'",
            "emissive_strength": "f32",
            "pattern": "Solid|Noise|Wood|Stone|BrushedMetal|Brick|Gradient|Fabric|Leather|Fur|PanelLines|CarbonFiber (tileable 256px albedo + normalTexture + metallicRoughnessTexture)",
            "pattern_color": "optional string",
            "pattern_scale": "f32",
            "pattern_amount": "0..1",
            "texture_path": "optional PNG/image path relative to project root",
            "decals": "[{ texture_path, projection: 'Front|FrontSpherical|Back|Left|Right|Top', rect: '[u0,v0,u1,v1]', center: '[u,v]', size: '[w,h]', rotation_deg: 'f32', opacity: 'f32' }]; projections are part-local; use FrontSpherical on curved heads.",
            "unlit": "bool (default false); preserve painted face, graphic marks or ink colors independently of lighting, via KHR_materials_unlit",
            "toon_steps": "u8 (0=PBR/Clay, 2..16=cel)",
            "diffuse_wrap": "f32 (0..1, soft Half-Lambert Clay/Vinyl wrap terminator when toon_steps <= 1)",
            "rim_strength": "f32",
            "rim_color": "[r, g, b]",
            "shadow_color": "optional string '#rrggbb' or [r,g,b] tint multiplier for shadow side (enables soft Clay mode automatically if toon_steps <= 1)",
            "outline_width": "f32 (0=off, 0.004..0.012=inverted-hull ink contour)",
            "outline_color": "[r, g, b]",
            "alpha_mode": "Opaque|Mask|Blend",
            "alpha_cutoff": "f32 (default 0.5)",
            "double_sided": "bool"
        },
        "part_fields": {
            "name": "string",
            "parent": "optional parent part name",
            "attach": "optional Surface { target?, azimuth_deg (0=+Z front, +90=+X left), elevation_deg, offset, align_normal, align_axis? } | Socket { target?, anchor: 'Center|Top|Bottom|Front|Back|Left|Right|TopLeft|TopRight', socket_name?: 'HeadTop|FaceFront|Neck|Chest|Waist|ShoulderL|ShoulderR|HandL|HandR|FootL|FootR', norm_pos?: [nx,ny,nz], offset: [dx,dy,dz] } | ConformSurface { target?, shrinkwrap_axis?: [x,y,z], surface_offset?: f32 }",
            "pivot": "[x, y, z]",
            "position": "[x, y, z]",
            "rotation_deg": "[rx, ry, rz]",
            "scale": "[sx, sy, sz]",
            "material": "material key string",
            "uv_projection": "Triplanar|FrontPlanar|TopPlanar|Cylindrical|Spherical",
            "resolution": "optional u32 (8..128)",
            "detail_weight": "multiplier on the part's geometric footprint when sharing the triangle budget, integer >= 1 (default 1); prioritize face and silhouette",
            "modifiers": "[MeshModifierSpec]",
            "repeat": "Radial { count, axis, radius, arc_deg, center, merge } | Linear { count, offset, rotation_step_deg, scale_step, merge }",
            "mirror_copy": "bool | 'x'|'y'|'z' | [bx, by, bz] | { axes, name }",
            "skin_bind": "RigidBone(bone_name) | { AutoSmooth: { falloff, max_bones, bones?: [bone_name, ...] } } (automatic L/R lateral isolation across X=0; optional bones allowlist)",
            "geometry": "PartGeometrySpec"
        },
        "part_geometries": part_geometries_api_docs(),
        "modifiers": {
            "Subdivide": { "levels": "1..3", "crease_angle_deg": "f32 (default 180)" },
            "Bevel": { "width": "f32", "segments": "1..6", "angle_deg": "f32 (default 35)" },
            "MirrorX": "null",
            "Solidify": { "thickness": "f32", "offset": "f32" },
            "CreaseNormals": { "angle_deg": "f32 (default 45)" },
            "Weld": { "epsilon": "f32 (default 1e-4)" },
            "Bend": { "angle_deg": "f32", "axis": "'x'|'y'|'z'" },
            "Taper": { "factor": "f32", "axis": "'x'|'y'|'z'" }
        },
        "sdf_nodes": sdf_nodes_api_docs(),
        "animation_tracks": {
            "clip_fields": { "duration": "f32", "looping": "bool (default true)", "tracks": "[ModelAnimTrackSpec]", "preset": "optional ModelAnimPresetSpec" },
            "track_fields": { "part": "string", "path": "translation|rotation|rotation_deg|scale", "relative": "bool", "interpolation": "linear|step|smooth", "keyframes": "[[t, [x,y,z]] | { t, value }]" },
            "presets": [
                { "kind": "idle_breathe", "parts": ["torso", "head"], "amplitude": "0.03", "tilt_deg": "2.5" },
                { "kind": "bob_spin", "part": "root", "bob_height": "0.12", "spin_deg": "360.0" },
                { "kind": "walk_biped", "body": "torso", "left_leg": "leg_l", "right_leg": "leg_r", "left_arm": "arm_l", "right_arm": "arm_r", "left_knee": "optional", "right_knee": "optional", "left_foot": "optional ankle pivot below left knee", "right_foot": "optional ankle pivot below right knee", "left_elbow": "optional", "right_elbow": "optional", "pelvis": "optional", "head": "optional", "secondary_parts": ["hair", "skirt"], "stride_deg": "28.0", "bob_height": "0.04", "knee_bend_deg": "32.0", "elbow_bend_deg": "20.0", "secondary_deg": "8.0" },
                { "kind": "run_biped", "body": "torso", "left_leg": "leg_l", "right_leg": "leg_r", "left_arm": "arm_l", "right_arm": "arm_r", "left_knee": "optional", "right_knee": "optional", "left_foot": "optional ankle pivot below left knee", "right_foot": "optional ankle pivot below right knee", "left_elbow": "optional", "right_elbow": "optional", "head": "optional", "secondary_parts": ["hair", "skirt"], "stride_deg": "48.0", "lean_deg": "12.0", "bob_height": "0.08", "knee_bend_deg": "48.0", "elbow_bend_deg": "55.0", "secondary_deg": "8.0" },
                { "kind": "jump", "body": "optional", "left_leg": "optional", "right_leg": "optional", "left_arm": "optional", "right_arm": "optional", "left_knee": "optional", "right_knee": "optional", "secondary_parts": ["hair"], "jump_height": "0.35", "tuck_deg": "30.0" },
                { "kind": "interact", "body": "optional", "arm": "arm_r", "forearm": "optional", "reach_deg": "65.0", "lean_deg": "10.0" },
                { "kind": "secondary_sway", "parts": ["hair", "cape"], "angle_deg": "8.0", "axis": "x", "phase_offset": "0.25" },
                { "kind": "sway", "parts": ["canopy"], "angle_deg": "6.0", "axis": "z" },
                { "kind": "swing", "part": "door", "angle_deg": "90.0", "axis": "y" }
            ]
        },
        "preview_modes": ["turnaround (1024x1024, 1536x1024 with reference_path)", "single (768x768)", "closeup (1024x1024 upper/front hero)", "head_sheet (1024x1024 head front/profile/3-4/back)", "character_sheet (1024x1024, or 1536x1024 with reference_path)", "character_sheet_full (1536x1024 3x2 including head profile & back)", "anim_strip (1024x1024)", "anim_strip_dual (2048x1024 front+side)"],
        "example_generate_model3d": {
            "path": "assets/models/campfire.glb",
            "name": "Campfire",
            "resolution": 24,
            "bake_ao": true,
            "anchor_to_ground": true,
            "preview": true,
            "preview_mode": "turnaround",
            "materials": {
                "wood": { "color": "#6b4226", "roughness": 0.8, "pattern": "Wood" },
                "flame": { "color": "#ff8822", "emissive": "#ff5500", "emissive_strength": 2.4 }
            },
            "parts": [
                { "name": "logs", "material": "wood", "geometry": { "Loft": { "spine": [[-0.4, 0.08, 0.0], [0.4, 0.08, 0.0]], "radii": [0.09, 0.08], "profile_sides": 10, "cap_ends": true } } },
                { "name": "fire", "material": "flame", "geometry": { "Sdf": { "SmoothUnion": { "k": 0.08, "children": [{ "Sphere": { "center": [0.0, 0.28, 0.0], "radius": 0.22 } }, { "Cone": { "base": [0.0, 0.22, 0.0], "radius": 0.18, "height": 0.45 } }] } } } }
            ]
        },
        "output": { "path": "string", "saved_path": "string", "spec_path": "string|null", "preview_path": "string|null", "preview_mode": "string|null", "vertex_count": "usize", "triangle_count": "usize", "part_count": "usize", "part_triangles": "{ part_name: usize }", "proportions": "{ total_size, head_size?, head_to_body_ratio?, head_aspect_h_w?, head_depth_to_width?, total_width_to_head_ratio? }", "character_quality": "optional exported rig and clip diagnostics", "model_quality":"role, resolution, materials and craft review", "aabb_min": "[x,y,z]", "aabb_max": "[x,y,z]", "size": "[w,h,d]", "bottom_y": "f32", "animation_clips": "string[]", "warnings": "string[]", "glb_bytes": "usize" }
    })
}

fn part_geometries_api_docs() -> Value {
    json!({
        "Sdf": "Sdf3DNode (supports multi-material Material/MaterialZone and vertex-painted Paint/PaintZone inside one seamless Surface Nets mesh)",
        "BranchLoft": { "nodes": "tree [{ name, parent?, pos: [x,y,z], radius?, rx?, ry?, rz?, flat_cap?: bool, bone?: string }] for manifold torsos, limbs, fingers, trees; auto-generates topological skin weights when skinned", "profile_sides": "u32 (4..32, default 4)", "subdivisions": "0..3 (default 2)" },
        "SectionLoft": { "sections": "ascending rings [{y, half_width, front, back, center_xz?: [x,z], exponent?: 2}]; positive Z is front; exponent > 2 squares the section", "sides": "4..64 rounded up to a multiple of 4", "subdivisions": "0..3" },
        "SubdMesh": { "vertices": "[[x, y, z], ...]", "faces": "[[i0, i1, i2, i3], ...]", "subdivisions": "u32", "mirror_x": "bool", "solidify": "f32", "creases": "[[v0, v1], ...]", "smooth_angle_deg": "f32" },
        "Lathe": { "points": "[[radius, y], ...]", "segments": "u32", "cap_bottom": "bool", "cap_top": "bool", "arc_deg": "f32 (default 360)", "scale_xz": "[sx, sz]", "thickness": "f32 (optional shell solidify for open sleeves/cuffs)", "subdivisions": "0..3" },
        "Extrude": { "polygon": "[[x, y], ...]", "depth": "f32", "bevel": "f32", "bevel_steps": "u32" },
        "Loft": { "spine": "[[x, y, z], ...]", "radii": "[r0, r1, ...]", "profile_sides": "u32", "cap_ends": "bool", "smooth_spine": "bool", "profile": "Circle | { Ellipse: { rx, ry } } | { Ribbon: { thickness_ratio } } | { HairPlump: { thickness_ratio, camber } } | { HairBlade: { thickness_ratio, camber, ridge } } | { RoundedRect: { width, height, radius, corner_steps } } | { Polygon: [[x, y], ...] }", "scale_xy": "[[sx, sy], ...]", "twist_deg": "[deg0, ...]", "subdivisions": "0..3" },
        "SubdivBox": { "size": "[sx, sy, sz]", "subdivisions": "u32" },
        "StylizedHead": { "width": "f32", "height": "f32", "depth": "f32", "chin_taper": "f32", "cheek_fullness": "f32", "cheek_y": "f32", "front_flatness": "f32", "sides": "u32", "rings": "u32", "subdivisions": "0..3" },
        "BevelBox": { "size": "[sx, sy, sz]", "bevel": "f32", "segments": "1..6", "taper_top": "[tx, tz]", "crease_angle_deg": "f32" },
        "BevelCylinder": { "radius_bottom": "f32", "radius_top": "optional f32", "height": "f32", "inner_radius": "f32 (hollow tube when > 0)", "bevel": "f32", "bevel_segments": "1..6", "sides": "u32", "arc_deg": "f32", "crease_angle_deg": "f32" },
        "PanelFrame": { "width": "f32", "height": "f32", "depth": "f32", "border": "f32", "recess_depth": "f32", "bevel": "f32", "louvers": "u32", "crease_angle_deg": "f32" },
        "OpticLens": { "outer_radius": "f32", "housing_depth": "f32", "bevel": "f32", "lens_bulge": "f32", "recess": "f32", "sides": "u32", "part_mode": "Full|Housing|Lens" },
        "HumanoidBody": { "archetype": "Chibi|Stylized|Heroic|Realistic", "build": "Neutral|Lean|Athletic|Curvy|Stocky", "height": "f32", "head_scale": "f32", "shoulder_width": "f32", "waist_width": "f32", "hip_width": "f32", "limb_thickness": "f32", "arm_pose_deg": "f32", "hand_style": "Sphere|Mitten|StylizedFiveFinger", "foot_style": "Bare|Sock|BootBase", "part_mode": "FullBody|TorsoArmsLegs|HeadOnly", "subdivisions": "0..2" },
        "Garment": { "kind": "Top { sleeve_length, sleeve_flare, collar_height, hem_flare, ease, thickness } | Pants { length, hip_ease, cuff_radius, knee_ease, thickness } | Boot { height, sole_thickness, cuff_flare, toe_roundness, side: Both|Left|Right } | Cape { length, top_width, bottom_width, back_drape, folds, thickness } | Belt { waist_rx, waist_rz, height, buckle_width, thickness }", "fit_target": "optional HumanoidBody part name", "subdivisions": "0..2" },
        "PleatedSkirt": { "height": "f32", "waist_rx": "f32", "waist_rz": "f32", "hem_rx": "f32", "hem_rz": "f32", "pleats": "u32", "pleat_depth": "f32", "pleat_skew": "f32", "style": "Knife|Box|SoftWave", "waistband_height": "f32", "thickness": "f32", "rings": "u32", "flare_curve": "f32", "crease_angle_deg": "f32", "subdivisions": "0..3" },
        "HairLock": { "spine": "[[x, y, z], ...]", "widths": "[w0, ...]", "thicknesses": "[t0, ...]", "camber": "f32", "ridge": "f32", "twist_deg": "[deg0, ...]", "smooth": "bool", "tip_sharp": "bool", "crease_angle_deg": "f32", "profile": "Plump|Round|Blade", "subdivisions": "u32 (default 1)" },
        "HairLayer": { "skull_radii": "[rx, ry, rz]", "azimuth_start_deg": "f32 (0=+Z front)", "azimuth_end_deg": "f32", "strands": "u32", "style": "Default|SpikyBob|SoftBob|ShortCrop|Long", "bangs_gap_deg": "f32", "flare_curve": "f32", "clump_variation": "f32", "root_y_frac": "f32", "length": "f32", "length_jitter": "f32", "strand_width": "f32", "thickness": "f32", "flare": "f32", "curl": "f32", "tilt_deg": "f32", "camber": "f32", "ridge": "f32", "seed": "u32", "cap_crown": "bool (upper-crown only, clear of forehead)", "crease_angle_deg": "f32", "profile": "Plump|Round|Blade", "subdivisions": "u32 (default 1)" },
        "HairAhoge": { "count": "u32", "height": "f32", "width": "f32", "thickness": "f32", "curve_deg": "f32", "spread_deg": "f32", "subdivisions": "0..2" },
        "AnimalEar": { "width": "f32", "height": "f32", "depth": "f32", "curve_back": "f32", "tip_sharpness": "f32", "hollow_depth": "f32", "hollow_scale": "f32", "part_mode": "Full|OuterShell|InnerCavity|InnerTuft", "tuft_count": "u32", "tuft_jag": "f32", "sides": "u32", "rings": "u32", "subdivisions": "0..3" },
        "EyePair": { "spacing": "f32", "eye_width": "f32", "eye_height": "f32", "eye_depth": "f32", "iris_width": "f32", "iris_height": "f32", "iris_protrude": "f32", "iris_offset": "[ix, iy]", "eyelid_cover": "f32", "tilt_deg": "f32", "wrap_curve": "f32", "eye_shape": "WideOval|Round|Almond|HalfLidded", "brow_angle_deg": "f32", "brow_height": "f32", "part_mode": "Sclera|Iris|Highlight|Eyelid|Lash|Brow", "sides": "u32", "rings": "u32", "subdivisions": "0..2" },
        "EarTuft": { "width": "f32", "height": "f32", "depth": "f32", "curve_back": "f32", "tufts": "2..6", "jag_depth": "f32", "subdivisions": "0..2" },
        "StylizedMuzzle": { "width": "f32", "height": "f32", "depth": "f32", "stroke_radius": "f32", "wrap_curve": "f32", "style": "CatW|Smile|OpenSmile|Smirk|Flat", "part_mode": "MouthLine|Puff|Nose", "subdivisions": "0..2" }
    })
}

fn sdf_nodes_api_docs() -> Value {
    json!({
        "Sphere": { "center": "[x, y, z] (default [0,0,0])", "radius": "f32" },
        "Ellipsoid": { "center": "[x, y, z]", "radii": "[rx, ry, rz]", "rotate_deg": "optional [rx,ry,rz]" },
        "Box": { "center": "[x, y, z]", "half_extents": "[hx, hy, hz]", "rotate_deg": "optional [rx,ry,rz]" },
        "RoundedBox": { "center": "[x, y, z]", "half_extents": "[hx, hy, hz]", "radius": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "Wedge": { "center": "[x, y, z]", "half_extents": "[hx, hy, hz]", "rotate_deg": "optional [rx,ry,rz]" },
        "Capsule": { "a": "[x, y, z]", "b": "[x, y, z]", "ra": "f32", "rb": "optional f32" },
        "Cylinder": { "center": "[x, y, z]", "radius": "f32", "half_height": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "RoundedCylinder": { "center": "[x, y, z]", "radius": "f32", "half_height": "f32", "bevel": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "Cone": { "base": "[x, y, z]", "radius": "f32", "height": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "CappedCone": { "a": "[x, y, z]", "b": "[x, y, z]", "ra": "f32", "rb": "f32" },
        "EllipticalCone": { "base": "[x, y, z]", "radii": "[rx, rz]", "height": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "Torus": { "center": "[x, y, z]", "major_radius": "f32", "minor_radius": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "Octahedron": { "center": "[x, y, z]", "size": "f32", "rotate_deg": "optional [rx,ry,rz]" },
        "Extrude2D": { "polygon": "[[x, y], ...]", "half_depth": "f32", "bevel": "optional f32", "center": "optional [x,y,z]", "rotate_deg": "optional [rx,ry,rz]" },
        "Revolve2D": { "points": "[[radius, y], ...]", "thickness": "optional f32", "center": "optional [x,y,z]", "rotate_deg": "optional [rx,ry,rz]" },
        "SplineTube": { "points": "[[x, y, z], ...]", "radii": "[r, ...]", "smooth": "bool" },
        "Union": "[Sdf3DNode, ...]",
        "SmoothUnion": { "k": "f32", "children": "[Sdf3DNode, ...]" },
        "ChamferUnion": { "k": "f32", "children": "[Sdf3DNode, ...]" },
        "Subtract": { "base": "Sdf3DNode", "cut": "Sdf3DNode" },
        "SmoothSubtract": { "k": "f32", "base": "Sdf3DNode", "cut": "Sdf3DNode" },
        "ChamferSubtract": { "k": "f32", "base": "Sdf3DNode", "cut": "Sdf3DNode" },
        "Intersect": "[Sdf3DNode, ...]",
        "SmoothIntersect": { "k": "f32", "children": "[Sdf3DNode, ...]" },
        "Material": { "material": "material key string", "child": "Sdf3DNode" },
        "MaterialZone": { "base": "Sdf3DNode", "zone": "Sdf3DNode mask", "material": "material key string" },
        "Paint": { "color": "hex or palette name", "blend": "optional f32 smooth fade width", "child": "Sdf3DNode" },
        "PaintZone": { "base": "Sdf3DNode", "zone": "Sdf3DNode mask", "color": "hex or palette name", "blend": "optional f32" },
        "Shell": { "thickness": "f32", "child": "Sdf3DNode" },
        "Mirror": { "axes": "[bx, by, bz]", "child": "Sdf3DNode" },
        "Twist": { "angle_per_unit": "f32", "child": "Sdf3DNode" },
        "Bend": { "angle_per_unit": "f32", "child": "Sdf3DNode" },
        "Taper": { "factor": "f32", "child": "Sdf3DNode" },
        "NoiseDisplace": { "frequency": "f32", "amplitude": "f32", "seed": "u32", "child": "Sdf3DNode" },
        "RadialArray": { "count": "u32", "radius": "f32", "child": "Sdf3DNode" },
        "Transform": { "translate": "[x,y,z]", "rotate_deg": "[rx,ry,rz]", "scale": "[sx,sy,sz]", "child": "Sdf3DNode" }
    })
}
