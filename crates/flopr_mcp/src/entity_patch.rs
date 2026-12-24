use crate::parse_helpers::{
    json_to_script_value, parse_color, parse_padding, parse_u32_pair, parse_vec2, parse_vec3,
};
use crate::{gameplay, spatial, tools3d, tools_video, ui_patch};
use flopr_core::{
    AnimationPlayer, BlendMode2D, ColliderShape2D, EngineWorld, EntityData, PointLight2D,
    RigidBody2D, Script, TileMap2D,
};
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) fn spawn_entity_from_value_with_warnings(
    world: &mut EngineWorld,
    args: &Value,
    default_name: &str,
) -> Result<(u64, Vec<String>), String> {
    let mut data = EntityData::new_empty(
        0,
        args.get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(default_name),
    );
    let warnings = apply_entity_patch_with_warnings(world, &mut data, args)?;
    let id = world.spawn_from_data(data);
    spatial::apply_post_spawn_spatial_opts(world, id, args);
    Ok((id, warnings))
}

pub(crate) fn spawn_entity_from_value(
    world: &mut EngineWorld,
    args: &Value,
    default_name: &str,
) -> Result<u64, String> {
    Ok(spawn_entity_from_value_with_warnings(world, args, default_name)?.0)
}

pub(crate) fn apply_scene_settings_patch(world: &mut EngineWorld, args: &Value) {
    if let Some(l2d) = args.get("light2d_ambient") {
        world.light2d_ambient = if l2d.is_null() {
            None
        } else {
            parse_color(l2d)
        };
    }
    if let Some(pp) = args.get("post_process") {
        if pp.is_null() {
            world.post_process = flopr_core::PostProcessSettings::default();
        } else {
            if let Some(v) = pp.get("bloom_intensity").and_then(|v| v.as_f64()) {
                world.post_process.bloom_intensity = v.max(0.0) as f32;
            }
            if let Some(v) = pp.get("bloom_threshold").and_then(|v| v.as_f64()) {
                world.post_process.bloom_threshold = v.max(0.0) as f32;
            }
            if let Some(v) = pp.get("vignette").and_then(|v| v.as_f64()) {
                world.post_process.vignette = v.max(0.0) as f32;
            }
            if let Some(v) = pp.get("chromatic_aberration").and_then(|v| v.as_f64()) {
                world.post_process.chromatic_aberration = v as f32;
            }
            if let Some(tint) = pp.get("tint").and_then(parse_color) {
                world.post_process.tint = tint;
            }
        }
    }
    if let Some(amb) = args.get("ambient_color").and_then(parse_vec3) {
        world.ambient_color = amb;
    }
    if let Some(ld) = args.get("light_dir").and_then(parse_vec3) {
        world.light_dir = ld;
    }
    tools3d::apply_scene_settings_3d(world, args);
}

pub(crate) fn apply_tilemap_ops(tm: &mut TileMap2D, args: &Value) -> usize {
    if let Some(arr) = args.get("tiles").and_then(|v| v.as_array()) {
        for entry in arr {
            if let Some(items) = entry.as_array()
                && items.len() >= 3
                && let (Some(c), Some(r), Some(tid)) = (
                    items[0].as_i64(),
                    items[1].as_i64(),
                    items[2].as_u64(),
                )
            {
                tm.tiles.insert((c as i32, r as i32), tid as u32);
            }
        }
    }
    if let Some(arr) = args.get("clear").and_then(|v| v.as_array()) {
        for entry in arr {
            if let Some(items) = entry.as_array()
                && items.len() >= 2
                && let (Some(c), Some(r)) = (items[0].as_i64(), items[1].as_i64())
            {
                tm.tiles.remove(&(c as i32, r as i32));
            }
        }
    }
    if let Some(rect) = args.get("fill_rect").and_then(|v| v.as_object()) {
        apply_fill_rect_obj(tm, rect);
    }
    if let Some(rects) = args.get("fill_rects").and_then(|v| v.as_array()) {
        for rect_val in rects {
            if let Some(rect) = rect_val.as_object() {
                apply_fill_rect_obj(tm, rect);
            }
        }
    }
    let mut autotiled = 0usize;
    if let Some(at) = args.get("autotile").and_then(|v| v.as_object()) {
        let match_tiles: Vec<u32> = at
            .get("match_tiles")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_u64().map(|u| u as u32))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(ns) = at.get("nine_slice").and_then(|v| v.as_array())
            && ns.len() >= 9
        {
            let mut tiles9 = [0u32; 9];
            let mut ok = true;
            for (i, slot) in tiles9.iter_mut().enumerate() {
                if let Some(u) = ns[i].as_u64() {
                    *slot = u as u32;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                autotiled = flopr_core::apply_autotile_9slice(tm, tiles9, &match_tiles);
            }
        } else if let Some(mp) = at.get("mapping").and_then(|v| v.as_array())
            && mp.len() >= 16
        {
            let mut map16 = [0u32; 16];
            let mut ok = true;
            for (i, slot) in map16.iter_mut().enumerate() {
                if let Some(u) = mp[i].as_u64() {
                    *slot = u as u32;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                autotiled = flopr_core::apply_autotile_with_count(tm, &map16, &match_tiles);
            }
        }
    }
    autotiled
}

fn apply_fill_rect_obj(tm: &mut TileMap2D, rect: &serde_json::Map<String, Value>) {
    let x0 = rect.get("x0").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let y0 = rect.get("y0").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let x1 = rect.get("x1").and_then(|v| v.as_i64()).unwrap_or(x0 as i64) as i32;
    let y1 = rect.get("y1").and_then(|v| v.as_i64()).unwrap_or(y0 as i64) as i32;
    let tile = rect.get("tile").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let (lx, hx) = (x0.min(x1), x0.max(x1));
    let (ly, hy) = (y0.min(y1), y0.max(y1));
    for c in lx..=hx {
        for r in ly..=hy {
            tm.tiles.insert((c, r), tile);
        }
    }
}


pub(crate) fn apply_entity_patch(world: &EngineWorld, data: &mut EntityData, args: &Value) -> Result<(), String> {
    apply_entity_patch_with_warnings(world, data, args).map(|_| ())
}

pub(crate) fn apply_entity_patch_with_warnings(
    world: &EngineWorld,
    data: &mut EntityData,
    args: &Value,
) -> Result<Vec<String>, String> {
    if let Some(name) = args
        .get("new_name")
        .or_else(|| args.get("name"))
        .and_then(|v| v.as_str())
    {
        if data.id == 0 || args.get("new_name").is_some() {
            data.name = name.to_string();
        }
    }
    if let Some(tag) = args.get("tag").and_then(|v| v.as_str()) {
        data.tag = tag.to_string();
    }
    if let Some(active) = args.get("active").and_then(|v| v.as_bool()) {
        data.active = active;
    }
    if let Some(persistent) = args.get("persistent").and_then(|v| v.as_bool()) {
        data.persistent = persistent;
    }
    if let Some(parent_val) = args.get("parent") {
        if parent_val.is_null() {
            data.parent = None;
        } else if let Some(pid) = parent_val.as_u64() {
            data.parent = Some(pid);
        } else if let Some(name) = parent_val.as_str() {
            if name.is_empty() {
                data.parent = None;
            } else {
                let pid = world
                    .find_id_by_name(name)
                    .ok_or_else(|| format!("Parent entity '{name}' not found"))?;
                data.parent = Some(pid);
            }
        } else {
            return Err(String::from(
                "Invalid 'parent': expected integer id, entity name string, or null",
            ));
        }
    }
    if let Some(tr_val) = args.get("transform") {
        if let Some(pos) = tr_val.get("position").and_then(parse_vec3) {
            data.transform.position = pos;
        }
        if let Some(rot) = tr_val.get("rotation_deg").and_then(parse_vec3) {
            data.transform.rotation_deg = rot;
        }
        if let Some(scale) = tr_val.get("scale").and_then(parse_vec3) {
            data.transform.scale = scale;
        }
    }
    if let Some(pos) = args.get("position").and_then(parse_vec3) {
        data.transform.position = pos;
    }
    if let Some(rot) = args.get("rotation_deg").and_then(parse_vec3) {
        data.transform.rotation_deg = rot;
    }
    if let Some(scale) = args.get("scale").and_then(parse_vec3) {
        data.transform.scale = scale;
    }
    if let Some(sh_val) = args.get("shape2d") {
        if sh_val.is_null() {
            data.shape2d = None;
        } else {
            data.shape2d = Some(tools_video::parse_shape2d(sh_val, data.shape2d.as_ref())?);
        }
    }
    if let Some(sp_val) = args.get("sprite") {
        if sp_val.is_null() {
            data.sprite = None;
        } else {
            let mut sp = data.sprite.clone().unwrap_or_default();
            if let Some(size) = sp_val.get("size").and_then(parse_vec2) {
                sp.size = size;
            }
            if let Some(pivot) = sp_val.get("pivot").and_then(parse_vec2) {
                sp.pivot = pivot;
            }
            if let Some(color) = sp_val.get("color").and_then(parse_color) {
                sp.color = color;
            }
            if let Some(layer) = sp_val.get("layer").and_then(|v| v.as_i64()) {
                sp.layer = layer as i32;
            }
            if let Some(tex) = sp_val.get("texture") {
                if tex.is_null() {
                    sp.texture = None;
                } else if let Some(s) = tex.as_str() {
                    sp.texture = if s.trim().is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    };
                }
            }
            if let Some(fx) = sp_val.get("flip_x").and_then(|v| v.as_bool()) {
                sp.flip_x = fx;
            }
            if let Some(fy) = sp_val.get("flip_y").and_then(|v| v.as_bool()) {
                sp.flip_y = fy;
            }
            if let Some(pa) = sp_val.get("pixel_art").and_then(|v| v.as_bool()) {
                sp.pixel_art = pa;
            }
            if let Some(grid) = sp_val.get("sheet_grid").and_then(parse_u32_pair) {
                sp.sheet_grid = grid;
            }
            if let Some(frame) = sp_val.get("frame").and_then(|v| v.as_u64()) {
                sp.frame = frame as u32;
            }
            if let Some(bm) = sp_val.get("blend_mode").and_then(|v| v.as_str()) {
                sp.blend_mode = match bm.to_ascii_lowercase().as_str() {
                    "additive" => BlendMode2D::Additive,
                    _ => BlendMode2D::Alpha,
                };
            }
            if let Some(pf) = sp_val.get("parallax_factor").and_then(parse_vec2) {
                sp.parallax_factor = pf;
            }
            if let Some(us) = sp_val.get("uv_scale").and_then(parse_vec2) {
                sp.uv_scale = us;
            }
            if let Some(uo) = sp_val.get("uv_offset").and_then(parse_vec2) {
                sp.uv_offset = uo;
            }
            if let Some(ys) = sp_val.get("y_sort").and_then(|v| v.as_bool()) {
                sp.y_sort = ys;
            }
            if let Some(yso) = sp_val.get("y_sort_offset").and_then(|v| v.as_f64()) {
                sp.y_sort_offset = yso as f32;
            }
            if let Some(ns) = sp_val.get("nine_slice") {
                sp.nine_slice = if ns.is_null() {
                    None
                } else {
                    parse_padding(Some(ns))
                };
            }
            if let Some(cr) = sp_val.get("clip_rect") {
                sp.clip_rect = if cr.is_null() {
                    None
                } else {
                    parse_color(cr)
                };
            }
            if let Some(sh) = sp_val.get("shader") {
                if sh.is_null() {
                    sp.shader = None;
                } else if let Some(s) = sh.as_str() {
                    sp.shader = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(sp_p) = sp_val.get("shader_params").and_then(parse_color) {
                sp.shader_params = sp_p;
            }
            data.sprite = Some(sp);
        }
    }
    if let Some(p_val) = args.get("particles") {
        if p_val.is_null() {
            data.particles = None;
        } else {
            let mut em = data.particles.clone().unwrap_or_default();
            if let Some(v) = p_val.get("emitting").and_then(|v| v.as_bool()) {
                em.emitting = v;
            }
            if let Some(v) = p_val.get("one_shot").and_then(|v| v.as_bool()) {
                em.one_shot = v;
            }
            if let Some(v) = p_val.get("rate").and_then(|v| v.as_f64()) {
                em.rate = v as f32;
            }
            if let Some(v) = p_val.get("max_particles").and_then(|v| v.as_u64()) {
                em.max_particles = v as u32;
            }
            if let Some(v) = p_val.get("lifetime").and_then(parse_vec2) {
                em.lifetime = v;
            }
            if let Some(v) = p_val.get("speed").and_then(parse_vec2) {
                em.speed = v;
            }
            if let Some(v) = p_val.get("direction_deg").and_then(|v| v.as_f64()) {
                em.direction_deg = v as f32;
            }
            if let Some(v) = p_val.get("spread_deg").and_then(|v| v.as_f64()) {
                em.spread_deg = v as f32;
            }
            if let Some(v) = p_val.get("gravity").and_then(parse_vec2) {
                em.gravity = v;
            }
            if let Some(v) = p_val.get("size_start").and_then(|v| v.as_f64()) {
                em.size_start = v as f32;
            }
            if let Some(v) = p_val.get("size_end").and_then(|v| v.as_f64()) {
                em.size_end = v as f32;
            }
            if let Some(v) = p_val.get("color_start").and_then(parse_color) {
                em.color_start = v;
            }
            if let Some(v) = p_val.get("color_end").and_then(parse_color) {
                em.color_end = v;
            }
            if let Some(v) = p_val.get("layer").and_then(|v| v.as_i64()) {
                em.layer = v as i32;
            }
            if let Some(bm) = p_val.get("blend_mode").and_then(|v| v.as_str()) {
                em.blend_mode = match bm.to_ascii_lowercase().as_str() {
                    "additive" => BlendMode2D::Additive,
                    _ => BlendMode2D::Alpha,
                };
            }
            if let Some(tex) = p_val.get("texture") {
                if tex.is_null() {
                    em.texture = None;
                } else if let Some(s) = tex.as_str() {
                    em.texture = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(v) = p_val.get("pixel_art").and_then(|v| v.as_bool()) {
                em.pixel_art = v;
            }
            if let Some(v) = p_val.get("local_space").and_then(|v| v.as_bool()) {
                em.local_space = v;
            }
            if let Some(v) = p_val.get("auto_despawn").and_then(|v| v.as_bool()) {
                em.auto_despawn = v;
            }
            data.particles = Some(em);
        }
    }
    if let Some(anim_val) = args.get("animation") {
        if anim_val.is_null() {
            data.animation = None;
        } else {
            let mut anim = data.animation.clone().unwrap_or_default();
            if let Some(fps) = anim_val.get("fps").and_then(|v| v.as_f64()) {
                anim.fps = fps as f32;
            }
            if let Some(s) = anim_val.get("start_frame").and_then(|v| v.as_u64()) {
                anim.start_frame = s as u32;
            }
            if let Some(e) = anim_val.get("end_frame").and_then(|v| v.as_u64()) {
                anim.end_frame = e as u32;
            }
            if let Some(l) = anim_val.get("looping").and_then(|v| v.as_bool()) {
                anim.looping = l;
            }
            if let Some(p) = anim_val.get("playing").and_then(|v| v.as_bool()) {
                anim.playing = p;
            }
            if let Some(clips_obj) = anim_val.get("clips").and_then(|v| v.as_object()) {
                for (cname, cval) in clips_obj {
                    if cval.is_null() {
                        anim.clips.remove(cname);
                    } else {
                        let mut clip = anim.clips.get(cname).copied().unwrap_or_default();
                        if let Some(s) = cval.get("start_frame").and_then(|v| v.as_u64()) {
                            clip.start_frame = s as u32;
                        }
                        if let Some(e) = cval.get("end_frame").and_then(|v| v.as_u64()) {
                            clip.end_frame = e as u32;
                        }
                        if let Some(fps) = cval.get("fps").and_then(|v| v.as_f64()) {
                            clip.fps = fps as f32;
                        }
                        if let Some(l) = cval.get("looping").and_then(|v| v.as_bool()) {
                            clip.looping = l;
                        }
                        anim.clips.insert(cname.clone(), clip);
                    }
                }
            }
            if let Some(cc_val) = anim_val.get("current_clip") {
                if cc_val.is_null() {
                    anim.current_clip = None;
                } else if let Some(cc) = cc_val.as_str() {
                    if cc.trim().is_empty() {
                        anim.current_clip = None;
                    } else {
                        anim.current_clip = Some(cc.to_string());
                        if let Some(clip) = anim.clips.get(cc).copied()
                            && anim_val.get("start_frame").is_none()
                            && anim_val.get("end_frame").is_none()
                        {
                            anim.start_frame = clip.start_frame;
                            anim.end_frame = clip.end_frame;
                            anim.fps = clip.fps;
                            anim.looping = clip.looping;
                        }
                    }
                }
            }
            data.animation = Some(anim);
        }
    }
    if let Some(tm_val) = args.get("tilemap") {
        if tm_val.is_null() {
            data.tilemap = None;
        } else {
            let mut tm = data.tilemap.clone().unwrap_or_default();
            if let Some(ts) = tm_val.get("tile_size").and_then(parse_vec2) {
                tm.tile_size = ts;
            }
            if let Some(tset) = tm_val.get("tileset") {
                if tset.is_null() {
                    tm.tileset = None;
                } else if let Some(s) = tset.as_str() {
                    tm.tileset = if s.trim().is_empty() {
                        None
                    } else {
                        Some(s.to_string())
                    };
                }
            }
            if let Some(grid) = tm_val.get("sheet_grid").and_then(parse_u32_pair) {
                tm.sheet_grid = grid;
            }
            if let Some(pa) = tm_val.get("pixel_art").and_then(|v| v.as_bool()) {
                tm.pixel_art = pa;
            }
            if let Some(layer) = tm_val.get("layer").and_then(|v| v.as_i64()) {
                tm.layer = layer as i32;
            }
            if let Some(solid) = tm_val.get("solid").and_then(|v| v.as_bool()) {
                tm.solid = solid;
            }
            if let Some(st_arr) = tm_val.get("solid_tiles").and_then(|v| v.as_array()) {
                tm.solid_tiles = st_arr
                    .iter()
                    .filter_map(|x| x.as_u64().map(|u| u as u32))
                    .collect();
            }
            if let Some(tiles_arr) = tm_val.get("tiles").and_then(|v| v.as_array()) {
                for entry in tiles_arr {
                    if let Some(items) = entry.as_array() {
                        if items.len() >= 3 {
                            if let (Some(c), Some(r), Some(tid)) = (
                                items[0].as_i64(),
                                items[1].as_i64(),
                                items[2].as_u64(),
                            ) {
                                tm.tiles.insert((c as i32, r as i32), tid as u32);
                            }
                        }
                    }
                }
            }
            data.tilemap = Some(tm);
        }
    }
    if let Some(ui_val) = args.get("ui") {
        ui_patch::apply_ui_patch(data, ui_val)?;
    }
    if let Some(v_val) = args.get("velocity") {
        if v_val.is_null() {
            data.velocity = None;
        } else {
            let mut vel = data.velocity.unwrap_or_default();
            if let Some(lin) = v_val.get("linear").and_then(parse_vec3) {
                vel.linear = lin;
            }
            if let Some(ang) = v_val.get("angular_deg").and_then(parse_vec3) {
                vel.angular_deg = ang;
            }
            data.velocity = Some(vel);
        }
    }
    if let Some(c_val) = args.get("collider2d") {
        if c_val.is_null() {
            data.collider2d = None;
        } else {
            let mut col = data.collider2d.unwrap_or_default();
            if let Some(sh) = c_val.get("shape").and_then(|v| v.as_str()) {
                if sh.eq_ignore_ascii_case("circle") {
                    let r = c_val
                        .get("radius")
                        .and_then(|v| v.as_f64())
                        .map(|v| v as f32)
                        .unwrap_or_else(|| col.half_extents[0].max(col.half_extents[1]));
                    col.shape = ColliderShape2D::Circle { radius: r.max(0.5) };
                } else {
                    col.shape = ColliderShape2D::Box;
                }
            } else if let Some(r) = c_val.get("radius").and_then(|v| v.as_f64()) {
                col.shape = ColliderShape2D::Circle {
                    radius: (r as f32).max(0.5),
                };
            }
            if let Some(ext) = c_val.get("half_extents").and_then(parse_vec2) {
                col.half_extents = ext;
            }
            if let Some(off) = c_val.get("offset").and_then(parse_vec2) {
                col.offset = off;
            }
            if let Some(is_static) = c_val.get("is_static").and_then(|v| v.as_bool()) {
                col.is_static = is_static;
            }
            if let Some(is_kinematic) = c_val.get("is_kinematic").and_then(|v| v.as_bool()) {
                col.is_kinematic = is_kinematic;
            }
            if let Some(is_trigger) = c_val.get("is_trigger").and_then(|v| v.as_bool()) {
                col.is_trigger = is_trigger;
            }
            if let Some(is_one_way) = c_val.get("is_one_way").and_then(|v| v.as_bool()) {
                col.is_one_way = is_one_way;
            }
            if let Some(ccd) = c_val.get("ccd").and_then(|v| v.as_bool()) {
                col.ccd = ccd;
            }
            if let Some(rest) = c_val.get("restitution").and_then(|v| v.as_f64()) {
                col.restitution = rest as f32;
            }
            if let Some(layer) = c_val.get("layer").and_then(|v| v.as_u64()) {
                col.layer = layer as u32;
            }
            if let Some(mask) = c_val.get("mask").and_then(|v| v.as_u64()) {
                col.mask = mask as u32;
            }
            data.collider2d = Some(col);
        }
    }
    if let Some(rb_val) = args.get("rigidbody2d") {
        if rb_val.is_null() {
            data.rigidbody2d = None;
        } else {
            let mut rb = data.rigidbody2d.unwrap_or_else(RigidBody2D::default);
            if let Some(gs) = rb_val.get("gravity_scale").and_then(|v| v.as_f64()) {
                rb.gravity_scale = gs as f32;
            }
            if let Some(drag) = rb_val.get("drag").and_then(|v| v.as_f64()) {
                rb.drag = drag as f32;
            }
            if let Some(ms) = rb_val.get("max_speed").and_then(|v| v.as_f64()) {
                rb.max_speed = ms as f32;
            }
            if let Some(mass) = rb_val.get("mass").and_then(|v| v.as_f64()) {
                rb.mass = (mass as f32).max(0.01);
            }
            if let Some(fric) = rb_val.get("friction").and_then(|v| v.as_f64()) {
                rb.friction = (fric as f32).max(0.0);
            }
            data.rigidbody2d = Some(rb);
        }
    }
    if let Some(cam_val) = args.get("camera") {
        if cam_val.is_null() {
            data.camera = None;
        } else {
            let mut cam = data.camera.clone().unwrap_or_default();
            if let Some(active) = cam_val.get("active").and_then(|v| v.as_bool()) {
                cam.active = active;
            }
            if let Some(clear) = cam_val.get("clear_color").and_then(parse_color) {
                cam.clear_color = clear;
            }
            if let Some(ft) = cam_val.get("follow_target") {
                if ft.is_null() {
                    cam.follow_target = None;
                } else if let Some(s) = ft.as_str() {
                    cam.follow_target = (!s.trim().is_empty()).then(|| s.to_string());
                }
            }
            if let Some(fs) = cam_val.get("follow_smooth").and_then(|v| v.as_f64()) {
                cam.follow_smooth = (fs as f32).max(0.0);
            }
            if let Some(bmin) = cam_val.get("bounds_min") {
                cam.bounds_min = if bmin.is_null() { None } else { parse_vec2(bmin) };
            }
            if let Some(bmax) = cam_val.get("bounds_max") {
                cam.bounds_max = if bmax.is_null() { None } else { parse_vec2(bmax) };
            }
            if let Some(vw) = cam_val.get("virtual_width") {
                cam.virtual_width = if vw.is_null() {
                    None
                } else {
                    vw.as_f64().map(|v| (v as f32).max(1.0))
                };
            }
            if let Some(vh) = cam_val.get("virtual_height") {
                cam.virtual_height = if vh.is_null() {
                    None
                } else {
                    vh.as_f64().map(|v| (v as f32).max(1.0))
                };
            }
            if let Some(am) = cam_val.get("aspect_mode").and_then(|v| v.as_str()) {
                cam.aspect_mode = match am.to_ascii_lowercase().as_str() {
                    "fit" => flopr_core::CameraAspectMode::Fit,
                    "cover" => flopr_core::CameraAspectMode::Cover,
                    _ => flopr_core::CameraAspectMode::Expand,
                };
            }
            if let Some(mode_str) = cam_val.get("mode").and_then(|v| v.as_str()) {
                if mode_str.eq_ignore_ascii_case("3d")
                    || mode_str.eq_ignore_ascii_case("perspective3d")
                {
                    let fov = cam_val
                        .get("fov_deg")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(55.0) as f32;
                    let target = cam_val
                        .get("target")
                        .and_then(parse_vec3)
                        .unwrap_or([0.0, 0.0, 0.0]);
                    cam.mode = flopr_core::CameraMode::Perspective3D {
                        fov_deg: fov,
                        target,
                    };
                } else if mode_str.eq_ignore_ascii_case("ortho3d")
                    || mode_str.eq_ignore_ascii_case("orthographic3d")
                {
                    let ortho_height = cam_val
                        .get("ortho_height")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(10.0) as f32;
                    let target = cam_val
                        .get("target")
                        .and_then(parse_vec3)
                        .unwrap_or([0.0, 0.0, 0.0]);
                    cam.mode = flopr_core::CameraMode::Ortho3D {
                        ortho_height: ortho_height.max(0.2),
                        target,
                    };
                } else {
                    let zoom = cam_val
                        .get("zoom")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0) as f32;
                    cam.mode = flopr_core::CameraMode::Ortho2D { zoom };
                }
            } else {
                match &mut cam.mode {
                    flopr_core::CameraMode::Perspective3D { fov_deg, target } => {
                        if let Some(f) = cam_val.get("fov_deg").and_then(|v| v.as_f64()) {
                            *fov_deg = f as f32;
                        }
                        if let Some(t) = cam_val.get("target").and_then(parse_vec3) {
                            *target = t;
                        }
                    }
                    flopr_core::CameraMode::Ortho3D {
                        ortho_height,
                        target,
                    } => {
                        if let Some(oh) = cam_val.get("ortho_height").and_then(|v| v.as_f64()) {
                            *ortho_height = (oh as f32).max(0.2);
                        }
                        if let Some(t) = cam_val.get("target").and_then(parse_vec3) {
                            *target = t;
                        }
                    }
                    flopr_core::CameraMode::Ortho2D { zoom } => {
                        if let Some(z) = cam_val.get("zoom").and_then(|v| v.as_f64()) {
                            *zoom = z as f32;
                        }
                    }
                }
            }
            if let Some(rt) = cam_val.get("render_target") {
                cam.render_target = if rt.is_null() {
                    None
                } else {
                    rt.as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
            }
            if let Some(rts) = cam_val.get("render_target_size").and_then(|v| v.as_array())
                && rts.len() >= 2
                && let (Some(rw), Some(rh)) = (rts[0].as_u64(), rts[1].as_u64())
            {
                cam.render_target_size =
                    [(rw as u32).clamp(32, 1024), (rh as u32).clamp(32, 1024)];
            }
            data.camera = Some(cam);
        }
    }
    if let Some(l_val) = args.get("light2d") {
        if l_val.is_null() {
            data.light2d = None;
        } else {
            let mut l = data.light2d.clone().unwrap_or_else(PointLight2D::default);
            if let Some(col) = l_val.get("color").and_then(parse_vec3) {
                l.color = col;
            }
            if let Some(int) = l_val.get("intensity").and_then(|v| v.as_f64()) {
                l.intensity = int.max(0.0) as f32;
            }
            if let Some(rad) = l_val.get("radius").and_then(|v| v.as_f64()) {
                l.radius = rad.max(1.0) as f32;
            }
            if let Some(en) = l_val.get("enabled").and_then(|v| v.as_bool()) {
                l.enabled = en;
            }
            if let Some(ca) = l_val.get("cone_angle_deg").and_then(|v| v.as_f64()) {
                l.cone_angle_deg = (ca as f32).clamp(0.0, 360.0);
            }
            if let Some(dir) = l_val.get("direction_deg").and_then(|v| v.as_f64()) {
                l.direction_deg = dir as f32;
            }
            if let Some(soft) = l_val.get("cone_softness").and_then(|v| v.as_f64()) {
                l.cone_softness = (soft as f32).clamp(0.0, 1.0);
            }
            data.light2d = Some(l);
        }
    }
    if let Some(ap_val) = args.get("anim_player") {
        if ap_val.is_null() {
            data.anim_player = None;
        } else {
            let mut ap = data
                .anim_player
                .clone()
                .unwrap_or_else(AnimationPlayer::default);
            if let Some(cc) = ap_val.get("current_clip").and_then(|v| v.as_str()) {
                ap.current_clip = cc.to_string();
            }
            if let Some(pl) = ap_val.get("playing").and_then(|v| v.as_bool()) {
                ap.playing = pl;
            }
            if let Some(sp) = ap_val.get("speed").and_then(|v| v.as_f64()) {
                ap.speed = sp as f32;
            }
            if let Some(clips_val) = ap_val.get("clips")
                && let Ok(parsed) = serde_json::from_value::<
                    BTreeMap<String, flopr_core::AnimClip>,
                >(clips_val.clone())
            {
                ap.clips = parsed;
            }
            data.anim_player = Some(ap);
        }
    }
    if let Some(sc_path) = args.get("script_path") {
        if sc_path.is_null() {
            data.script = None;
        } else if let Some(s) = sc_path.as_str() {
            let params = data
                .script
                .as_ref()
                .map(|existing| existing.params.clone())
                .unwrap_or_default();
            data.script = Some(Script {
                path: s.to_string(),
                params,
            });
        }
    }
    if let Some(params_val) = args.get("script_params") {
        if let Some(obj) = params_val.as_object() {
            let mut sc = data.script.take().unwrap_or(Script {
                path: String::from("scripts/player.rhai"),
                params: BTreeMap::new(),
            });
            for (k, v) in obj {
                if v.is_null() {
                    sc.params.remove(k);
                } else {
                    sc.params.insert(k.clone(), json_to_script_value(v));
                }
            }
            data.script = Some(sc);
        }
    }
    let warnings = tools3d::apply_entity_patch_3d(world, data, args)?;
    gameplay::apply_entity_patch_gameplay(data, args)?;
    Ok(warnings)
}

