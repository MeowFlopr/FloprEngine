//! Additional Rhai bindings for sweep, branch_loft, modifiers, UV tools, and triangle budget.

use super::ModelScriptState;
use super::bindings::{dyn_f32, dyn_f32_or_list, dyn_u32, dyn_v3, dyn_v3_list, eval_err};
use super::extra_ops::{
    bend_mesh, branch_loft_rhai, crease_normals_mesh, solidify_mesh, stroke_text_3d,
    subdivide_mesh, sweep_profile, taper_mesh, uv_box_mesh, uv_cylindrical_mesh,
    uv_front_tile_mesh, uv_planar_mesh, uv_rect_mesh, weld_mesh,
};
use super::mesh_ops::ScriptMesh;
use crate::branch_loft::BranchNodeSpec;
use rhai::{Array, Dynamic, Engine, EvalAltResult, Map};
use std::cell::RefCell;
use std::rc::Rc;

fn parse_branch_node(map: &Map, idx: usize) -> Result<BranchNodeSpec, Box<EvalAltResult>> {
    let name = map
        .get("name")
        .and_then(|v| v.clone().into_string().ok())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| eval_err(format!("branch_loft node[{idx}] missing 'name'")))?;
    let parent = map
        .get("parent")
        .and_then(|v| v.clone().into_string().ok())
        .filter(|s| !s.trim().is_empty());
    let pos_val = map
        .get("pos")
        .ok_or_else(|| eval_err(format!("branch_loft node '{name}' missing 'pos'")))?;
    let pos = dyn_v3(pos_val, "branch_loft.pos")?.to_array();
    let opt_f32 = |key: &str| -> Result<Option<f32>, Box<EvalAltResult>> {
        match map.get(key) {
            Some(v) if !v.is_unit() => Ok(Some(dyn_f32(v, key)?)),
            _ => Ok(None),
        }
    };
    let offset_xz = if let Some(ov) = map.get("offset_xz")
        && let Ok(arr) = ov.clone().into_array()
        && arr.len() >= 2
    {
        [dyn_f32(&arr[0], "offset_xz.x")?, dyn_f32(&arr[1], "offset_xz.z")?]
    } else {
        [0.0, 0.0]
    };
    Ok(BranchNodeSpec {
        name,
        parent,
        pos,
        radius: opt_f32("radius")?,
        rx: opt_f32("rx")?,
        ry: opt_f32("ry")?,
        rz: opt_f32("rz")?,
        flat_cap: map
            .get("flat_cap")
            .and_then(|v| v.as_bool().ok())
            .unwrap_or(false),
        bone: map
            .get("bone")
            .and_then(|v| v.clone().into_string().ok())
            .filter(|s| !s.trim().is_empty()),
        front_depth: opt_f32("front_depth")?,
        back_depth: opt_f32("back_depth")?,
        offset_xz,
    })
}

fn parse_branch_nodes(arr: &Array) -> Result<Vec<BranchNodeSpec>, Box<EvalAltResult>> {
    let mut nodes = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let map = item
            .clone()
            .try_cast::<Map>()
            .ok_or_else(|| eval_err(format!("branch_loft node[{idx}] must be a map #{{...}}")))?;
        nodes.push(parse_branch_node(&map, idx)?);
    }
    Ok(nodes)
}

fn parse_rect4(v: &Dynamic) -> Result<[f32; 4], Box<EvalAltResult>> {
    let arr = v
        .clone()
        .into_array()
        .map_err(|_| eval_err("uv_rect rect must be [x, y, w, h]"))?;
    if arr.len() < 4 {
        return Err(eval_err("uv_rect rect must have 4 numbers [x, y, w, h]"));
    }
    Ok([
        dyn_f32(&arr[0], "rect.x")?,
        dyn_f32(&arr[1], "rect.y")?,
        dyn_f32(&arr[2], "rect.w")?,
        dyn_f32(&arr[3], "rect.h")?,
    ])
}

pub(super) fn register_extra(engine: &mut Engine, state: Rc<RefCell<ModelScriptState>>) {
    let st = state.clone();
    engine.register_fn(
        "model_target_triangles",
        move |budget: Dynamic| -> Result<(), Box<EvalAltResult>> {
            let n = dyn_u32(&budget, "target_triangles")?;
            st.borrow_mut().target_triangles = (n > 0).then_some(n);
            Ok(())
        },
    );

    engine.register_fn(
        "sweep",
        |spine: Array, rx: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "sweep.spine")?;
            let rxs = dyn_f32_or_list(&rx, "sweep.rx")?;
            sweep_profile(&sp, &rxs, &rxs, "round", 10, true).map_err(eval_err)
        },
    );
    engine.register_fn(
        "sweep",
        |spine: Array, rx: Dynamic, rz: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "sweep.spine")?;
            let rxs = dyn_f32_or_list(&rx, "sweep.rx")?;
            let rzs = dyn_f32_or_list(&rz, "sweep.rz")?;
            sweep_profile(&sp, &rxs, &rzs, "round", 10, true).map_err(eval_err)
        },
    );
    engine.register_fn(
        "sweep",
        |spine: Array,
         rx: Dynamic,
         rz: Dynamic,
         profile: &str|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "sweep.spine")?;
            let rxs = dyn_f32_or_list(&rx, "sweep.rx")?;
            let rzs = dyn_f32_or_list(&rz, "sweep.rz")?;
            sweep_profile(&sp, &rxs, &rzs, profile, 10, true).map_err(eval_err)
        },
    );
    engine.register_fn(
        "sweep",
        |spine: Array,
         rx: Dynamic,
         rz: Dynamic,
         profile: &str,
         sides: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let sp = dyn_v3_list(&spine, "sweep.spine")?;
            let rxs = dyn_f32_or_list(&rx, "sweep.rx")?;
            let rzs = dyn_f32_or_list(&rz, "sweep.rz")?;
            let s = dyn_u32(&sides, "sweep.sides")?;
            sweep_profile(&sp, &rxs, &rzs, profile, s, true).map_err(eval_err)
        },
    );

    engine.register_fn(
        "branch_loft",
        |nodes: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let parsed = parse_branch_nodes(&nodes)?;
            branch_loft_rhai(&parsed, 4, 2).map_err(eval_err)
        },
    );
    engine.register_fn(
        "branch_loft",
        |nodes: Array, sides: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let parsed = parse_branch_nodes(&nodes)?;
            branch_loft_rhai(&parsed, dyn_u32(&sides, "sides")?, 2).map_err(eval_err)
        },
    );
    engine.register_fn(
        "branch_loft",
        |nodes: Array,
         sides: Dynamic,
         subdivisions: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let parsed = parse_branch_nodes(&nodes)?;
            branch_loft_rhai(
                &parsed,
                dyn_u32(&sides, "sides")?,
                dyn_u32(&subdivisions, "subdivisions")?,
            )
            .map_err(eval_err)
        },
    );

    engine.register_fn(
        "subdivide",
        |mesh: &mut ScriptMesh, levels: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(subdivide_mesh(mesh, dyn_u32(&levels, "levels")?, 180.0))
        },
    );
    engine.register_fn(
        "subdivide",
        |mesh: &mut ScriptMesh,
         levels: Dynamic,
         crease_angle_deg: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(subdivide_mesh(
                mesh,
                dyn_u32(&levels, "levels")?,
                dyn_f32(&crease_angle_deg, "crease_angle_deg")?,
            ))
        },
    );
    engine.register_fn(
        "solidify",
        |mesh: &mut ScriptMesh, thickness: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(solidify_mesh(mesh, dyn_f32(&thickness, "thickness")?, 0.0))
        },
    );
    engine.register_fn(
        "solidify",
        |mesh: &mut ScriptMesh,
         thickness: Dynamic,
         offset: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(solidify_mesh(
                mesh,
                dyn_f32(&thickness, "thickness")?,
                dyn_f32(&offset, "offset")?,
            ))
        },
    );
    engine.register_fn(
        "crease_normals",
        |mesh: &mut ScriptMesh, angle_deg: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(crease_normals_mesh(mesh, dyn_f32(&angle_deg, "angle_deg")?))
        },
    );
    engine.register_fn("weld", |mesh: &mut ScriptMesh| -> ScriptMesh {
        weld_mesh(mesh, 1e-4)
    });
    engine.register_fn(
        "weld",
        |mesh: &mut ScriptMesh, epsilon: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(weld_mesh(mesh, dyn_f32(&epsilon, "epsilon")?))
        },
    );
    engine.register_fn(
        "bend",
        |mesh: &mut ScriptMesh,
         angle_deg: Dynamic,
         axis: &str|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(bend_mesh(mesh, dyn_f32(&angle_deg, "angle_deg")?, axis))
        },
    );
    engine.register_fn(
        "taper",
        |mesh: &mut ScriptMesh,
         factor: Dynamic,
         axis: &str|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            Ok(taper_mesh(mesh, dyn_f32(&factor, "factor")?, axis))
        },
    );

    engine.register_fn("uv_planar", |mesh: &mut ScriptMesh| -> ScriptMesh {
        uv_planar_mesh(mesh, "front")
    });
    engine.register_fn(
        "uv_planar",
        |mesh: &mut ScriptMesh, axis: &str| -> ScriptMesh { uv_planar_mesh(mesh, axis) },
    );
    engine.register_fn("uv_cylindrical", |mesh: &mut ScriptMesh| -> ScriptMesh {
        uv_cylindrical_mesh(mesh)
    });
    engine.register_fn("uv_box", |mesh: &mut ScriptMesh| -> ScriptMesh {
        uv_box_mesh(mesh)
    });
    engine.register_fn(
        "uv_rect",
        |mesh: &mut ScriptMesh,
         rect: Dynamic,
         atlas_w: Dynamic,
         atlas_h: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let r = parse_rect4(&rect)?;
            Ok(uv_rect_mesh(
                mesh,
                r,
                dyn_f32(&atlas_w, "atlas_w")?,
                dyn_f32(&atlas_h, "atlas_h")?,
            ))
        },
    );
    engine.register_fn(
        "uv_front_tile",
        |mesh: &mut ScriptMesh,
         face_rect: Dynamic,
         atlas_w: Dynamic,
         atlas_h: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let fr = parse_rect4(&face_rect)?;
            Ok(uv_front_tile_mesh(
                mesh,
                fr,
                fr,
                dyn_f32(&atlas_w, "atlas_w")?,
                dyn_f32(&atlas_h, "atlas_h")?,
            ))
        },
    );
    engine.register_fn(
        "uv_front_tile",
        |mesh: &mut ScriptMesh,
         face_rect: Dynamic,
         back_rect: Dynamic,
         atlas_w: Dynamic,
         atlas_h: Dynamic|
         -> Result<ScriptMesh, Box<EvalAltResult>> {
            let fr = parse_rect4(&face_rect)?;
            let br = parse_rect4(&back_rect)?;
            Ok(uv_front_tile_mesh(
                mesh,
                fr,
                br,
                dyn_f32(&atlas_w, "atlas_w")?,
                dyn_f32(&atlas_h, "atlas_h")?,
            ))
        },
    );
    engine.register_fn(
        "join_all",
        |meshes: Array| -> Result<ScriptMesh, Box<EvalAltResult>> {
            let mut list = Vec::with_capacity(meshes.len());
            for (idx, item) in meshes.into_iter().enumerate() {
                let m = item
                    .try_cast::<ScriptMesh>()
                    .ok_or_else(|| eval_err(format!("join_all[{idx}] must be a ScriptMesh")))?;
                list.push(m);
            }
            Ok(ScriptMesh::join_all(&list))
        },
    );
    engine.register_fn(
        "stroke_text_3d",
        |text: &str, height: Dynamic, tube_radius: Dynamic| -> Result<ScriptMesh, Box<EvalAltResult>> {
            stroke_text_3d(
                text,
                dyn_f32(&height, "height")?,
                dyn_f32(&tube_radius, "tube_radius")?,
            )
            .map_err(eval_err)
        },
    );
}
