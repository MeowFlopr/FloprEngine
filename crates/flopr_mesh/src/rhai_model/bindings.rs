//! Rhai engine bindings for `.model3d.rhai` math, curve samplers, mesh ops, materials, rigging, and animation.

use crate::decal::srgb_to_linear;
use crate::rig_skin::{BoneSpec, SkinBindSpec};
use crate::spec::{
    AoMode, MaterialAlphaMode3D, MeshMaterialSpec, ModelAnimClipSpec, ModelAnimTrackSpec,
    SurfacePattern3D, resolve_color_srgb,
};
use glam::Vec3;
use rhai::{Array, Dynamic, Engine, EvalAltResult, FnPtr, Map, NativeCallContext, Position};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use super::ModelScriptState;
use super::mesh_ops::{
    ScriptMesh, bevel_box, bevel_cylinder, build_inverted_hull, catmull_rom_chain, cylinder,
    eval_cubic_bezier, extrude_2d, loft_rings, mesh_from_verts_faces, project_polygon,
    project_stroke, raycast_mesh, sample_superellipse, shell_grid, spline_ribbon, subdiv_cube,
    uv_sphere,
};

pub(super) fn eval_err(msg: impl Into<String>) -> Box<EvalAltResult> {
    Box::new(EvalAltResult::ErrorRuntime(
        msg.into().into(),
        Position::NONE,
    ))
}

pub(super) fn dyn_f32(v: &Dynamic, label: &str) -> Result<f32, Box<EvalAltResult>> {
    if let Ok(f) = v.as_float() {
        Ok(f as f32)
    } else if let Ok(i) = v.as_int() {
        Ok(i as f32)
    } else {
        Err(eval_err(format!("{label} must be a number")))
    }
}

fn dyn_f64(v: &Dynamic, label: &str) -> Result<f64, Box<EvalAltResult>> {
    if let Ok(f) = v.as_float() {
        Ok(f)
    } else if let Ok(i) = v.as_int() {
        Ok(i as f64)
    } else {
        Err(eval_err(format!("{label} must be a number")))
    }
}

pub(super) fn dyn_u32(v: &Dynamic, label: &str) -> Result<u32, Box<EvalAltResult>> {
    if let Ok(i) = v.as_int() {
        Ok(i.max(0) as u32)
    } else if let Ok(f) = v.as_float() {
        Ok((f.round().max(0.0)) as u32)
    } else {
        Err(eval_err(format!("{label} must be an integer")))
    }
}

pub(super) fn dyn_v3(v: &Dynamic, label: &str) -> Result<Vec3, Box<EvalAltResult>> {
    if let Some(p) = v.clone().try_cast::<Vec3>() {
        return Ok(p);
    }
    if let Ok(arr) = v.clone().into_array()
        && arr.len() >= 3
    {
        return Ok(Vec3::new(
            dyn_f32(&arr[0], label)?,
            dyn_f32(&arr[1], label)?,
            dyn_f32(&arr[2], label)?,
        ));
    }
    Err(eval_err(format!("{label} must be v3 or [x, y, z]")))
}

fn dyn_v2(v: &Dynamic, label: &str) -> Result<[f32; 2], Box<EvalAltResult>> {
    if let Some(p) = v.clone().try_cast::<Vec3>() {
        return Ok([p.x, p.y]);
    }
    if let Ok(arr) = v.clone().into_array()
        && arr.len() >= 2
    {
        return Ok([dyn_f32(&arr[0], label)?, dyn_f32(&arr[1], label)?]);
    }
    Err(eval_err(format!("{label} must be [x, y]")))
}

pub(super) fn dyn_v3_list(arr: &Array, label: &str) -> Result<Vec<Vec3>, Box<EvalAltResult>> {
    arr.iter().map(|d| dyn_v3(d, label)).collect()
}

fn dyn_v2_list(arr: &Array, label: &str) -> Result<Vec<[f32; 2]>, Box<EvalAltResult>> {
    arr.iter().map(|d| dyn_v2(d, label)).collect()
}

pub(super) fn dyn_f32_list(arr: &Array, label: &str) -> Result<Vec<f32>, Box<EvalAltResult>> {
    arr.iter().map(|d| dyn_f32(d, label)).collect()
}

pub(super) fn dyn_f32_or_list(v: &Dynamic, label: &str) -> Result<Vec<f32>, Box<EvalAltResult>> {
    if v.is_array() {
        let arr = v
            .clone()
            .into_array()
            .map_err(|_| eval_err(format!("{label} must be number or array")))?;
        dyn_f32_list(&arr, label)
    } else {
        Ok(vec![dyn_f32(v, label)?])
    }
}

fn dyn_v3_grid(arr: &Array, label: &str) -> Result<Vec<Vec<Vec3>>, Box<EvalAltResult>> {
    let mut rows = Vec::with_capacity(arr.len());
    for row_dyn in arr {
        let row_arr = row_dyn
            .clone()
            .into_array()
            .map_err(|_| eval_err(format!("{label} rows must be arrays")))?;
        rows.push(dyn_v3_list(&row_arr, label)?);
    }
    Ok(rows)
}

fn linear_to_srgb(c: f32) -> f32 {
    let v = c.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_to_hex(rgb: [f32; 3]) -> String {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn dyn_rgb(v: &Dynamic, label: &str) -> Result<[f32; 3], Box<EvalAltResult>> {
    if let Ok(s) = v.clone().into_string() {
        let c = resolve_color_srgb(&s, None);
        return Ok([c[0], c[1], c[2]]);
    }
    Ok(dyn_v3(v, label)?.to_array())
}

fn parse_material_map(map: &Map) -> Result<MeshMaterialSpec, Box<EvalAltResult>> {
    let mut spec = MeshMaterialSpec::default();
    if let Some(v) = map.get("color") {
        if let Ok(s) = v.clone().into_string() {
            spec.color = s;
        } else {
            spec.color = rgb_to_hex(dyn_rgb(v, "material.color")?);
        }
    }
    if let Some(v) = map.get("metallic") {
        spec.metallic = dyn_f32(v, "metallic")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("roughness") {
        spec.roughness = dyn_f32(v, "roughness")?.clamp(0.04, 1.0);
    }
    if let Some(v) = map.get("clearcoat") {
        spec.clearcoat = dyn_f32(v, "clearcoat")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("clearcoat_roughness") {
        spec.clearcoat_roughness = dyn_f32(v, "clearcoat_roughness")?.clamp(0.04, 1.0);
    }
    if let Some(v) = map.get("subsurface") {
        spec.subsurface = dyn_f32(v, "subsurface")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("subsurface_color") {
        spec.subsurface_color = Some(rgb_to_hex(dyn_rgb(v, "subsurface_color")?));
    }
    if let Some(v) = map.get("sheen") {
        spec.sheen = dyn_f32(v, "sheen")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("edge_wear") {
        spec.edge_wear = dyn_f32(v, "edge_wear")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("cavity_strength") {
        spec.cavity_strength = dyn_f32(v, "cavity_strength")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("emissive") {
        spec.emissive = Some(rgb_to_hex(dyn_rgb(v, "emissive")?));
    }
    if let Some(v) = map.get("emissive_strength") {
        spec.emissive_strength = dyn_f32(v, "emissive_strength")?.max(0.0);
    }
    if let Some(v) = map.get("texture_path")
        && let Ok(s) = v.clone().into_string()
    {
        spec.texture_path = Some(s);
    }
    if let Some(v) = map.get("pattern")
        && let Ok(s) = v.clone().into_string()
    {
        spec.pattern = match s.trim().to_ascii_lowercase().as_str() {
            "noise" => SurfacePattern3D::Noise,
            "wood" => SurfacePattern3D::Wood,
            "stone" => SurfacePattern3D::Stone,
            "brushedmetal" | "brushed_metal" => SurfacePattern3D::BrushedMetal,
            "brick" => SurfacePattern3D::Brick,
            "gradient" => SurfacePattern3D::Gradient,
            "fabric" => SurfacePattern3D::Fabric,
            "leather" => SurfacePattern3D::Leather,
            "fur" => SurfacePattern3D::Fur,
            "panellines" | "panel_lines" => SurfacePattern3D::PanelLines,
            "carbonfiber" | "carbon_fiber" => SurfacePattern3D::CarbonFiber,
            _ => SurfacePattern3D::Solid,
        };
    }
    if let Some(v) = map.get("pattern_color") {
        spec.pattern_color = Some(rgb_to_hex(dyn_rgb(v, "pattern_color")?));
    }
    if let Some(v) = map.get("pattern_scale") {
        spec.pattern_scale = dyn_f32(v, "pattern_scale")?.max(0.1);
    }
    if let Some(v) = map.get("pattern_amount") {
        spec.pattern_amount = dyn_f32(v, "pattern_amount")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("unlit")
        && let Ok(b) = v.as_bool()
    {
        spec.unlit = b;
    }
    if let Some(v) = map.get("double_sided")
        && let Ok(b) = v.as_bool()
    {
        spec.double_sided = b;
    }
    if let Some(v) = map.get("toon_steps") {
        spec.toon_steps = dyn_u32(v, "toon_steps")?.min(16) as u8;
    }
    if let Some(v) = map.get("diffuse_wrap") {
        spec.diffuse_wrap = dyn_f32(v, "diffuse_wrap")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("rim_strength") {
        spec.rim_strength = dyn_f32(v, "rim_strength")?.clamp(0.0, 20.0);
    }
    if let Some(v) = map.get("rim_color") {
        spec.rim_color = dyn_rgb(v, "rim_color")?;
    }
    if let Some(v) = map.get("shadow_color") {
        spec.shadow_color = Some(rgb_to_hex(dyn_rgb(v, "shadow_color")?));
    }
    if let Some(v) = map.get("outline_width") {
        spec.outline_width = dyn_f32(v, "outline_width")?.clamp(0.0, 0.25);
    }
    if let Some(v) = map.get("outline_color") {
        spec.outline_color = dyn_rgb(v, "outline_color")?;
    }
    if let Some(v) = map.get("alpha_mode")
        && let Ok(s) = v.clone().into_string()
    {
        spec.alpha_mode = match s.trim().to_ascii_lowercase().as_str() {
            "mask" => MaterialAlphaMode3D::Mask,
            "blend" => MaterialAlphaMode3D::Blend,
            _ => MaterialAlphaMode3D::Opaque,
        };
    }
    if let Some(v) = map.get("alpha_cutoff") {
        spec.alpha_cutoff = dyn_f32(v, "alpha_cutoff")?.clamp(0.0, 1.0);
    }
    if let Some(v) = map.get("pixel_art")
        && let Ok(b) = v.as_bool()
    {
        spec.pixel_art = b;
    }
    if let Some(v) = map.get("filter")
        && let Ok(s) = v.clone().into_string()
    {
        spec.pixel_art = matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "nearest" | "pixel" | "point"
        );
    }
    Ok(spec)
}

fn build_cel_material(
    lit_hex: &str,
    shadow_hex: &str,
    outline_width: f32,
    outline_rgb: [f32; 3],
) -> MeshMaterialSpec {
    let lit_srgb = resolve_color_srgb(lit_hex, None);
    let shd_srgb = resolve_color_srgb(shadow_hex, None);
    // WHY: `pbr.wgsl` multiplies linear base color by linear `shadow_tint_params`,
    // while `MeshMaterialSpec.shadow_color` stores sRGB; convert ratio via linear space.
    let tint_srgb = [
        linear_to_srgb(
            (srgb_to_linear(shd_srgb[0]) / srgb_to_linear(lit_srgb[0]).max(0.01)).clamp(0.0, 1.0),
        ),
        linear_to_srgb(
            (srgb_to_linear(shd_srgb[1]) / srgb_to_linear(lit_srgb[1]).max(0.01)).clamp(0.0, 1.0),
        ),
        linear_to_srgb(
            (srgb_to_linear(shd_srgb[2]) / srgb_to_linear(lit_srgb[2]).max(0.01)).clamp(0.0, 1.0),
        ),
    ];
    MeshMaterialSpec {
        color: lit_hex.to_string(),
        metallic: 0.0,
        roughness: 0.94,
        toon_steps: 2,
        shadow_color: Some(rgb_to_hex(tint_srgb)),
        outline_width: outline_width.clamp(0.0, 0.25),
        outline_color: outline_rgb,
        ..Default::default()
    }
}

pub(super) fn register_all(engine: &mut Engine, state: Rc<RefCell<ModelScriptState>>) {
    register_vec3_api(engine);
    register_math_and_curves(engine);
    register_mesh_api(engine);
    register_builder_api(engine, state.clone());
    super::extra_bindings::register_extra(engine, state);
}

fn register_vec3_api(engine: &mut Engine) {
    engine.register_type_with_name::<Vec3>("V3");
    engine.register_fn(
        "v3",
        |x: Dynamic, y: Dynamic, z: Dynamic| -> Result<Vec3, Box<EvalAltResult>> {
            Ok(Vec3::new(
                dyn_f32(&x, "x")?,
                dyn_f32(&y, "y")?,
                dyn_f32(&z, "z")?,
            ))
        },
    );
    engine.register_get("x", |v: &mut Vec3| v.x as f64);
    engine.register_get("y", |v: &mut Vec3| v.y as f64);
    engine.register_get("z", |v: &mut Vec3| v.z as f64);
    engine.register_set("x", |v: &mut Vec3, x: Dynamic| -> Result<(), Box<EvalAltResult>> {
        v.x = dyn_f32(&x, "x")?;
        Ok(())
    });
    engine.register_set("y", |v: &mut Vec3, y: Dynamic| -> Result<(), Box<EvalAltResult>> {
        v.y = dyn_f32(&y, "y")?;
        Ok(())
    });
    engine.register_set("z", |v: &mut Vec3, z: Dynamic| -> Result<(), Box<EvalAltResult>> {
        v.z = dyn_f32(&z, "z")?;
        Ok(())
    });
    engine.register_fn("+", |a: Vec3, b: Vec3| a + b);
    engine.register_fn("-", |a: Vec3, b: Vec3| a - b);
    engine.register_fn("-", |a: Vec3| -a);
    engine.register_fn("*", |a: Vec3, s: Dynamic| -> Result<Vec3, Box<EvalAltResult>> {
        Ok(a * dyn_f32(&s, "s")?)
    });
    engine.register_fn("*", |s: Dynamic, a: Vec3| -> Result<Vec3, Box<EvalAltResult>> {
        Ok(a * dyn_f32(&s, "s")?)
    });
    engine.register_fn("/", |a: Vec3, s: Dynamic| -> Result<Vec3, Box<EvalAltResult>> {
        let f = dyn_f32(&s, "s")?;
        if f.abs() < 1e-8 {
            return Err(eval_err("division by zero on v3"));
        }
        Ok(a / f)
    });
    engine.register_fn(
        "v3_lerp",
        |a: Vec3, b: Vec3, t: Dynamic| -> Result<Vec3, Box<EvalAltResult>> {
            Ok(a.lerp(b, dyn_f32(&t, "t")?))
        },
    );
    engine.register_fn("v3_norm", |a: Vec3| a.normalize_or_zero());
    engine.register_fn("v3_dot", |a: Vec3, b: Vec3| a.dot(b) as f64);
    engine.register_fn("v3_cross", |a: Vec3, b: Vec3| a.cross(b));
    engine.register_fn("v3_len", |a: Vec3| a.length() as f64);
    engine.register_fn("v3_dist", |a: Vec3, b: Vec3| a.distance(b) as f64);
}

fn register_math_and_curves(engine: &mut Engine) {
    engine.register_fn("pi", || PI as f64);
    engine.register_fn("tau", || TAU as f64);
    engine.register_fn("deg", |d: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(dyn_f64(&d, "deg")?.to_radians())
    });
    engine.register_fn(
        "pow",
        |base: Dynamic, exp: Dynamic| -> Result<f64, Box<EvalAltResult>> {
            Ok(dyn_f64(&base, "base")?.powf(dyn_f64(&exp, "exp")?))
        },
    );
    engine.register_fn("min", |a: Dynamic, b: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(dyn_f64(&a, "a")?.min(dyn_f64(&b, "b")?))
    });
    engine.register_fn("max", |a: Dynamic, b: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(dyn_f64(&a, "a")?.max(dyn_f64(&b, "b")?))
    });
    engine.register_fn(
        "atan2",
        |y: Dynamic, x: Dynamic| -> Result<f64, Box<EvalAltResult>> {
            Ok(dyn_f64(&y, "y")?.atan2(dyn_f64(&x, "x")?))
        },
    );
    engine.register_fn("asin", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(dyn_f64(&x, "x")?.clamp(-1.0, 1.0).asin())
    });
    engine.register_fn("acos", |x: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(dyn_f64(&x, "x")?.clamp(-1.0, 1.0).acos())
    });
    engine.register_fn(
        "clamp",
        |x: Dynamic, lo: Dynamic, hi: Dynamic| -> Result<f64, Box<EvalAltResult>> {
            let xv = dyn_f64(&x, "x")?;
            let lov = dyn_f64(&lo, "lo")?;
            let hiv = dyn_f64(&hi, "hi")?;
            Ok(xv.clamp(lov, hiv))
        },
    );
    engine.register_fn(
        "lerp",
        |a: Dynamic, b: Dynamic, t: Dynamic| -> Result<f64, Box<EvalAltResult>> {
            let av = dyn_f64(&a, "a")?;
            let bv = dyn_f64(&b, "b")?;
            let tv = dyn_f64(&t, "t")?;
            Ok(av + (bv - av) * tv)
        },
    );
    engine.register_fn(
        "smoothstep",
        |e0: Dynamic, e1: Dynamic, x: Dynamic| -> Result<f64, Box<EvalAltResult>> {
            let a = dyn_f64(&e0, "edge0")?;
            let b = dyn_f64(&e1, "edge1")?;
            let xv = dyn_f64(&x, "x")?;
            if (b - a).abs() < 1e-6 {
                return Ok(if xv >= b { 1.0 } else { 0.0 });
            }
            let t = ((xv - a) / (b - a)).clamp(0.0, 1.0);
            Ok(t * t * (3.0 - 2.0 * t))
        },
    );
    engine.register_fn(
        "catmull_rom",
        |pts: Array, steps: Dynamic| -> Result<Array, Box<EvalAltResult>> {
            let vpts = dyn_v3_list(&pts, "catmull_rom.pts")?;
            let st = dyn_u32(&steps, "steps")?;
            Ok(catmull_rom_chain(&vpts, st)
                .into_iter()
                .map(Dynamic::from)
                .collect())
        },
    );
    engine.register_fn(
        "bezier3",
        |p0: Dynamic, h0: Dynamic, h1: Dynamic, p1: Dynamic, t: Dynamic| -> Result<Vec3, Box<EvalAltResult>> {
            Ok(eval_cubic_bezier(
                dyn_v3(&p0, "p0")?,
                dyn_v3(&h0, "h0")?,
                dyn_v3(&h1, "h1")?,
                dyn_v3(&p1, "p1")?,
                dyn_f32(&t, "t")?,
            ))
        },
    );
    engine.register_fn(
        "superellipse",
        |cx: Dynamic,
         cy: Dynamic,
         rx: Dynamic,
         ry: Dynamic,
         power: Dynamic,
         segs: Dynamic,
         tilt_deg: Dynamic|
         -> Result<Array, Box<EvalAltResult>> {
            let pts = sample_superellipse(
                dyn_f32(&cx, "cx")?,
                dyn_f32(&cy, "cy")?,
                dyn_f32(&rx, "rx")?,
                dyn_f32(&ry, "ry")?,
                dyn_f32(&power, "power")?,
                dyn_u32(&segs, "segs")?,
                dyn_f32(&tilt_deg, "tilt_deg")?,
            );
            Ok(pts
                .into_iter()
                .map(|[x, y]| Dynamic::from(vec![Dynamic::from(x as f64), Dynamic::from(y as f64)]))
                .collect())
        },
    );
}

fn register_mesh_api(engine: &mut Engine) {
    engine.register_type_with_name::<ScriptMesh>("ScriptMesh");

    engine.register_fn(
        "loft",
        |rings: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let r = dyn_v3_grid(&rings, "loft.rings")?;
            loft_rings(&r, true, true).map_err(eval_err)
        },
    );
    engine.register_fn(
        "loft",
        |rings: Array, cap_bottom: bool, cap_top: bool| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let r = dyn_v3_grid(&rings, "loft.rings")?;
            loft_rings(&r, cap_bottom, cap_top).map_err(eval_err)
        },
    );
    engine.register_fn(
        "shell",
        |outer: Array, inner: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let o = dyn_v3_grid(&outer, "shell.outer")?;
            let i = dyn_v3_grid(&inner, "shell.inner")?;
            shell_grid(&o, &i).map_err(eval_err)
        },
    );
    engine.register_fn(
        "ribbon",
        |spine: Array,
         widths: Dynamic,
         thicknesses: Dynamic,
         outward: Dynamic,
         tip_notches: Array,
         n_u: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "ribbon.spine")?;
            let w = dyn_f32_or_list(&widths, "ribbon.widths")?;
            let th = dyn_f32_or_list(&thicknesses, "ribbon.thicknesses")?;
            let out = dyn_v3(&outward, "ribbon.outward")?;
            let notches = dyn_f32_list(&tip_notches, "ribbon.tip_notches")?;
            let nu = dyn_u32(&n_u, "ribbon.n_u")? as usize;
            spline_ribbon(&sp, &w, &th, out, &notches, nu).map_err(eval_err)
        },
    );
    engine.register_fn(
        "ribbon",
        |spine: Array,
         widths: Dynamic,
         thicknesses: Dynamic,
         outward: Dynamic,
         tip_notches: Array|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "ribbon.spine")?;
            let w = dyn_f32_or_list(&widths, "ribbon.widths")?;
            let th = dyn_f32_or_list(&thicknesses, "ribbon.thicknesses")?;
            let out = dyn_v3(&outward, "ribbon.outward")?;
            let notches = dyn_f32_list(&tip_notches, "ribbon.tip_notches")?;
            spline_ribbon(&sp, &w, &th, out, &notches, 5).map_err(eval_err)
        },
    );
    engine.register_fn(
        "ribbon",
        |spine: Array,
         widths: Dynamic,
         thicknesses: Dynamic,
         outward: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "ribbon.spine")?;
            let w = dyn_f32_or_list(&widths, "ribbon.widths")?;
            let th = dyn_f32_or_list(&thicknesses, "ribbon.thicknesses")?;
            let out = dyn_v3(&outward, "ribbon.outward")?;
            spline_ribbon(&sp, &w, &th, out, &[], 5).map_err(eval_err)
        },
    );
    engine.register_fn(
        "subdiv_cube",
        |cuts: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(subdiv_cube(dyn_u32(&cuts, "cuts")?))
        },
    );
    engine.register_fn(
        "bevel_box",
        |size: Dynamic, bevel: Dynamic, segments: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(bevel_box(
                dyn_v3(&size, "size")?,
                dyn_f32(&bevel, "bevel")?,
                dyn_u32(&segments, "segments")?,
            ))
        },
    );
    engine.register_fn(
        "bevel_cylinder",
        |r_bot: Dynamic,
         r_top: Dynamic,
         inner_r: Dynamic,
         height: Dynamic,
         bevel: Dynamic,
         bevel_segs: Dynamic,
         sides: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(bevel_cylinder(
                dyn_f32(&r_bot, "r_bot")?,
                dyn_f32(&r_top, "r_top")?,
                dyn_f32(&inner_r, "inner_r")?,
                dyn_f32(&height, "height")?,
                dyn_f32(&bevel, "bevel")?,
                dyn_u32(&bevel_segs, "bevel_segs")?,
                dyn_u32(&sides, "sides")?,
            ))
        },
    );
    engine.register_fn(
        "cylinder",
        |rb: Dynamic, rt: Dynamic, h: Dynamic, segs: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            cylinder(
                dyn_f32(&rb, "r_bot")?,
                dyn_f32(&rt, "r_top")?,
                dyn_f32(&h, "height")?,
                dyn_u32(&segs, "segs")?,
            )
            .map_err(eval_err)
        },
    );
    engine.register_fn(
        "uv_sphere",
        |r: Dynamic, segs: Dynamic, rings: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(uv_sphere(
                dyn_f32(&r, "radius")?,
                dyn_u32(&segs, "segs")?,
                dyn_u32(&rings, "rings")?,
            ))
        },
    );
    engine.register_fn(
        "extrude_2d",
        |pts: Array, depth: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let p2 = dyn_v2_list(&pts, "extrude_2d.pts")?;
            extrude_2d(&p2, dyn_f32(&depth, "depth")?).map_err(eval_err)
        },
    );
    engine.register_fn(
        "mesh_vf",
        |verts: Array, faces: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let v3: Vec<[f32; 3]> = dyn_v3_list(&verts, "verts")?
                .into_iter()
                .map(|v| v.to_array())
                .collect();
            let mut f_list = Vec::with_capacity(faces.len());
            for fd in faces {
                let fa = fd
                    .into_array()
                    .map_err(|_| eval_err("mesh_vf faces must be arrays"))?;
                let mut f_idx = Vec::with_capacity(fa.len());
                for id in fa {
                    f_idx.push(dyn_u32(&id, "face index")?);
                }
                f_list.push(f_idx);
            }
            mesh_from_verts_faces(&v3, &f_list, None).map_err(eval_err)
        },
    );
    engine.register_fn(
        "mesh_vfu",
        |verts: Array, faces: Array, uvs: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let v3: Vec<[f32; 3]> = dyn_v3_list(&verts, "verts")?
                .into_iter()
                .map(|v| v.to_array())
                .collect();
            let uv_list = dyn_v2_list(&uvs, "uvs")?;
            let mut f_list = Vec::with_capacity(faces.len());
            for fd in faces {
                let fa = fd
                    .into_array()
                    .map_err(|_| eval_err("mesh_vfu faces must be arrays"))?;
                let mut f_idx = Vec::with_capacity(fa.len());
                for id in fa {
                    f_idx.push(dyn_u32(&id, "face index")?);
                }
                f_list.push(f_idx);
            }
            mesh_from_verts_faces(&v3, &f_list, Some(uv_list)).map_err(eval_err)
        },
    );
    engine.register_fn(
        "project_poly",
        |target: &mut ScriptMesh,
         pts: Array,
         ray_dir: Dynamic,
         offset: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let p2 = dyn_v2_list(&pts, "project_poly.pts")?;
            project_polygon(
                target,
                &p2,
                dyn_v3(&ray_dir, "ray_dir")?,
                dyn_f32(&offset, "offset")?,
                4,
            )
            .map_err(eval_err)
        },
    );
    engine.register_fn(
        "project_poly",
        |target: &mut ScriptMesh,
         pts: Array,
         ray_dir: Dynamic,
         offset: Dynamic,
         rings: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let p2 = dyn_v2_list(&pts, "project_poly.pts")?;
            project_polygon(
                target,
                &p2,
                dyn_v3(&ray_dir, "ray_dir")?,
                dyn_f32(&offset, "offset")?,
                dyn_u32(&rings, "rings")?,
            )
            .map_err(eval_err)
        },
    );
    engine.register_fn(
        "project_stroke",
        |target: &mut ScriptMesh,
         pts: Array,
         half_widths: Dynamic,
         ray_dir: Dynamic,
         offset: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let p2 = dyn_v2_list(&pts, "project_stroke.pts")?;
            let hw = dyn_f32_or_list(&half_widths, "half_widths")?;
            project_stroke(
                target,
                &p2,
                &hw,
                false,
                dyn_v3(&ray_dir, "ray_dir")?,
                dyn_f32(&offset, "offset")?,
            )
            .map_err(eval_err)
        },
    );
    engine.register_fn(
        "project_stroke",
        |target: &mut ScriptMesh,
         pts: Array,
         half_widths: Dynamic,
         closed: bool,
         ray_dir: Dynamic,
         offset: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let p2 = dyn_v2_list(&pts, "project_stroke.pts")?;
            let hw = dyn_f32_or_list(&half_widths, "half_widths")?;
            project_stroke(
                target,
                &p2,
                &hw,
                closed,
                dyn_v3(&ray_dir, "ray_dir")?,
                dyn_f32(&offset, "offset")?,
            )
            .map_err(eval_err)
        },
    );
    engine.register_fn(
        "raycast",
        |target: &mut ScriptMesh, origin: Dynamic, dir: Dynamic| -> Result<Map, Box<EvalAltResult>> {
            let mut out = Map::new();
            if let Some((pos, nrm)) = raycast_mesh(
                target,
                dyn_v3(&origin, "origin")?,
                dyn_v3(&dir, "dir")?,
            ) {
                out.insert("hit".into(), Dynamic::TRUE);
                out.insert("pos".into(), Dynamic::from(pos));
                out.insert("normal".into(), Dynamic::from(nrm));
            } else {
                out.insert("hit".into(), Dynamic::FALSE);
                out.insert("pos".into(), Dynamic::from(Vec3::ZERO));
                out.insert("normal".into(), Dynamic::from(Vec3::Y));
            }
            Ok(out)
        },
    );

    engine.register_fn(
        "deform",
        |ctx: NativeCallContext,
         mesh: &mut ScriptMesh,
         func: FnPtr|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            for p in &mut out.positions {
                let np = func.call_within_context::<Vec3>(&ctx, (Vec3::from_array(*p),))?;
                *p = np.to_array();
            }
            out.recompute_normals();
            Ok(out)
        },
    );
    engine.register_fn(
        "translate",
        |mesh: &mut ScriptMesh, x: Dynamic, y: Dynamic, z: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            out.translate(Vec3::new(
                dyn_f32(&x, "x")?,
                dyn_f32(&y, "y")?,
                dyn_f32(&z, "z")?,
            ));
            Ok(out)
        },
    );
    engine.register_fn(
        "translate",
        |mesh: &mut ScriptMesh, v: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            out.translate(dyn_v3(&v, "delta")?);
            Ok(out)
        },
    );
    engine.register_fn(
        "rotate_deg",
        |mesh: &mut ScriptMesh, rx: Dynamic, ry: Dynamic, rz: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            out.rotate_deg(Vec3::new(
                dyn_f32(&rx, "rx")?,
                dyn_f32(&ry, "ry")?,
                dyn_f32(&rz, "rz")?,
            ));
            Ok(out)
        },
    );
    engine.register_fn(
        "rotate_deg",
        |mesh: &mut ScriptMesh, v: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            out.rotate_deg(dyn_v3(&v, "deg")?);
            Ok(out)
        },
    );
    engine.register_fn(
        "scale",
        |mesh: &mut ScriptMesh, sx: Dynamic, sy: Dynamic, sz: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            out.scale(Vec3::new(
                dyn_f32(&sx, "sx")?,
                dyn_f32(&sy, "sy")?,
                dyn_f32(&sz, "sz")?,
            ));
            Ok(out)
        },
    );
    engine.register_fn(
        "scale",
        |mesh: &mut ScriptMesh, s: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut out = mesh.clone();
            let v = if let Some(vec) = s.clone().try_cast::<Vec3>() {
                vec
            } else if s.is_array() {
                dyn_v3(&s, "scale")?
            } else {
                Vec3::splat(dyn_f32(&s, "scale")?)
            };
            out.scale(v);
            Ok(out)
        },
    );
    engine.register_fn("mirror_x", |mesh: &mut ScriptMesh| -> ScriptMesh {
        let mut out = mesh.clone();
        out.mirror_x();
        out
    });
    engine.register_fn(
        "join",
        |mesh: &mut ScriptMesh, other: ScriptMesh| -> ScriptMesh {
            let mut out = mesh.clone();
            out.join(&other);
            out
        },
    );
    engine.register_fn("recompute_normals", |mesh: &mut ScriptMesh| -> ScriptMesh {
        let mut out = mesh.clone();
        out.recompute_normals();
        out
    });
    engine.register_fn("flat_normals", |mesh: &mut ScriptMesh| -> ScriptMesh {
        let mut out = mesh.clone();
        out.flat_normals();
        out
    });
    engine.register_fn(
        "outline",
        |mesh: &mut ScriptMesh, thickness: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(build_inverted_hull(mesh, dyn_f32(&thickness, "thickness")?))
        },
    );
}

fn upsert_anim_track(
    state: &mut ModelScriptState,
    clip_name: &str,
    target: &str,
    path: &str,
    t: f32,
    val: [f32; 4],
) -> Result<(), Box<EvalAltResult>> {
    let default_interp = state
        .anim_interp
        .get(clip_name)
        .cloned()
        .unwrap_or_else(|| String::from("linear"));
    let clip = state
        .animations
        .get_mut(clip_name)
        .ok_or_else(|| eval_err(format!("unknown animation clip '{clip_name}'")))?;
    if let Some(tr) = clip
        .tracks
        .iter_mut()
        .find(|tr| tr.part == target && tr.path == path)
    {
        tr.keyframes.push((t, val));
    } else {
        clip.tracks.push(ModelAnimTrackSpec {
            part: target.to_string(),
            path: path.to_string(),
            relative: true,
            interpolation: Some(default_interp),
            keyframes: vec![(t, val)],
        });
    }
    Ok(())
}

fn register_builder_api(engine: &mut Engine, state: Rc<RefCell<ModelScriptState>>) {
    let st = state.clone();
    engine.register_fn("model_name", move |name: &str| {
        st.borrow_mut().name = name.to_string();
    });
    let st = state.clone();
    engine.register_fn("model_character", move |flag: bool| {
        st.borrow_mut().character = flag;
    });
    let st = state.clone();
    engine.register_fn("model_anchor_to_ground", move |flag: bool| {
        st.borrow_mut().anchor_to_ground = flag;
    });
    let st = state.clone();
    engine.register_fn("model_bake_ao", move |flag: bool| {
        st.borrow_mut().bake_ao = flag;
    });
    let st = state.clone();
    engine.register_fn("model_ao_mode", move |mode: &str| {
        st.borrow_mut().ao_mode = match mode.trim().to_ascii_lowercase().as_str() {
            "fast" => AoMode::Fast,
            "quality" => AoMode::Quality,
            "off" | "none" => AoMode::Off,
            _ => AoMode::Auto,
        };
    });

    let st = state.clone();
    engine.register_fn(
        "mat",
        move |name: &str, map: Map| -> Result<(), Box<EvalAltResult>> {
            let m = parse_material_map(&map)?;
            st.borrow_mut().materials.insert(name.to_string(), m);
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "cel_mat",
        move |name: &str, lit_hex: &str, shadow_hex: &str| {
            let m = build_cel_material(lit_hex, shadow_hex, 0.0, [0.133, 0.082, 0.071]);
            st.borrow_mut().materials.insert(name.to_string(), m);
        },
    );
    let st = state.clone();
    engine.register_fn(
        "cel_mat",
        move |name: &str,
              lit_hex: &str,
              shadow_hex: &str,
              outline_width: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let m = build_cel_material(
                lit_hex,
                shadow_hex,
                dyn_f32(&outline_width, "outline_width")?,
                [0.133, 0.082, 0.071],
            );
            st.borrow_mut().materials.insert(name.to_string(), m);
            Ok(())
        },
    );
    let st = state.clone();
    engine.register_fn(
        "cel_mat",
        move |name: &str,
              lit_hex: &str,
              shadow_hex: &str,
              outline_width: Dynamic,
              outline_hex: &str|
              -> Result<(), Box<EvalAltResult>> {
            let oc = resolve_color_srgb(outline_hex, None);
            let m = build_cel_material(
                lit_hex,
                shadow_hex,
                dyn_f32(&outline_width, "outline_width")?,
                [oc[0], oc[1], oc[2]],
            );
            st.borrow_mut().materials.insert(name.to_string(), m);
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "clay_mat",
        move |name: &str,
              color_hex: &str,
              shadow_hex: &str,
              wrap: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let m = MeshMaterialSpec {
                color: color_hex.to_string(),
                metallic: 0.0,
                roughness: 0.68,
                toon_steps: 0,
                diffuse_wrap: dyn_f32(&wrap, "wrap")?.clamp(0.0, 1.0),
                shadow_color: (!shadow_hex.trim().is_empty()).then(|| shadow_hex.to_string()),
                ..Default::default()
            };
            st.borrow_mut().materials.insert(name.to_string(), m);
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn("ink_mat", move |name: &str, hex: &str| {
        let m = MeshMaterialSpec {
            color: hex.to_string(),
            unlit: true,
            roughness: 1.0,
            ..Default::default()
        };
        st.borrow_mut().materials.insert(name.to_string(), m);
    });

    let st = state.clone();
    engine.register_fn(
        "add_part",
        move |name: &str, mesh: ScriptMesh, mat_name: &str| -> Result<(), Box<EvalAltResult>> {
            if mesh.positions.is_empty() || mesh.indices.len() < 3 {
                return Err(eval_err(format!("add_part '{name}' received an empty mesh")));
            }
            let mut s = st.borrow_mut();
            let idx = s.parts.len();
            s.part_indices.insert(name.to_string(), idx);
            s.parts.push(super::ScriptPart {
                name: name.to_string(),
                mesh,
                material_name: mat_name.to_string(),
                skin_bind: None,
                vertex_weights: None,
            });
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "add_part_outlined",
        move |name: &str,
              mesh: ScriptMesh,
              mat_name: &str,
              thickness: Dynamic,
              outline_mat: &str|
              -> Result<(), Box<EvalAltResult>> {
            if mesh.positions.is_empty() || mesh.indices.len() < 3 {
                return Err(eval_err(format!(
                    "add_part_outlined '{name}' received an empty mesh"
                )));
            }
            let th = dyn_f32(&thickness, "thickness")?;
            let hull = (th > 1e-6).then(|| build_inverted_hull(&mesh, th));
            let mut s = st.borrow_mut();
            let idx = s.parts.len();
            s.part_indices.insert(name.to_string(), idx);
            s.parts.push(super::ScriptPart {
                name: name.to_string(),
                mesh,
                material_name: mat_name.to_string(),
                skin_bind: None,
                vertex_weights: None,
            });
            if let Some(hmesh) = hull {
                let oname = format!("{name}__outline");
                let oidx = s.parts.len();
                s.part_indices.insert(oname.clone(), oidx);
                s.parts.push(super::ScriptPart {
                    name: oname,
                    mesh: hmesh,
                    material_name: outline_mat.to_string(),
                    skin_bind: None,
                    vertex_weights: None,
                });
            }
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "add_bone",
        move |name: &str, parent: &str, head: Dynamic, tail: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let hv = dyn_v3(&head, "head")?;
            let tv = dyn_v3(&tail, "tail")?;
            st.borrow_mut().skeleton.push(BoneSpec {
                name: name.to_string(),
                parent: (!parent.trim().is_empty()).then(|| parent.to_string()),
                head: hv.to_array(),
                tail: tv.to_array(),
                radius: 0.08,
            });
            Ok(())
        },
    );
    let st = state.clone();
    engine.register_fn(
        "add_bone",
        move |name: &str,
              parent: &str,
              head: Dynamic,
              tail: Dynamic,
              radius: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let hv = dyn_v3(&head, "head")?;
            let tv = dyn_v3(&tail, "tail")?;
            st.borrow_mut().skeleton.push(BoneSpec {
                name: name.to_string(),
                parent: (!parent.trim().is_empty()).then(|| parent.to_string()),
                head: hv.to_array(),
                tail: tv.to_array(),
                radius: dyn_f32(&radius, "radius")?.max(0.001),
            });
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "bind_rigid",
        move |part_name: &str, bone_name: &str| -> Result<(), Box<EvalAltResult>> {
            let mut s = st.borrow_mut();
            let idx = *s
                .part_indices
                .get(part_name)
                .ok_or_else(|| eval_err(format!("bind_rigid: unknown part '{part_name}'")))?;
            s.parts[idx].skin_bind = Some(SkinBindSpec::RigidBone(bone_name.to_string()));
            if let Some(&oidx) = s.part_indices.get(&format!("{part_name}__outline")) {
                s.parts[oidx].skin_bind = Some(SkinBindSpec::RigidBone(bone_name.to_string()));
            }
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "bind_weights",
        move |ctx: NativeCallContext,
              part_name: &str,
              func: FnPtr|
              -> Result<(), Box<EvalAltResult>> {
            let eval_part = |positions: &[[f32; 3]]| -> Result<Vec<Vec<(String, f32)>>, Box<EvalAltResult>> {
                let mut weights = Vec::with_capacity(positions.len());
                for &p in positions {
                    let map = func.call_within_context::<Map>(&ctx, (Vec3::from_array(p),))?;
                    let mut list = Vec::with_capacity(map.len());
                    for (k, v) in map {
                        let w = dyn_f32(&v, "weight")?;
                        if w > 1e-5 {
                            list.push((k.to_string(), w));
                        }
                    }
                    weights.push(list);
                }
                Ok(weights)
            };

            let (main_pos, out_pos) = {
                let s = st.borrow();
                let idx = *s
                    .part_indices
                    .get(part_name)
                    .ok_or_else(|| eval_err(format!("bind_weights: unknown part '{part_name}'")))?;
                let mp = s.parts[idx].mesh.positions.clone();
                let op = s
                    .part_indices
                    .get(&format!("{part_name}__outline"))
                    .map(|&oi| s.parts[oi].mesh.positions.clone());
                (mp, op)
            };

            let mw = eval_part(&main_pos)?;
            let ow = out_pos.as_deref().map(eval_part).transpose()?;

            let mut s = st.borrow_mut();
            let idx = s.part_indices[part_name];
            s.parts[idx].skin_bind = Some(SkinBindSpec::AutoSmooth {
                falloff: 1.0,
                max_bones: 4,
                bones: Vec::new(),
            });
            s.parts[idx].vertex_weights = Some(mw);
            if let (Some(&oidx), Some(w)) = (s.part_indices.get(&format!("{part_name}__outline")), ow) {
                s.parts[oidx].skin_bind = Some(SkinBindSpec::AutoSmooth {
                    falloff: 1.0,
                    max_bones: 4,
                    bones: Vec::new(),
                });
                s.parts[oidx].vertex_weights = Some(w);
            }
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "add_anim",
        move |clip_name: &str, duration: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let dur = dyn_f32(&duration, "duration")?.max(0.05);
            st.borrow_mut().animations.insert(
                clip_name.to_string(),
                ModelAnimClipSpec {
                    duration: dur,
                    looping: true,
                    tracks: Vec::new(),
                    preset: None,
                },
            );
            Ok(())
        },
    );
    let st = state.clone();
    engine.register_fn(
        "add_anim",
        move |clip_name: &str, duration: Dynamic, looping: bool| -> Result<(), Box<EvalAltResult>> {
            let dur = dyn_f32(&duration, "duration")?.max(0.05);
            st.borrow_mut().animations.insert(
                clip_name.to_string(),
                ModelAnimClipSpec {
                    duration: dur,
                    looping,
                    tracks: Vec::new(),
                    preset: None,
                },
            );
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "set_anim_interp",
        move |clip_name: &str, interp: &str| -> Result<(), Box<EvalAltResult>> {
            let norm = match interp.trim().to_ascii_lowercase().as_str() {
                "step" => "step",
                "cubic_spline" | "cubicspline" | "smooth" | "ease_in_out" => "cubic_spline",
                _ => "linear",
            };
            let mut s = st.borrow_mut();
            s.anim_interp.insert(clip_name.to_string(), norm.to_string());
            let clip = s
                .animations
                .get_mut(clip_name)
                .ok_or_else(|| eval_err(format!("set_anim_interp: unknown clip '{clip_name}'")))?;
            for tr in &mut clip.tracks {
                tr.interpolation = Some(norm.to_string());
            }
            Ok(())
        },
    );

    let st = state.clone();
    engine.register_fn(
        "key_rot",
        move |clip_name: &str, target: &str, t: Dynamic, v: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let vec = dyn_v3(&v, "rot_deg")?;
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "rotation_deg",
                dyn_f32(&t, "t")?,
                [vec.x, vec.y, vec.z, 0.0],
            )
        },
    );
    let st = state.clone();
    engine.register_fn(
        "key_rot",
        move |clip_name: &str,
              target: &str,
              t: Dynamic,
              rx: Dynamic,
              ry: Dynamic,
              rz: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "rotation_deg",
                dyn_f32(&t, "t")?,
                [
                    dyn_f32(&rx, "rx")?,
                    dyn_f32(&ry, "ry")?,
                    dyn_f32(&rz, "rz")?,
                    0.0,
                ],
            )
        },
    );

    let st = state.clone();
    engine.register_fn(
        "key_pos",
        move |clip_name: &str, target: &str, t: Dynamic, v: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let vec = dyn_v3(&v, "pos")?;
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "translation",
                dyn_f32(&t, "t")?,
                [vec.x, vec.y, vec.z, 0.0],
            )
        },
    );
    let st = state.clone();
    engine.register_fn(
        "key_pos",
        move |clip_name: &str,
              target: &str,
              t: Dynamic,
              x: Dynamic,
              y: Dynamic,
              z: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "translation",
                dyn_f32(&t, "t")?,
                [
                    dyn_f32(&x, "x")?,
                    dyn_f32(&y, "y")?,
                    dyn_f32(&z, "z")?,
                    0.0,
                ],
            )
        },
    );

    let st = state.clone();
    engine.register_fn(
        "key_scale",
        move |clip_name: &str, target: &str, t: Dynamic, v: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let vec = dyn_v3(&v, "scale")?;
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "scale",
                dyn_f32(&t, "t")?,
                [vec.x, vec.y, vec.z, 0.0],
            )
        },
    );
    let st = state;
    engine.register_fn(
        "key_scale",
        move |clip_name: &str,
              target: &str,
              t: Dynamic,
              sx: Dynamic,
              sy: Dynamic,
              sz: Dynamic|
              -> Result<(), Box<EvalAltResult>> {
            let mut s = st.borrow_mut();
            upsert_anim_track(
                &mut s,
                clip_name,
                target,
                "scale",
                dyn_f32(&t, "t")?,
                [
                    dyn_f32(&sx, "sx")?,
                    dyn_f32(&sy, "sy")?,
                    dyn_f32(&sz, "sz")?,
                    0.0,
                ],
            )
        },
    );
}
