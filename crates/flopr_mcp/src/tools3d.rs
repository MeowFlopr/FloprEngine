use flopr_core::{
    Animator3D, Billboard3D, BillboardFacing3D, BodyType3D, CharacterController3D, Collider3D,
    ColliderShape3D, EngineWorld, EntityData, LightKind3D, MeshKind, ParticleEmitter3D,
    RigidBody3D, SkyMode3D, TonemapMode3D,
};
use flopr_mesh::spec::Model3DSpec;
use flopr_render::SceneRenderer;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

pub(crate) mod lighting_compare;
mod material3d_patch;
mod model_sources;
mod schema;
pub(crate) mod stage3_catalog;

pub(crate) use schema::{
    engine_api_3d_section, mesh_schema, tool_definition_generate_model3d,
    tool_definition_inspect_materials,
};

pub(crate) fn execute_inspect_materials(
    world: &flopr_core::EngineWorld,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let entity_name = args.get("entity").and_then(|v| v.as_str());
    let entity_id = args.get("entity_id").and_then(|v| v.as_u64());
    let report = flopr_core::inspect_scene_materials(world, entity_name, entity_id);
    Ok((
        serde_json::to_value(report).map_err(|e| e.to_string())?,
        None,
    ))
}

use crate::{parse_color as c4, parse_vec2 as v2, parse_vec3 as v3};

fn opt_str(val: &Value) -> Option<String> {
    if val.is_null() {
        return None;
    }
    val.as_str()
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
}

pub(crate) fn apply_entity_patch_3d(
    world: &EngineWorld,
    data: &mut EntityData,
    args: &Value,
) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    if args.get("mesh").is_some_and(Value::is_null) {
        data.mesh = None;
    } else if let Some(m_val) = args.get("mesh") {
        if !m_val.is_object() { return Err("mesh must be an object or null".into()); }
        let mut m = data.mesh.clone().unwrap_or_default();
        if let Some(color) = m_val.get("color").and_then(crate::parse_color) { m.color = color; }
        if let Some(unlit) = m_val.get("unlit").and_then(Value::as_bool) { m.unlit = unlit; }
        if let Some(kind_str) = m_val.get("kind").and_then(|v| v.as_str()) {
            m.kind = match kind_str.trim().to_ascii_lowercase().as_str() {
                "plane" => MeshKind::Plane,
                "pyramid" => MeshKind::Pyramid,
                "sphere" => MeshKind::Sphere,
                "capsule" => MeshKind::Capsule,
                "cylinder" => MeshKind::Cylinder,
                "cone" => MeshKind::Cone,
                "torus" => MeshKind::Torus,
                "asset" | "gltf" | "glb" => MeshKind::Asset,
                "cube" => MeshKind::Cube,
                other => return Err(format!("Unknown mesh kind '{other}'. Use an engine primitive or asset with asset_path.")),
            };
        }
        if let Some(ap) = m_val.get("asset_path") {
            m.asset_path = opt_str(ap);
            if m.asset_path.is_some() && m_val.get("kind").is_none() {
                m.kind = MeshKind::Asset;
            }
        }
        if let Some(sm) = m_val.get("submesh").and_then(|v| v.as_u64()) {
            m.submesh = sm as u32;
        }
        if let Some(cs) = m_val.get("cast_shadows").and_then(|v| v.as_bool()) {
            m.cast_shadows = cs;
        }
        if let Some(rs) = m_val.get("receive_shadows").and_then(|v| v.as_bool()) {
            m.receive_shadows = rs;
        }
        data.mesh = Some(m);
    }

    if let Some(tv) = args.get("terrain3d") {
        if tv.is_null() {
            data.terrain3d = None;
        } else {
            let mut t = data.terrain3d.clone().unwrap_or_default();
            if let Some(w) = tv.get("width").and_then(|v| v.as_f64()) {
                t.width = (w as f32).clamp(2.0, 2000.0);
            }
            if let Some(d) = tv.get("depth").and_then(|v| v.as_f64()) {
                t.depth = (d as f32).clamp(2.0, 2000.0);
            }
            if let Some(hs) = tv.get("height_scale").and_then(|v| v.as_f64()) {
                t.height_scale = (hs as f32).clamp(0.0, 500.0);
            }
            if let Some(rx) = tv.get("resolution_x").and_then(|v| v.as_u64()) {
                t.resolution_x = (rx as u32).clamp(4, 192);
            }
            if let Some(rz) = tv.get("resolution_z").and_then(|v| v.as_u64()) {
                t.resolution_z = (rz as u32).clamp(4, 192);
            }
            if let Some(seed) = tv.get("seed").and_then(|v| v.as_u64()) {
                t.seed = seed as u32;
            }
            if let Some(ps) = tv.get("preset").and_then(|v| v.as_str())
                && let Some(p) = flopr_core::TerrainPreset3D::from_str_loose(ps)
            {
                t.preset = p;
            }
            if let Some(nf) = tv.get("noise_frequency").and_then(|v| v.as_f64()) {
                t.noise_frequency = (nf as f32).clamp(0.001, 2.0);
            }
            if let Some(oc) = tv.get("octaves").and_then(|v| v.as_u64()) {
                t.octaves = (oc as u8).clamp(1, 8);
            }
            if let Some(ut) = tv.get("uv_tile").and_then(|v| v.as_f64()) {
                t.uv_tile = (ut as f32).clamp(0.25, 256.0);
            }
            if let Some(fz) = tv.get("flatten_zones").and_then(|v| v.as_array()) {
                let mut zones = Vec::with_capacity(fz.len());
                for item in fz {
                    let center = item.get("center").and_then(v2).unwrap_or([0.0, 0.0]);
                    let radius = item.get("radius").and_then(|v| v.as_f64()).unwrap_or(6.0) as f32;
                    let height = item.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let blend = item.get("blend").and_then(|v| v.as_f64()).unwrap_or(4.0) as f32;
                    zones.push(flopr_core::TerrainFlattenZone {
                        center,
                        radius: radius.max(0.1),
                        height,
                        blend: blend.max(0.1),
                    });
                }
                t.flatten_zones = zones;
            }
            if let Some(c) = tv.get("low_color").and_then(v3) {
                t.low_color = c;
            }
            if let Some(c) = tv.get("mid_color").and_then(v3) {
                t.mid_color = c;
            }
            if let Some(c) = tv.get("slope_color").and_then(v3) {
                t.slope_color = c;
            }
            if let Some(c) = tv.get("high_color").and_then(v3) {
                t.high_color = c;
            }
            if let Some(cs) = tv.get("cast_shadows").and_then(|v| v.as_bool()) {
                t.cast_shadows = cs;
            }
            if let Some(rs) = tv.get("receive_shadows").and_then(|v| v.as_bool()) {
                t.receive_shadows = rs;
            }
            if let Some(col) = tv.get("collider").and_then(|v| v.as_bool()) {
                t.collider = col;
            }
            data.terrain3d = Some(t);
        }
    }

    if let Some(cam_val) = args.get("camera")
        && !cam_val.is_null()
        && let Some(cam) = data.camera.as_mut()
    {
        if let Some(n) = cam_val.get("near").and_then(|v| v.as_f64()) {
            cam.near = (n as f32).max(0.001);
        }
        if let Some(f) = cam_val.get("far").and_then(|v| v.as_f64()) {
            cam.far = (f as f32).max(1.0);
        }
        if let Some(utr) = cam_val.get("use_transform_rotation").and_then(|v| v.as_bool()) {
            cam.use_transform_rotation = utr;
        }
    }

    if let Some(mv) = args.get("material3d") {
        warnings.extend(material3d_patch::apply_material3d_patch(world, data, mv)?);
    }

    if let Some(lv) = args.get("light3d") {
        if lv.is_null() {
            data.light3d = None;
        } else {
            let mut l = data.light3d.unwrap_or_default();
            if let Some(kind_str) = lv.get("kind").and_then(|v| v.as_str()) {
                let range = lv.get("range").and_then(|v| v.as_f64()).unwrap_or(12.0) as f32;
                l.kind = match kind_str.trim().to_ascii_lowercase().as_str() {
                    "directional" | "sun" => LightKind3D::Directional,
                    "spot" => LightKind3D::Spot {
                        range: range.max(0.5),
                        inner_cone_deg: lv
                            .get("inner_cone_deg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(20.0) as f32,
                        outer_cone_deg: lv
                            .get("outer_cone_deg")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(38.0) as f32,
                    },
                    "area" | "rect" => LightKind3D::Area {
                        width: lv
                            .get("width")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(2.0) as f32,
                        height: lv
                            .get("height")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1.0) as f32,
                        range: range.max(0.5),
                        double_sided: lv
                            .get("double_sided")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                    },
                    _ => LightKind3D::Point {
                        range: range.max(0.5),
                    },
                };
            } else if let Some(range) = lv.get("range").and_then(|v| v.as_f64()) {
                match &mut l.kind {
                    LightKind3D::Point { range: r } => *r = (range as f32).max(0.5),
                    LightKind3D::Spot { range: r, .. } => *r = (range as f32).max(0.5),
                    LightKind3D::Area { range: r, .. } => *r = (range as f32).max(0.5),
                    LightKind3D::Directional => {}
                }
            }
            if let LightKind3D::Area {
                width,
                height,
                double_sided,
                ..
            } = &mut l.kind
            {
                if let Some(w) = lv.get("width").and_then(|v| v.as_f64()) {
                    *width = (w as f32).max(0.05);
                }
                if let Some(h) = lv.get("height").and_then(|v| v.as_f64()) {
                    *height = (h as f32).max(0.05);
                }
                if let Some(ds) = lv.get("double_sided").and_then(|v| v.as_bool()) {
                    *double_sided = ds;
                }
            }
            if let Some(c) = lv.get("color").and_then(v3) {
                l.color = c;
            }
            if let Some(i) = lv.get("intensity").and_then(|v| v.as_f64()) {
                l.intensity = (i as f32).max(0.0);
            }
            if let Some(cs) = lv.get("cast_shadows").and_then(|v| v.as_bool()) {
                l.cast_shadows = cs;
            }
            if let Some(en) = lv.get("enabled").and_then(|v| v.as_bool()) {
                l.enabled = en;
            }
            if let Some(vol) = lv.get("volumetric").and_then(|v| v.as_f64()) {
                l.volumetric = (vol as f32).clamp(0.0, 10.0);
            }
            if let Some(sb) = lv.get("shadow_bias").and_then(|v| v.as_f64()) {
                l.shadow_bias = (sb as f32).clamp(0.0001, 0.05);
            }
            data.light3d = Some(l);
        }
    }

    if let Some(bv) = args.get("billboard3d") {
        if bv.is_null() {
            data.billboard3d = None;
        } else {
            let mut bb = data.billboard3d.clone().unwrap_or(Billboard3D::default());
            if let Some(sz) = bv.get("size").and_then(v2) {
                bb.size = sz;
            }
            if let Some(pv) = bv.get("pivot").and_then(v2) {
                bb.pivot = pv;
            }
            if let Some(c) = bv.get("color").and_then(c4) {
                bb.color = c;
            }
            if let Some(t) = bv.get("texture") {
                bb.texture = opt_str(t);
            }
            if let Some(pa) = bv.get("pixel_art").and_then(|v| v.as_bool()) {
                bb.pixel_art = pa;
            }
            if let Some(f) = bv.get("facing").and_then(|v| v.as_str()) {
                let parsed = match f.to_ascii_lowercase().as_str() {
                    "cylindrical" => Some(BillboardFacing3D::Cylindrical),
                    "fixed" => Some(BillboardFacing3D::Fixed),
                    "spherical" => Some(BillboardFacing3D::Spherical),
                    _ => None,
                };
                if let Some(mode) = parsed {
                    bb.facing = Some(mode);
                    bb.cylindrical = mode == BillboardFacing3D::Cylindrical;
                }
            } else if let Some(cyl) = bv.get("cylindrical").and_then(|v| v.as_bool()) {
                bb.cylindrical = cyl;
                bb.facing = Some(if cyl {
                    BillboardFacing3D::Cylindrical
                } else {
                    BillboardFacing3D::Spherical
                });
            }
            if let Some(arr) = bv.get("sheet_grid").and_then(|v| v.as_array())
                && arr.len() >= 2
                && let (Some(c), Some(r)) = (arr[0].as_u64(), arr[1].as_u64())
            {
                bb.sheet_grid = [c.clamp(1, 256) as u32, r.clamp(1, 256) as u32];
            }
            if let Some(fr) = bv.get("frame").and_then(|v| v.as_u64()) {
                bb.frame = fr as u32;
            }
            if let Some(fx) = bv.get("flip_x").and_then(|v| v.as_bool()) {
                bb.flip_x = fx;
            }
            if let Some(fy) = bv.get("flip_y").and_then(|v| v.as_bool()) {
                bb.flip_y = fy;
            }
            if let Some(u) = bv.get("unlit").and_then(|v| v.as_bool()) {
                bb.unlit = u;
            }
            if let Some(cs) = bv.get("cast_shadows").and_then(|v| v.as_bool()) {
                bb.cast_shadows = cs;
            }
            if let Some(rs) = bv.get("receive_shadows").and_then(|v| v.as_bool()) {
                bb.receive_shadows = rs;
            }
            if let Some(ac) = bv.get("alpha_cutoff").and_then(|v| v.as_f64()) {
                bb.alpha_cutoff = (ac as f32).clamp(0.0, 1.0);
            }
            data.billboard3d = Some(bb);
        }
    }

    if let Some(pv) = args.get("particles3d") {
        if pv.is_null() {
            data.particles3d = None;
        } else {
            let mut p = data
                .particles3d
                .clone()
                .unwrap_or_else(ParticleEmitter3D::default);
            if let Ok(parsed) = serde_json::from_value::<ParticleEmitter3D>(pv.clone()) {
                p = parsed;
            } else {
                if let Some(v) = pv.get("emitting").and_then(|v| v.as_bool()) {
                    p.emitting = v;
                }
                if let Some(v) = pv.get("rate").and_then(|v| v.as_f64()) {
                    p.rate = v.max(0.0) as f32;
                }
                if let Some(v) = pv.get("direction").and_then(v3) {
                    p.direction = v;
                }
                if let Some(v) = pv.get("gravity").and_then(v3) {
                    p.gravity = v;
                }
                if let Some(v) = pv.get("color_start").and_then(c4) {
                    p.color_start = v;
                }
                if let Some(v) = pv.get("color_end").and_then(c4) {
                    p.color_end = v;
                }
            }
            data.particles3d = Some(p);
        }
    }

    if let Some(av) = args.get("animator3d") {
        if av.is_null() {
            data.animator3d = None;
        } else {
            let mut a = data.animator3d.clone().unwrap_or_else(Animator3D::default);
            if let Some(cc) = av.get("current_clip").and_then(|v| v.as_str()) {
                a.current_clip = cc.to_string();
            }
            if let Some(p) = av.get("playing").and_then(|v| v.as_bool()) {
                a.playing = p;
            }
            if let Some(l) = av.get("looping").and_then(|v| v.as_bool()) {
                a.looping = l;
            }
            if let Some(s) = av.get("speed").and_then(|v| v.as_f64()) {
                a.speed = s as f32;
            }
            data.animator3d = Some(a);
        }
    }

    if let Some(cv) = args.get("collider3d") {
        if cv.is_null() {
            data.collider3d = None;
        } else {
            let mut col = data.collider3d.clone().unwrap_or_else(Collider3D::default);
            if let Some(sh) = cv.get("shape").and_then(|v| v.as_str()) {
                col.shape = match sh.trim().to_ascii_lowercase().as_str() {
                    "sphere" => ColliderShape3D::Sphere {
                        radius: cv
                            .get("radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.5) as f32,
                    },
                    "capsule" => ColliderShape3D::Capsule {
                        radius: cv
                            .get("radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.38) as f32,
                        half_height: cv
                            .get("half_height")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.55) as f32,
                    },
                    "cylinder" => ColliderShape3D::Cylinder {
                        radius: cv
                            .get("radius")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.5) as f32,
                        half_height: cv
                            .get("half_height")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.5) as f32,
                    },
                    "trimesh" => ColliderShape3D::TriMesh,
                    _ => ColliderShape3D::Box {
                        half_extents: cv
                            .get("half_extents")
                            .and_then(v3)
                            .unwrap_or([0.5, 0.5, 0.5]),
                    },
                };
            } else if let Some(he) = cv.get("half_extents").and_then(v3) {
                col.shape = ColliderShape3D::Box { half_extents: he };
            }
            if let Some(off) = cv.get("offset").and_then(v3) {
                col.offset = off;
            }
            if let Some(b) = cv.get("is_static").and_then(|v| v.as_bool()) {
                col.is_static = b;
            }
            if let Some(b) = cv.get("is_trigger").and_then(|v| v.as_bool()) {
                col.is_trigger = b;
            }
            if let Some(b) = cv.get("ccd").and_then(|v| v.as_bool()) {
                col.ccd = b;
            }
            if let Some(f) = cv.get("restitution").and_then(|v| v.as_f64()) {
                col.restitution = (f as f32).clamp(0.0, 1.0);
            }
            if let Some(f) = cv.get("friction").and_then(|v| v.as_f64()) {
                col.friction = (f as f32).max(0.0);
            }
            if let Some(l) = cv.get("layer").and_then(|v| v.as_u64()) {
                col.layer = l as u32;
            }
            if let Some(m) = cv.get("mask").and_then(|v| v.as_u64()) {
                col.mask = m as u32;
            }
            data.collider3d = Some(col);
        }
    }

    if let Some(rv) = args.get("rigidbody3d") {
        if rv.is_null() {
            data.rigidbody3d = None;
        } else {
            let mut rb = data.rigidbody3d.unwrap_or_else(RigidBody3D::default);
            if let Some(bt) = rv.get("body_type").and_then(|v| v.as_str()) {
                rb.body_type = match bt.trim().to_ascii_lowercase().as_str() {
                    "static" => BodyType3D::Static,
                    "kinematic" => BodyType3D::Kinematic,
                    _ => BodyType3D::Dynamic,
                };
            }
            if let Some(gs) = rv.get("gravity_scale").and_then(|v| v.as_f64()) {
                rb.gravity_scale = gs as f32;
            }
            if let Some(ld) = rv.get("linear_damping").and_then(|v| v.as_f64()) {
                rb.linear_damping = (ld as f32).max(0.0);
            }
            if let Some(ad) = rv.get("angular_damping").and_then(|v| v.as_f64()) {
                rb.angular_damping = (ad as f32).max(0.0);
            }
            if let Some(m) = rv.get("mass").and_then(|v| v.as_f64()) {
                rb.mass = (m as f32).max(0.01);
            }
            if let Some(ms) = rv.get("max_speed").and_then(|v| v.as_f64()) {
                rb.max_speed = (ms as f32).max(0.0);
            }
            if let Some(lr) = rv.get("lock_rotation").and_then(|v| v.as_array())
                && lr.len() >= 3
            {
                rb.lock_rotation = [
                    lr[0].as_bool().unwrap_or(false),
                    lr[1].as_bool().unwrap_or(false),
                    lr[2].as_bool().unwrap_or(false),
                ];
            }
            data.rigidbody3d = Some(rb);
        }
    }

    if let Some(ccv) = args.get("character3d") {
        if ccv.is_null() {
            data.character3d = None;
        } else {
            let mut ch = data
                .character3d
                .unwrap_or_else(CharacterController3D::default);
            if let Some(v) = ccv.get("radius").and_then(|v| v.as_f64()) {
                ch.radius = (v as f32).max(0.05);
            }
            if let Some(v) = ccv.get("half_height").and_then(|v| v.as_f64()) {
                ch.half_height = (v as f32).max(0.05);
            }
            if let Some(v) = ccv.get("max_slope_deg").and_then(|v| v.as_f64()) {
                ch.max_slope_deg = (v as f32).clamp(5.0, 85.0);
            }
            if let Some(v) = ccv.get("step_height").and_then(|v| v.as_f64()) {
                ch.step_height = (v as f32).max(0.0);
            }
            if let Some(v) = ccv.get("skin_width").and_then(|v| v.as_f64()) {
                ch.skin_width = (v as f32).max(0.001);
            }
            if let Some(v) = ccv.get("ground_snap").and_then(|v| v.as_f64()) {
                ch.ground_snap = (v as f32).max(0.0);
            }
            if let Some(v) = ccv.get("enabled").and_then(|v| v.as_bool()) {
                ch.enabled = v;
            }
            data.character3d = Some(ch);
        }
    }

    if let Some(pv) = args.get("reflection_probe3d") {
        if pv.is_null() {
            data.reflection_probe3d = None;
        } else {
            let mut probe = data.reflection_probe3d.clone().unwrap_or_default();
            if let Some(ext) = pv.get("box_extents").and_then(v3) {
                probe.box_extents = [ext[0].max(0.25), ext[1].max(0.25), ext[2].max(0.25)];
            }
            if let Some(v) = pv.get("intensity").and_then(|v| v.as_f64()) {
                probe.intensity = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("blend_distance").and_then(|v| v.as_f64()) {
                probe.blend_distance = (v as f32).max(0.01);
            }
            if let Some(v) = pv.get("priority").and_then(|v| v.as_i64()) {
                probe.priority = v as i32;
            }
            if let Some(v) = pv.get("bake_dirty").and_then(|v| v.as_bool()) {
                probe.bake_dirty = v;
            }
            if let Some(v) = pv.get("indoor_only").and_then(|v| v.as_bool()) {
                probe.indoor_only = v;
            }
            data.reflection_probe3d = Some(probe);
        }
    }

    if let Some(dv) = args.get("decal3d") {
        if dv.is_null() {
            data.decal3d = None;
        } else {
            let mut decal = data.decal3d.clone().unwrap_or_default();
            if let Some(sz) = dv.get("size").and_then(v3) {
                decal.size = [sz[0].max(0.05), sz[1].max(0.05), sz[2].max(0.05)];
            }
            if let Some(tp) = dv.get("texture_path").and_then(|v| v.as_str()) {
                decal.texture_path = tp.to_string();
            }
            if let Some(col) = dv.get("color").and_then(crate::parse_helpers::parse_color) {
                decal.color = col;
            }
            if let Some(v) = dv.get("roughness").and_then(|v| v.as_f64()) {
                decal.roughness = (v as f32).clamp(0.04, 1.0);
            }
            if let Some(v) = dv.get("normal_strength").and_then(|v| v.as_f64()) {
                decal.normal_strength = (v as f32).clamp(0.0, 2.0);
            }
            if let Some(v) = dv.get("opacity").and_then(|v| v.as_f64()) {
                decal.opacity = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(v) = dv.get("layer_order").and_then(|v| v.as_i64()) {
                decal.layer_order = v as i32;
            }
            data.decal3d = Some(decal);
        }
    }

    Ok(warnings)
}

pub(crate) fn apply_scene_settings_3d(world: &mut EngineWorld, args: &Value) {
    let Some(ev) = args.get("env3d") else {
        return;
    };
    if ev.is_null() {
        world.env3d = flopr_core::Environment3D::default();
        return;
    }
    let e = &mut world.env3d;
    if let Some(preset_name) = ev
        .get("preset")
        .or_else(|| ev.get("lighting_preset"))
        .and_then(|v| v.as_str())
        && let Some(preset_env) = flopr_core::Environment3D::from_preset(preset_name)
    {
        *e = preset_env;
    }
    if let Some(sm) = ev.get("sky_mode").and_then(|v| v.as_str()) {
        e.sky_mode = match sm.trim().to_ascii_lowercase().as_str() {
            "gradient" => SkyMode3D::Gradient,
            "solid" | "solid_color" | "solidcolor" => SkyMode3D::SolidColor,
            "hdri" => SkyMode3D::Hdri,
            _ => SkyMode3D::Procedural,
        };
    }
    if let Some(c) = ev.get("sky_top_color").and_then(v3) {
        e.sky_top_color = c;
    }
    if let Some(c) = ev.get("sky_horizon_color").and_then(v3) {
        e.sky_horizon_color = c;
    }
    if let Some(c) = ev.get("sky_ground_color").and_then(v3) {
        e.sky_ground_color = c;
    }
    if let Some(d) = ev.get("sun_direction").and_then(v3) {
        e.sun_direction = d;
    }
    if let Some(c) = ev.get("sun_color").and_then(v3) {
        e.sun_color = c;
    }
    if let Some(v) = ev.get("sun_intensity").and_then(|v| v.as_f64()) {
        e.sun_intensity = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("ambient_intensity").and_then(|v| v.as_f64()) {
        e.ambient_intensity = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("ibl_intensity").and_then(|v| v.as_f64()) {
        e.ibl_intensity = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("fog_enabled").and_then(|v| v.as_bool()) {
        e.fog_enabled = v;
    }
    if let Some(c) = ev.get("fog_color").and_then(v3) {
        e.fog_color = c;
    }
    if let Some(v) = ev.get("fog_density").and_then(|v| v.as_f64()) {
        e.fog_density = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("fog_start").and_then(|v| v.as_f64()) {
        e.fog_start = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("fog_end").and_then(|v| v.as_f64()) {
        e.fog_end = (v as f32).max(1.0);
    }
    if let Some(v) = ev.get("exposure").and_then(|v| v.as_f64()) {
        e.exposure = (v as f32).clamp(0.05, 8.0);
    }
    if let Some(tm) = ev.get("tonemap").and_then(|v| v.as_str()) {
        e.tonemap = match tm.trim().to_ascii_lowercase().as_str() {
            "agx" => TonemapMode3D::AgX,
            "neutral" => TonemapMode3D::Neutral,
            "reinhard" => TonemapMode3D::Reinhard,
            "none" => TonemapMode3D::None,
            _ => TonemapMode3D::Aces,
        };
    }
    if let Some(v) = ev.get("shadows_enabled").and_then(|v| v.as_bool()) {
        e.shadows_enabled = v;
    }
    if let Some(v) = ev.get("shadow_distance").and_then(|v| v.as_f64()) {
        e.shadow_distance = (v as f32).clamp(5.0, 500.0);
    }
    if let Some(v) = ev.get("shadow_bias").and_then(|v| v.as_f64()) {
        e.shadow_bias = (v as f32).clamp(0.0001, 0.05);
    }
    if let Some(v) = ev.get("cloud_coverage").and_then(|v| v.as_f64()) {
        e.cloud_coverage = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(v) = ev.get("cloud_speed").and_then(|v| v.as_f64()) {
        e.cloud_speed = (v as f32).clamp(-1.0, 1.0);
    }
    if let Some(v) = ev.get("horizon_haze").and_then(|v| v.as_f64()) {
        e.horizon_haze = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(hp) = ev.get("hdri_path") {
        e.hdri_path = hp
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
    }
    if let Some(v) = ev.get("hdri_rotation_deg").and_then(|v| v.as_f64()) {
        e.hdri_rotation_deg = v as f32;
    }
    if let Some(v) = ev.get("fog_height_falloff").and_then(|v| v.as_f64()) {
        e.fog_height_falloff = (v as f32).max(0.0);
    }
    if let Some(v) = ev.get("fog_base_height").and_then(|v| v.as_f64()) {
        e.fog_base_height = v as f32;
    }
    if let Some(v) = ev.get("volumetric_intensity").and_then(|v| v.as_f64()) {
        e.volumetric_intensity = (v as f32).clamp(0.0, 5.0);
    }
    if let Some(v) = ev.get("volumetric_anisotropy").and_then(|v| v.as_f64()) {
        e.volumetric_anisotropy = (v as f32).clamp(-0.85, 0.92);
    }
    if let Some(v) = ev.get("volumetric_steps").and_then(|v| v.as_u64()) {
        e.volumetric_steps = (v as u32).clamp(8, 48);
    }
    if let Some(v) = ev.get("dof_enabled").and_then(|v| v.as_bool()) {
        e.dof_enabled = v;
    }
    if let Some(v) = ev.get("dof_focus_distance").and_then(|v| v.as_f64()) {
        e.dof_focus_distance = (v as f32).max(0.1);
    }
    if let Some(v) = ev.get("dof_focus_range").and_then(|v| v.as_f64()) {
        e.dof_focus_range = (v as f32).max(0.25);
    }
    if let Some(v) = ev.get("dof_bokeh_radius").and_then(|v| v.as_f64()) {
        e.dof_bokeh_radius = (v as f32).clamp(0.0, 24.0);
    }
    if let Some(v) = ev.get("grade_temperature").and_then(|v| v.as_f64()) {
        e.grade_temperature = (v as f32).clamp(-1.0, 1.0);
    }
    if let Some(v) = ev.get("grade_tint").and_then(|v| v.as_f64()) {
        e.grade_tint = (v as f32).clamp(-1.0, 1.0);
    }
    if let Some(v) = ev.get("grade_saturation").and_then(|v| v.as_f64()) {
        e.grade_saturation = (v as f32).clamp(0.0, 3.0);
    }
    if let Some(v) = ev.get("grade_contrast").and_then(|v| v.as_f64()) {
        e.grade_contrast = (v as f32).clamp(0.2, 3.0);
    }
    if let Some(c) = ev.get("grade_lift").and_then(v3) {
        e.grade_lift = c;
    }
    if let Some(c) = ev.get("grade_gamma").and_then(v3) {
        e.grade_gamma = c;
    }
    if let Some(c) = ev.get("grade_gain").and_then(v3) {
        e.grade_gain = c;
    }
    if let Some(v) = ev.get("film_grain").and_then(|v| v.as_f64()) {
        e.film_grain = (v as f32).clamp(0.0, 0.4);
    }
    if let Some(v) = ev.get("ssr_enabled").and_then(|v| v.as_bool()) {
        e.ssr_enabled = v;
    }
    if let Some(v) = ev.get("ssr_intensity").and_then(|v| v.as_f64()) {
        e.ssr_intensity = (v as f32).clamp(0.0, 2.0);
    }
    if let Some(v) = ev.get("contact_shadows").and_then(|v| v.as_bool()) {
        e.contact_shadows = v;
    }
    if let Some(v) = ev.get("fxaa_enabled").and_then(|v| v.as_bool()) {
        e.fxaa_enabled = v;
    }
}

fn normalize_model3d_args(args: &Value, rel: &str) -> Value {
    let mut normalized = args.clone();
    if let Some(obj) = normalized.as_object_mut() {
        if !obj.contains_key("name") {
            let stem = std::path::Path::new(rel)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Model3D");
            obj.insert(String::from("name"), Value::String(stem.to_string()));
        }
        if let Some(parts) = obj.get_mut("parts").and_then(|v| v.as_array_mut()) {
            for (idx, item) in parts.iter_mut().enumerate() {
                if let Some(raw) = item.as_str()
                    && let Ok(parsed) = serde_json::from_str::<Value>(raw)
                {
                    *item = parsed;
                }
                if let Some(pobj) = item.as_object_mut()
                    && !pobj.contains_key("name")
                {
                    pobj.insert(String::from("name"), Value::String(format!("part_{idx}")));
                }
            }
        }
    }
    normalized
}

pub(crate) fn execute_generate_model3d(
    world: &EngineWorld,
    args: &Value,
    full_path: PathBuf,
    rel: &str,
    gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let mut inline_rhai_script: Option<String> = None;
    let target_triangles_ov = args
        .get("target_triangles")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .filter(|&n| n > 0);
    let actor = args["role"] == "character";
    let character_ov = args.get("character").and_then(Value::as_bool).or(actor.then_some(true));
    let out_parent = full_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(std::path::Path::to_path_buf);
    let (mut spec, mut compiled, source_paths, is_rhai_script) =
        if let Some(sf_val) = args.get("script_file").and_then(|v| v.as_str()) {
            let sf = sf_val.trim();
            if sf.is_empty() {
                return Err(String::from("script_file must not be empty"));
            }
            let p = std::path::Path::new(sf);
            let resolved_script = if p.is_absolute() {
                Some(p.to_path_buf())
            } else if let Some(root) = &world.project_root {
                Some(root.join(p))
            } else if let Some(parent) = &out_parent
                && parent.join(p).is_file()
            {
                Some(parent.join(p))
            } else {
                Some(p.to_path_buf())
            };
            let script_src = if p.is_absolute() || world.project_root.is_none() {
                let target = resolved_script.as_deref().unwrap_or(p);
                fs::read_to_string(target)
                    .map_err(|e| format!("Could not read script_file '{sf}': {e}"))?
            } else {
                world
                    .read_project_string(sf)
                    .map_err(|e| format!("Could not read script_file '{sf}': {e}"))?
            };
            let script_parent = resolved_script
                .as_ref()
                .and_then(|d| fs::canonicalize(d).ok())
                .and_then(|d| d.parent().map(std::path::Path::to_path_buf));
            let sources: Vec<PathBuf> = resolved_script
                .and_then(|d| fs::canonicalize(d).ok())
                .into_iter()
                .collect();
            let eff_root = world
                .project_root
                .as_deref()
                .or(script_parent.as_deref())
                .or(out_parent.as_deref());
            let (compiled, spec) = flopr_mesh::compile_rhai_to_glb_with_options(
                &script_src,
                eff_root,
                target_triangles_ov,
                character_ov,
            )
            .map_err(|e| e.to_string())?;
            (spec, compiled, sources, true)
        } else if let Some(script_src) = args.get("script").and_then(|v| v.as_str()) {
            let eff_root = world.project_root.as_deref().or(out_parent.as_deref());
            let (compiled, spec) = flopr_mesh::compile_rhai_to_glb_with_options(
                script_src,
                eff_root,
                target_triangles_ov,
                character_ov,
            )
            .map_err(|e| e.to_string())?;
            inline_rhai_script = Some(script_src.to_string());
            (spec, compiled, Vec::new(), true)
        } else {
            let (mut spec, source_paths, standalone_base) = if let Some(files) = args.get("spec_files") {
                model_sources::load(world, args, files, out_parent.as_deref())?
            } else if let Some(ron_str) = args.get("spec_ron").and_then(|v| v.as_str()) {
                let spec =
                    Model3DSpec::from_ron(ron_str).map_err(|e| format!("Invalid spec_ron: {e}"))?;
                (spec, Vec::new(), None)
            } else {
                let mut norm = normalize_model3d_args(args, rel);
                if args["role"] != "environment" && args.get("resolution").is_none() {
                    norm["resolution"] = json!(if character_ov == Some(true) { 56 } else { 40 });
                }
                let spec = serde_json::from_value(norm)
                    .map_err(|e| format!("Invalid model3d spec: {e}"))?;
                (spec, Vec::new(), None)
            };
            if let Some(character) = character_ov {
                spec.character = character;
            }
            let eff_root = world
                .project_root
                .as_deref()
                .or(standalone_base.as_deref())
                .or(out_parent.as_deref());
            let compiled = flopr_mesh::compile_spec_with_root(&spec, eff_root)
                .map_err(|e| e.to_string())?;
            (spec, compiled, source_paths, false)
        };
    if let Some(name_ov) = args.get("name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        spec.name = name_ov.to_string();
    }
    let check_character = spec.character
        || crate::character_quality::has_humanoid_parts(
            spec.parts
                .iter()
                .map(|p| p.name.as_str())
                .chain(spec.skeleton.iter().map(|b| b.name.as_str()))
                .chain(compiled.part_triangles.iter().map(|(n, _)| n.as_str())),
        );
    let parsed_asset = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).ok();
    let character_quality = if check_character {
        let asset = parsed_asset
            .as_ref()
            .ok_or_else(|| String::from("Failed to parse exported character GLB"))?;
        let report = crate::character_quality::inspect(asset);
        compiled.warnings.extend(report.findings());
        Some(report)
    } else {
        None
    };
    let role = if check_character { "character" } else { args["role"].as_str().unwrap_or("key_prop") };
    let model_quality = crate::model_review::generation(&spec, role);
    let proportions = parsed_asset.as_ref().map(|asset| {
        crate::character_quality::compute_proportions(asset, compiled.aabb_min, compiled.aabb_max)
    });
    let part_triangles: serde_json::Map<String, Value> = compiled
        .part_triangles
        .iter()
        .map(|(n, c)| (n.clone(), json!(c)))
        .collect();
    let preview_anim = args
        .get("preview_anim")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let preview_mode_arg = args
        .get("preview_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("turnaround");
    let strip = matches!(preview_mode_arg.trim().to_ascii_lowercase().as_str(), "anim_strip" | "anim_strip_dual");
    let preview_anim = preview_anim.or_else(|| {
        if strip { compiled.animation_clips.first().map(String::as_str) } else { None }
    });
    if let Some(name) = preview_anim {
        if !compiled.animation_clips.iter().any(|clip| clip == name) {
            return Err(format!("Preview clip '{name}' has no exported channels; available clips: {:?}", compiled.animation_clips));
        }
    } else if strip {
        return Err(String::from("Animation strip needs a clip with exported channels"));
    }
    let save_spec = args
        .get("save_spec")
        .and_then(|v| v.as_bool())
        .unwrap_or(check_character && world.project_root.is_some());
    let want_preview = match args.get("preview").and_then(|v| v.as_bool()) {
        Some(true) => true,
        Some(false) => args.get("preview_path").is_some() || preview_anim.is_some(),
        None => {
            args.get("preview_path").is_some()
                || args
                    .get("preview_mode")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.trim().is_empty())
                || preview_anim.is_some()
        }
    };
    let spec_path = if save_spec {
        if is_rhai_script {
            inline_rhai_script
                .as_ref()
                .map(|_| full_path.with_extension("model3d.rhai"))
        } else {
            Some(full_path.with_extension("model3d.ron"))
        }
    } else {
        None
    };
    let preview_path = args.get("preview_path").and_then(Value::as_str).map(|value| {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            path
        } else if let Some(root) = &world.project_root {
            root.join(path)
        } else if let Some(parent) = full_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            parent.join(path)
        } else {
            path
        }
    });
    model_sources::check_output(&full_path, &source_paths)?;
    for path in spec_path.iter().chain(&preview_path) {
        model_sources::check_output(path, &source_paths)?;
    }

    if let Some(parent) = full_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&full_path, &compiled.glb_bytes).map_err(|e| e.to_string())?;
    let spec_path = if let Some(path) = spec_path {
        if let Some(rhai_src) = inline_rhai_script {
            fs::write(&path, rhai_src).map_err(|e| e.to_string())?;
        } else {
            let ron_text = spec.to_ron_pretty().map_err(|e| e.to_string())?;
            fs::write(&path, ron_text).map_err(|e| e.to_string())?;
        }
        Some(path.display().to_string())
    } else {
        None
    };

    let preview_asset_key = if world.project_root.is_some() {
        rel.to_string()
    } else {
        full_path.to_string_lossy().into_owned()
    };
    let mut gpu = gpu;
    if let Some((_, _, renderer)) = gpu.as_mut() {
        renderer.invalidate_texture(world.project_root.as_deref(), &preview_asset_key);
    }

    let anim_duration = preview_anim
        .and_then(|clip| spec.animations.get(clip))
        .or_else(|| spec.animations.values().next())
        .map(|c| c.duration);

    let reference_path = args
        .get("reference_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|value| {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else if let Some(root) = &world.project_root {
                root.join(path)
            } else {
                full_path
                    .parent()
                    .map(|p| p.join(&path))
                    .filter(|p| p.exists())
                    .unwrap_or(path)
            }
        });

    let preview_opts = crate::preview3d::PreviewOptions3D {
        dual_angle: args
            .get("preview_dual_angle")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        toon_steps: args
            .get("preview_toon_steps")
            .and_then(|v| v.as_u64())
            .map(|v| v.min(16) as u8),
        diffuse_wrap: args
            .get("preview_diffuse_wrap")
            .and_then(|v| v.as_f64())
            .map(|v| (v as f32).clamp(0.0, 1.0)),
        rim_strength: args
            .get("preview_rim_strength")
            .and_then(|v| v.as_f64())
            .map(|v| (v as f32).clamp(0.0, 20.0)),
        outline_width: args
            .get("preview_outline_width")
            .and_then(|v| v.as_f64())
            .map(|v| (v as f32).clamp(0.0, 0.25)),
        tonemap: args
            .get("preview_tonemap")
            .and_then(|v| v.as_str())
            .map(|tm| match tm.trim().to_ascii_lowercase().as_str() {
                "aces" => TonemapMode3D::Aces,
                "neutral" => TonemapMode3D::Neutral,
                "reinhard" => TonemapMode3D::Reinhard,
                "none" => TonemapMode3D::None,
                _ => TonemapMode3D::AgX,
            }),
        reference_path,
    };

    let (preview_png, preview_mode_used) = if want_preview {
        let (png, mode_used) = crate::preview3d::render_model3d_preview(
            world,
            &preview_asset_key,
            &spec.name,
            compiled.aabb_min,
            compiled.aabb_max,
            preview_mode_arg,
            preview_anim,
            anim_duration,
            preview_opts,
            gpu,
        )?;
        (Some(png), Some(mode_used))
    } else {
        (None, None)
    };

    let preview_saved = if let (Some(bytes), Some(p_full)) = (preview_png.as_ref(), preview_path) {
        if let Some(parent) = p_full.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&p_full, bytes).map_err(|e| e.to_string())?;
        Some(p_full.display().to_string())
    } else {
        None
    };

    let size = [
        compiled.aabb_max[0] - compiled.aabb_min[0],
        compiled.aabb_max[1] - compiled.aabb_min[1],
        compiled.aabb_max[2] - compiled.aabb_min[2],
    ];

    Ok((
        json!({
            "path": rel,
            "saved_path": full_path.display().to_string(),
            "standalone": world.project_root.is_none(),
            "spec_path": spec_path,
            "preview_path": preview_saved,
            "preview_mode": preview_mode_used,
            "vertex_count": compiled.vertex_count,
            "triangle_count": compiled.triangle_count,
            "triangle_budget": spec.target_triangles,
            "part_count": compiled.part_count,
            "part_triangles": part_triangles,
            "material_count": compiled.material_count,
            "aabb_min": compiled.aabb_min,
            "aabb_max": compiled.aabb_max,
            "size": size,
            "bottom_y": compiled.aabb_min[1],
            "proportions": proportions,
            "animation_clips": compiled.animation_clips,
            "character_quality": character_quality,
            "model_quality": model_quality,
            "warnings": compiled.warnings,
            "glb_bytes": compiled.glb_bytes.len(),
        }),
        preview_png.map(|b| crate::encode_base64(&b)),
    ))
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;
    use std::fs;

    #[test]
    fn mcp_3d_builds_character_from_ordered_spec_files() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_mcp_model_sources_{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let mut runtime = EngineRuntime::new_headless();
        runtime.world.project_root = Some(dir.clone());
        let base = r#"(
            character: true,
            world_coords: true,
            name: "Modular character",
            parts: [(name: "body", geometry: Sdf(Sphere(radius: 0.5)))],
        )"#;
        let hair = r##"(
            materials: {"hair": (color: "#663399")},
            parts: [(
                name: "hair",
                parent: Some("body"),
                position: (0.0, 0.45, 0.0),
                material: "hair",
                geometry: Sdf(Sphere(radius: 0.2)),
            )],
        )"##;
        let motion = r#"(
            animations: {
                "idle": (tracks: [(
                    part: "hair",
                    path: "translation",
                    relative: true,
                    keyframes: [(0.0, (0.0, 0.0, 0.0, 0.0)), (1.0, (0.0, 0.1, 0.0, 0.0))],
                )]),
            },
        )"#;
        fs::write(dir.join("base.ron"), base).unwrap();
        fs::write(dir.join("hair.ron"), hair).unwrap();
        fs::write(dir.join("hair-copy.ron"), hair).unwrap();
        fs::write(dir.join("motion.ron"), motion).unwrap();

        let generated = runtime.execute_tool(
            "generate_model3d",
            &json!({
                "path": "hero.glb",
                "spec_files": ["base.ron", "hair.ron", "motion.ron"]
            }),
            None,
        );
        assert!(generated.ok, "{:?}", generated.error);
        assert_eq!(generated.result["part_count"], 2);
        assert_eq!(generated.result["animation_clips"], json!(["idle"]));
        let original_glb = fs::read(dir.join("hero.glb")).unwrap();
        let flat = fs::read_to_string(dir.join("hero.model3d.ron")).unwrap();
        let rebuilt = runtime.execute_tool(
            "generate_model3d",
            &json!({ "path": "flat.glb", "spec_ron": flat }),
            None,
        );
        assert!(rebuilt.ok, "{:?}", rebuilt.error);
        assert_eq!(fs::read(dir.join("flat.glb")).unwrap(), original_glb);

        let duplicate = runtime.execute_tool(
            "generate_model3d",
            &json!({
                "path": "hero.glb",
                "spec_files": ["base.ron", "hair.ron", "hair-copy.ron"]
            }),
            None,
        );
        assert!(!duplicate.ok);
        assert!(duplicate.error.unwrap().contains("Duplicate material 'hair'"));

        let conflict = runtime.execute_tool(
            "generate_model3d",
            &json!({ "path": "hero.glb", "spec_files": ["hero.model3d.ron"] }),
            None,
        );
        assert!(!conflict.ok);
        assert!(conflict.error.unwrap().contains("would overwrite a model source"));
        assert_eq!(fs::read(dir.join("hero.glb")).unwrap(), original_glb);
        assert_eq!(fs::read_to_string(dir.join("hero.model3d.ron")).unwrap(), flat);
    }

    #[test]
    fn mcp_3d_standalone_spec_files_resolve_fragments_and_skip_save_spec_by_default() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_mcp_standalone_spec_files_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut runtime = EngineRuntime::new_headless();
        assert!(runtime.world.project_root.is_none());

        let base = r#"(
            character: true,
            world_coords: true,
            name: "StandaloneHero",
            parts: [(name: "body", geometry: Sdf(Sphere(radius: 0.45)))],
        )"#;
        let head = r##"(
            materials: {"skin": (color: "#d4a684")},
            parts: [(
                name: "head",
                parent: Some("body"),
                position: (0.0, 0.55, 0.0),
                material: "skin",
                geometry: Sdf(Sphere(radius: 0.2)),
            )],
        )"##;
        fs::write(dir.join("base.ron"), base).unwrap();
        fs::write(dir.join("head.ron"), head).unwrap();

        let res = runtime.execute_tool(
            "generate_model3d",
            &json!({
                "path": "hero.glb",
                "output_dir": dir.display().to_string(),
                "spec_files": ["base.ron", "head.ron"]
            }),
            None,
        );
        assert!(res.ok, "{:?}", res.error);
        assert_eq!(res.result["standalone"], true);
        assert_eq!(res.result["part_count"], 2);
        assert!(res.result["spec_path"].is_null());
        assert!(dir.join("hero.glb").is_file());
        assert!(!dir.join("hero.model3d.ron").exists());

        let explicit = runtime.execute_tool(
            "generate_model3d",
            &json!({
                "path": "hero_saved.glb",
                "output_dir": dir.display().to_string(),
                "spec_files": ["base.ron", "head.ron"],
                "save_spec": true
            }),
            None,
        );
        assert!(explicit.ok, "{:?}", explicit.error);
        assert!(dir.join("hero_saved.model3d.ron").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_3d_generate_model3d_spawn_env3d_and_render_showcase() {
        let dir = std::env::temp_dir().join("flopr_mcp_3d_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        let create = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "Test3D" }),
            None,
        );
        assert!(create.ok, "create_project failed: {:?}", create.error);

        let vm = rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None);
        assert!(vm.ok);

        let proj_set = rt.execute_tool(
            "set_project_settings",
            &json!({ "gravity_3d": [0.0, -9.81, 0.0] }),
            None,
        );
        assert!(proj_set.ok);

        let env_res = rt.execute_tool(
            "set_scene_settings",
            &json!({
                "env3d": {
                    "sky_mode": "procedural",
                    "sun_direction": [-0.4, -0.8, -0.45],
                    "sun_intensity": 2.6,
                    "exposure": 1.05,
                    "shadows_enabled": true
                }
            }),
            None,
        );
        assert!(env_res.ok);

        let gen_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/chalice.glb",
                "name": "GoldenChalice",
                "resolution": 24,
                "smooth_iterations": 1,
                "bake_ao": true,
                "save_spec": true,
                "preview": true,
                "materials": {
                    "gold": {
                        "color": "#e6b94c",
                        "metallic": 0.92,
                        "roughness": 0.22,
                        "pattern": "BrushedMetal",
                        "pattern_amount": 0.2
                    }
                },
                "parts": [
                    {
                        "name": "cup",
                        "material": "gold",
                        "geometry": {
                            "Lathe": {
                                "points": [[0.28, 0.0], [0.1, 0.08], [0.07, 0.42], [0.34, 0.68], [0.36, 0.98], [0.31, 0.98], [0.08, 0.56]],
                                "segments": 24,
                                "cap_bottom": true,
                                "cap_top": false
                            }
                        }
                    }
                ]
            }),
            None,
        );
        assert!(gen_res.ok, "generate_model3d failed: {:?}", gen_res.error);
        assert!(gen_res.screenshot_png_base64.is_some());
        assert_eq!(gen_res.result["preview_mode"], "turnaround");
        assert!(gen_res.result["aabb_min"].is_array());
        assert!(gen_res.result["aabb_max"].is_array());
        assert!(gen_res.result["size"][1].as_f64().unwrap() > 0.5);
        assert!(gen_res.result["bottom_y"].is_number());
        assert!(dir.join("assets/models/chalice.glb").exists());
        assert!(dir.join("assets/models/chalice.model3d.ron").exists());

        let anim_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/beacon.glb",
                "anchor_to_ground": true,
                "preview": true,
                "preview_anim": "bob",
                "materials": {
                    "glow": { "color": "#44ddee", "emissive": "#22bbdd", "emissive_strength": 1.5 }
                },
                "parts": [
                    { "name": "core", "material": "glow", "geometry": { "SubdivBox": { "size": [0.4, 0.4, 0.4], "subdivisions": 1 } } }
                ],
                "animations": {
                    "bob": {
                        "duration": 1.0,
                        "preset": { "kind": "bob_spin", "part": "core", "bob_height": 0.2, "spin_deg": 180.0 }
                    }
                }
            }),
            None,
        );
        assert!(anim_res.ok, "anim generate_model3d failed: {:?}", anim_res.error);
        assert_eq!(anim_res.result["preview_mode"], "anim_strip");
        assert!(anim_res.result["bottom_y"].as_f64().unwrap().abs() < 1e-3);
        assert_eq!(anim_res.result["animation_clips"][0], "bob");
        assert!(anim_res.screenshot_png_base64.is_some());

        let sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Chalice",
                "position": [0.0, 0.5, 0.0],
                "mesh": { "kind": "asset", "asset_path": "assets/models/chalice.glb" },
                "material3d": { "metallic": 0.9, "roughness": 0.2 },
                "collider3d": { "shape": "cylinder", "radius": 0.35, "half_height": 0.5 },
                "rigidbody3d": { "body_type": "dynamic", "mass": 2.0 }
            }),
            None,
        );
        assert!(sp.ok, "spawn_entity 3d failed: {:?}", sp.error);
        let id = sp.result["id"].as_u64().unwrap();
        let ent = rt.world.get_entity_data(id).unwrap();
        assert_eq!(ent.mesh.unwrap().asset_path.as_deref(), Some("assets/models/chalice.glb"));
        assert!(ent.material3d.is_some());
        assert!(ent.collider3d.is_some());
        assert!(ent.rigidbody3d.is_some());

        let flex = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/ember.glb",
                "materials": {
                    "flame": { "color": [1.0, 0.45, 0.1], "pattern": "solid" }
                },
                "parts": [
                    "{\"material\":\"flame\",\"geometry\":{\"Sdf\":{\"Sphere\":{\"radius\":0.35}}}}"
                ]
            }),
            None,
        );
        assert!(flex.ok, "flexible generate_model3d failed: {:?}", flex.error);
        assert!(dir.join("assets/models/ember.glb").exists());

        let stylize_sp = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "StylizedProp",
                "mesh": { "kind": "sphere" },
                "material3d": {
                    "toon_steps": 4,
                    "rim_strength": 1.2,
                    "rim_color": [0.2, 0.9, 1.0],
                    "shadow_color": [0.3, 0.45, 0.8],
                    "diffuse_wrap": 0.55,
                    "outline_width": 0.008,
                    "outline_color": [0.1, 0.08, 0.12]
                }
            }),
            None,
        );
        assert!(stylize_sp.ok, "stylized spawn_entity failed: {:?}", stylize_sp.error);
        let sid = stylize_sp.result["id"].as_u64().unwrap();
        let smat = rt.world.get_entity_data(sid).unwrap().material3d.unwrap();
        assert_eq!(smat.toon_steps, 4);
        assert!((smat.rim_strength - 1.2).abs() < 1e-4);
        assert!((smat.diffuse_wrap - 0.55).abs() < 1e-4);
        assert!((smat.rim_color[2] - 1.0).abs() < 1e-4);
        assert!((smat.shadow_color.unwrap()[2] - 0.8).abs() < 1e-4);
        assert!((smat.outline_width - 0.008).abs() < 1e-5);
        assert!((smat.outline_color[0] - 0.1).abs() < 1e-4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_3d_subd_loft_decal_skeleton_and_closeup_work() {
        let dir = std::env::temp_dir().join("flopr_mcp_3d_new_pipeline_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        let create = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "Test3DNew" }),
            None,
        );
        assert!(create.ok, "create_project failed: {:?}", create.error);

        let face_art = rt.execute_tool(
            "generate_art",
            &json!({
                "path": "assets/textures/face.png",
                "width": 128,
                "height": 128,
                "ssaa": 1,
                "background": "transparent",
                "layers": [
                    {
                        "name": "eye_l",
                        "shape": { "shape": "circle", "cx": 42.0, "cy": 58.0, "r": 10.0 },
                        "fill": { "type": "solid", "color": "#1a2840" }
                    },
                    {
                        "name": "eye_r",
                        "shape": { "shape": "circle", "cx": 86.0, "cy": 58.0, "r": 10.0 },
                        "fill": { "type": "solid", "color": "#1a2840" }
                    }
                ]
            }),
            None,
        );
        assert!(face_art.ok, "generate_art failed: {:?}", face_art.error);

        let gen_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/stylized_hero.glb",
                "name": "StylizedHero",
                "world_coords": true,
                "anchor_to_ground": true,
                "preview_mode": "closeup",
                "skeleton": [
                    { "name": "torso_bone", "parent": null, "head": [0.0, 0.7, 0.0], "tail": [0.0, 1.2, 0.0], "radius": 0.25 },
                    { "name": "head_bone", "parent": "torso_bone", "head": [0.0, 1.2, 0.0], "tail": [0.0, 1.65, 0.0], "radius": 0.22 }
                ],
                "materials": {
                    "skin": {
                        "color": "#ffd8c4",
                        "roughness": 0.72,
                        "toon_steps": 4,
                        "rim_strength": 0.6,
                        "rim_color": [1.0, 0.9, 0.85],
                        "decals": [
                            { "texture_path": "assets/textures/face.png", "projection": "Front", "center": [0.5, 0.5], "size": [0.6, 0.5] }
                        ]
                    },
                    "hair": {
                        "color": "#345599",
                        "roughness": 0.48,
                        "toon_steps": 4,
                        "double_sided": true
                    }
                },
                "parts": [
                    {
                        "name": "torso",
                        "material": "hair",
                        "position": [0.0, 0.9, 0.0],
                        "skin_bind": { "AutoSmooth": { "falloff": 0.2, "max_bones": 4 } },
                        "geometry": {
                            "SubdMesh": {
                                "vertices": [
                                    [0.0, -0.25, -0.15], [0.22, -0.25, -0.12], [0.22, -0.25, 0.12], [0.0, -0.25, 0.15],
                                    [0.0, 0.25, -0.14], [0.24, 0.25, -0.10], [0.24, 0.25, 0.10], [0.0, 0.25, 0.14]
                                ],
                                "faces": [
                                    [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [4, 5, 6, 7], [0, 3, 2, 1]
                                ],
                                "subdivisions": 1,
                                "mirror_x": true
                            }
                        }
                    },
                    {
                        "name": "head",
                        "parent": "torso",
                        "material": "skin",
                        "position": [0.0, 1.4, 0.0],
                        "uv_projection": "FrontPlanar",
                        "skin_bind": { "RigidBone": "head_bone" },
                        "geometry": { "Sdf": { "Sphere": { "radius": 0.22 } } }
                    },
                    {
                        "name": "bang",
                        "parent": "head",
                        "material": "hair",
                        "position": [0.0, 1.58, 0.16],
                        "geometry": {
                            "Loft": {
                                "spine": [[0.0, 0.06, -0.02], [0.04, -0.04, 0.05], [0.05, -0.16, 0.03]],
                                "radii": [0.07, 0.05, 0.015],
                                "profile_sides": 8,
                                "smooth_spine": true,
                                "profile": { "Ribbon": { "thickness_ratio": 0.2 } }
                            }
                        }
                    }
                ],
                "animations": {
                    "idle": {
                        "duration": 1.0,
                        "looping": true,
                        "preset": { "kind": "idle_breathe", "parts": ["torso", "head"] }
                    }
                }
            }),
            None,
        );
        assert!(gen_res.ok, "new pipeline generate_model3d failed: {:?}", gen_res.error);
        assert_eq!(gen_res.result["preview_mode"], "closeup");
        assert!(gen_res.result["warnings"].is_array());
        assert!(gen_res.screenshot_png_base64.is_some());

        let api_res = rt.execute_tool("get_engine_api", &json!({ "section": "all" }), None);
        assert!(api_res.ok);
        let api_str = api_res.result.to_string();
        assert!(api_str.contains("SubdMesh"));
        assert!(api_str.contains("StylizedHead"));
        assert!(api_str.contains("PleatedSkirt"));
        assert!(api_str.contains("HairLayer"));
        assert!(api_str.contains("outline_width"));
        assert!(api_str.contains("diffuse_wrap"));
        assert!(api_str.contains("ao_mode"));
        assert!(api_str.contains("Subdivide"));
        assert!(api_str.contains("EyePair"));
        assert!(api_str.contains("EarTuft"));
        assert!(api_str.contains("StylizedMuzzle"));
        assert!(api_str.contains("Surface"));
        assert!(api_str.contains("Socket"));
        assert!(api_str.contains("world_coords"));
        assert!(api_str.contains("set_bone_rotation_3d"));
        assert!(api_str.contains("HumanoidBody"));
        assert!(api_str.contains("Garment"));
        assert!(api_str.contains("BevelBox"));
        assert!(api_str.contains("OpticLens"));
        assert!(api_str.contains("PanelFrame"));
        assert!(api_str.contains("agx"));
        assert!(api_str.contains("clearcoat"));
        assert!(api_str.contains("rhai_script_mode"));

        let rhai_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/rhai_hero.glb",
                "preview": true,
                "preview_mode": "character_sheet",
                "script": r##"
                    model_name("RhaiHero");
                    model_character(true);
                    cel_mat("skin", "#ffe9d5", "#d6a19b", 0.002);
                    ink_mat("ink", "#221512");
                    let head = subdiv_cube(3).deform(|p| v3(p.x * 0.16, p.y * 0.12 + 0.5, p.z * 0.13));
                    add_part("head", head, "skin");
                    let eye = project_poly(head, superellipse(0.05, 0.5, 0.04, 0.03, 2.2, 14, 0.0), v3(0, 0, -1), 0.003, 2);
                    add_part("eye", eye, "ink");
                    add_bone("Hips", "", [0.0, 0.0, 0.0], [0.0, 0.3, 0.0]);
                    add_bone("Head", "Hips", [0.0, 0.38, 0.0], [0.0, 0.62, 0.0]);
                    bind_rigid("head", "Head");
                    bind_rigid("eye", "Head");
                    add_anim("idle", 1.0, true);
                    key_rot("idle", "Head", 0.0, 0.0, 0.0, 0.0);
                    key_rot("idle", "Head", 0.5, 3.0, 0.0, 0.0);
                    key_rot("idle", "Head", 1.0, 0.0, 0.0, 0.0);
                "##
            }),
            None,
        );
        assert!(rhai_res.ok, "rhai script generate_model3d failed: {:?}", rhai_res.error);
        assert!(rhai_res.result["triangle_count"].as_u64().unwrap() > 100);
        assert_eq!(rhai_res.result["animation_clips"], json!(["idle"]));
        assert!(dir.join("assets/models/rhai_hero.glb").exists());
        assert!(dir.join("assets/models/rhai_hero.model3d.rhai").exists());
        assert!(rhai_res.screenshot_png_base64.is_some());
        assert!(rhai_res.result["part_triangles"]["head"].as_u64().unwrap() > 0);
        assert!(rhai_res.result["proportions"]["head_aspect_h_w"].as_f64().is_some());
        assert!(rhai_res.result["proportions"]["total_width_to_head_ratio"].as_f64().is_some());

        // Verify unrigged static character: true produces 0 animation warnings, plus reference_path & new sheets.
        use image::GenericImageView;
        let ref_img = image::RgbaImage::from_pixel(64, 64, image::Rgba([240, 200, 160, 255]));
        ref_img.save(dir.join("ref.png")).unwrap();

        let static_script = r##"
            model_name("StaticPS1");
            model_character(true);
            clay_mat("skin", "#f0c8a8", "#b08868", 0.5);
            ink_mat("ink", "#221512");
            let torso = bevel_box([0.30, 0.50, 0.18], 0.03, 1).translate(0, 0.25, 0);
            let head = subdiv_cube(3).deform(|p| v3(p.x * 0.11, p.y * 0.14 + 0.66, p.z * 0.125));
            let eye = project_poly(head, superellipse(0.04, 0.67, 0.02, 0.015, 2, 10, 0), v3(0, 0, -1), 0.003);
            add_part("torso", torso, "skin");
            add_part("head", head, "skin");
            add_part("eye", eye, "ink");
        "##;

        let head_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/static_ps1.glb",
                "script": static_script,
                "target_triangles": 5000,
                "preview": true,
                "preview_mode": "head_sheet",
                "preview_path": "assets/models/static_ps1_head.png"
            }),
            None,
        );
        assert!(head_res.ok, "head_sheet failed: {:?}", head_res.error);
        assert_eq!(head_res.result["preview_mode"], "head_sheet");
        assert_eq!(head_res.result["triangle_budget"], 5000);
        assert_eq!(head_res.result["warnings"], json!([]), "warnings: {:?}", head_res.result["warnings"]);
        if head_res.screenshot_png_base64.is_some() {
            assert_eq!(
                image::open(dir.join("assets/models/static_ps1_head.png")).unwrap().dimensions(),
                (1024, 1024)
            );
        }

        let ref_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/static_ps1.glb",
                "script": static_script,
                "preview": true,
                "preview_mode": "character_sheet",
                "reference_path": "ref.png",
                "preview_path": "assets/models/static_ps1_ref.png"
            }),
            None,
        );
        assert!(ref_res.ok, "reference_path character_sheet failed: {:?}", ref_res.error);
        if ref_res.screenshot_png_base64.is_some() {
            assert_eq!(
                image::open(dir.join("assets/models/static_ps1_ref.png")).unwrap().dimensions(),
                (1536, 1024)
            );
        }

        let full_res = rt.execute_tool(
            "generate_model3d",
            &json!({
                "path": "assets/models/static_ps1.glb",
                "script": static_script,
                "preview": true,
                "preview_mode": "character_sheet_full",
                "preview_path": "assets/models/static_ps1_full.png"
            }),
            None,
        );
        assert!(full_res.ok, "character_sheet_full failed: {:?}", full_res.error);
        assert_eq!(full_res.result["preview_mode"], "character_sheet_full");
        if full_res.screenshot_png_base64.is_some() {
            assert_eq!(
                image::open(dir.join("assets/models/static_ps1_full.png")).unwrap().dimensions(),
                (1536, 1024)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_3d_stage2_area_light_and_cinematic_env3d() {
        let dir = std::env::temp_dir().join(format!(
            "flopr_mcp_stage2_3d_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        let created = rt.execute_tool(
            "create_project",
            &json!({ "path": dir.display().to_string(), "name": "Stage2Test", "view_mode": "3d" }),
            None,
        );
        assert!(created.ok, "{:?}", created.error);

        let env_res = rt.execute_tool(
            "set_scene_settings",
            &json!({
                "env3d": {
                    "preset": "noir",
                    "dof_enabled": true,
                    "dof_focus_distance": 6.0,
                    "volumetric_intensity": 0.5,
                    "fog_height_falloff": 0.2,
                    "grade_temperature": -0.1
                }
            }),
            None,
        );
        assert!(env_res.ok, "{:?}", env_res.error);
        assert!(rt.world.env3d.dof_enabled);
        assert!((rt.world.env3d.dof_focus_distance - 6.0).abs() < 1e-4);
        assert!((rt.world.env3d.volumetric_intensity - 0.5).abs() < 1e-4);
        assert!((rt.world.env3d.fog_height_falloff - 0.2).abs() < 1e-4);
        assert!((rt.world.env3d.grade_temperature - (-0.1)).abs() < 1e-4);

        let area_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Softbox",
                "position": [0.0, 3.0, 2.0],
                "light3d": {
                    "kind": "area",
                    "width": 3.5,
                    "height": 1.5,
                    "range": 14.0,
                    "double_sided": true,
                    "volumetric": 1.2,
                    "intensity": 5.0
                }
            }),
            None,
        );
        assert!(area_res.ok, "{:?}", area_res.error);
        let area_id = area_res.result["id"].as_u64().unwrap();
        let area_ent = rt.world.get_entity_data(area_id).unwrap();
        let lgt = area_ent.light3d.unwrap();
        assert_eq!(
            lgt.kind,
            flopr_core::LightKind3D::Area {
                width: 3.5,
                height: 1.5,
                range: 14.0,
                double_sided: true,
            }
        );
        assert!((lgt.volumetric - 1.2).abs() < 1e-4);

        let spot_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "KeySpot",
                "position": [2.0, 4.0, 2.0],
                "light3d": {
                    "kind": "spot",
                    "range": 18.0,
                    "cast_shadows": true,
                    "shadow_bias": 0.002,
                    "volumetric": 0.9
                }
            }),
            None,
        );
        assert!(spot_res.ok, "{:?}", spot_res.error);
        let spot_id = spot_res.result["id"].as_u64().unwrap();
        let spot_lgt = rt.world.get_entity_data(spot_id).unwrap().light3d.unwrap();
        assert!(spot_lgt.cast_shadows);
        assert!((spot_lgt.shadow_bias - 0.002).abs() < 1e-5);
        assert!((spot_lgt.volumetric - 0.9).abs() < 1e-4);

        let ortho_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "IsoCam",
                "position": [8.0, 8.0, 8.0],
                "camera": {
                    "mode": "ortho3d",
                    "ortho_height": 7.5,
                    "target": [0.0, 0.5, 0.0],
                    "active": true
                }
            }),
            None,
        );
        assert!(ortho_res.ok, "{:?}", ortho_res.error);
        let ortho_id = ortho_res.result["id"].as_u64().unwrap();
        let ortho_cam = rt.world.get_entity_data(ortho_id).unwrap().camera.unwrap();
        assert_eq!(
            ortho_cam.mode,
            flopr_core::CameraMode::Ortho3D {
                ortho_height: 7.5,
                target: [0.0, 0.5, 0.0],
            }
        );

        let standee_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "PaperCutout",
                "position": [1.0, 0.0, 2.0],
                "billboard3d": {
                    "size": [1.5, 2.0],
                    "pivot": [0.5, 0.0],
                    "facing": "fixed",
                    "sheet_grid": [4, 2],
                    "frame": 3,
                    "flip_x": true,
                    "unlit": false,
                    "cast_shadows": true,
                    "receive_shadows": true,
                    "alpha_cutoff": 0.45
                }
            }),
            None,
        );
        assert!(standee_res.ok, "{:?}", standee_res.error);
        let standee_id = standee_res.result["id"].as_u64().unwrap();
        let bb = rt
            .world
            .get_entity_data(standee_id)
            .unwrap()
            .billboard3d
            .unwrap();
        assert_eq!(bb.resolved_facing(), flopr_core::BillboardFacing3D::Fixed);
        assert_eq!(bb.pivot, [0.5, 0.0]);
        assert_eq!(bb.sheet_grid, [4, 2]);
        assert_eq!(bb.frame, 3);
        assert!(bb.flip_x);
        assert!(!bb.unlit);
        assert!(bb.cast_shadows);
        assert!((bb.alpha_cutoff - 0.45).abs() < 1e-4);

        let rt_cam_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "MonitorCam",
                "position": [20.0, 2.0, 5.0],
                "camera": {
                    "mode": "perspective3d",
                    "fov_deg": 50.0,
                    "target": [20.0, 0.0, 0.0],
                    "render_target": "security",
                    "render_target_size": [320, 180],
                    "active": true
                }
            }),
            None,
        );
        assert!(rt_cam_res.ok, "{:?}", rt_cam_res.error);
        let rt_cam_id = rt_cam_res.result["id"].as_u64().unwrap();
        let rt_cam = rt.world.get_entity_data(rt_cam_id).unwrap().camera.unwrap();
        assert_eq!(rt_cam.normalized_render_target().as_deref(), Some("rt:security"));
        assert_eq!(rt_cam.render_target_size, [320, 180]);

        let sh_res = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "HoloStand",
                "mesh": { "kind": "cube" },
                "material3d": {
                    "shader": "builtin:hologram",
                    "shader_params": [12.0, 1.5, 2.0, 0.8],
                    "alpha_mode": "blend"
                }
            }),
            None,
        );
        assert!(sh_res.ok, "{:?}", sh_res.error);
        let sh_id = sh_res.result["id"].as_u64().unwrap();
        let sh_mat = rt.world.get_entity_data(sh_id).unwrap().material3d.unwrap();
        assert_eq!(sh_mat.shader.as_deref(), Some("builtin:hologram"));
        assert_eq!(sh_mat.shader_params, [12.0, 1.5, 2.0, 0.8]);

        let _ = fs::remove_dir_all(&dir);
    }
}
