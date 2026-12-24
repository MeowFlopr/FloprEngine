use flopr_core::{
    Collider2D, Collider3D, ColliderShape2D, ColliderShape3D, EngineWorld, EntityData, EntityMeta,
    Mesh3D, MeshKind, Sprite2D, TileMap2D, ViewMode, collider3d_local_aabb,
    entity_mesh_local_aabb,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn collider2d_half_size(col: &Collider2D, scale: [f32; 3]) -> (f32, f32) {
    match col.shape {
        ColliderShape2D::Box => (
            col.half_extents[0].abs() * scale[0].abs(),
            col.half_extents[1].abs() * scale[1].abs(),
        ),
        ColliderShape2D::Circle { radius } => {
            let r = radius.abs() * scale[0].abs().max(scale[1].abs());
            (r, r)
        }
    }
}

pub(crate) struct SpatialAuditSummary {
    pub floating_props: usize,
    pub overlapping_props: usize,
    pub collider_mismatches: usize,
    pub ysort_issues: usize,
}

fn next_rng_f32(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / 16_777_216.0
}

fn is_ancestor(parent_map: &HashMap<u64, Option<u64>>, anc: u64, mut node: u64) -> bool {
    for _ in 0..64 {
        let Some(Some(p)) = parent_map.get(&node) else {
            return false;
        };
        if *p == anc {
            return true;
        }
        node = *p;
    }
    false
}

fn is_surface_or_overhead_tag(tag: &str) -> bool {
    matches!(
        tag.trim().to_ascii_lowercase().as_str(),
        "floor" | "ground" | "terrain" | "platform" | "road" | "water" | "sky" | "ceiling" | "roof"
    )
}

fn is_plane_or_surface_3d(meta: &EntityMeta, mesh_opt: Option<&Mesh3D>) -> bool {
    is_surface_or_overhead_tag(&meta.tag) || mesh_opt.is_some_and(|m| m.kind == MeshKind::Plane)
}

pub(crate) fn apply_post_spawn_spatial_opts(world: &mut EngineWorld, id: u64, args: &Value) {
    if let Some(ac) = args.get("auto_collider3d") {
        let shape_hint = match ac {
            Value::Bool(true) => Some(None),
            Value::String(s) if !s.trim().is_empty() => Some(Some(s.trim())),
            _ => None,
        };
        if let Some(hint) = shape_hint {
            world.fit_entity_collider3d_to_mesh(id, hint);
            if let Some(cv) = args.get("collider3d")
                && let Some(&ent) = world.id_to_entity.get(&id)
                && let Ok(mut col) = world.ecs.get::<&mut Collider3D>(ent)
            {
                if let Some(b) = cv.get("is_static").and_then(|v| v.as_bool()) {
                    col.is_static = b;
                }
                if let Some(b) = cv.get("is_trigger").and_then(|v| v.as_bool()) {
                    col.is_trigger = b;
                }
            }
        }
    }

    if args
        .get("snap_to_surface")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let offset = args
            .get("surface_offset")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as f32;
        world.snap_entity_to_surface_3d(id, offset);
    }
}

pub(crate) fn execute_scatter_entities(
    world: &mut EngineWorld,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let prefab_path = args
        .get("prefab_path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let template = args.get("template").filter(|v| v.is_object());
    if prefab_path.is_none() && template.is_none() {
        return Err(String::from(
            "scatter_entities requires either 'prefab_path' or 'template'",
        ));
    }

    let bmin_arr = args
        .get("bounds_min")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 2)
        .ok_or_else(|| String::from("Missing bounds_min [min_x, min_z_or_y]"))?;
    let bmax_arr = args
        .get("bounds_max")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() >= 2)
        .ok_or_else(|| String::from("Missing bounds_max [max_x, max_z_or_y]"))?;
    let x0 = bmin_arr[0].as_f64().ok_or("Invalid bounds_min[0]")? as f32;
    let z0 = bmin_arr[1].as_f64().ok_or("Invalid bounds_min[1]")? as f32;
    let x1 = bmax_arr[0].as_f64().ok_or("Invalid bounds_max[0]")? as f32;
    let z1 = bmax_arr[1].as_f64().ok_or("Invalid bounds_max[1]")? as f32;
    let (min_x, max_x) = (x0.min(x1), x0.max(x1));
    let (min_z, max_z) = (z0.min(z1), z0.max(z1));

    let count = args
        .get("count")
        .and_then(|v| v.as_u64())
        .unwrap_or(10)
        .clamp(1, 256) as usize;
    let is_3d = world.view_mode == ViewMode::Mode3D;
    let default_spacing = if is_3d { 1.5 } else { 48.0 };
    let min_spacing = args
        .get("min_spacing")
        .and_then(|v| v.as_f64())
        .unwrap_or(default_spacing)
        .max(0.05) as f32;
    let mut rng = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
    let prefix = args
        .get("name_prefix")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Prop");
    let snap_to_surface = args
        .get("snap_to_surface")
        .and_then(|v| v.as_bool())
        .unwrap_or(is_3d);
    let surface_offset = args
        .get("surface_offset")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as f32;
    let avoid_overlap = args
        .get("avoid_overlap")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let yaw_range = args.get("yaw_range").and_then(|v| v.as_array()).and_then(|a| {
        if a.len() >= 2 {
            Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32])
        } else {
            None
        }
    });
    let scale_range = args
        .get("scale_range")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            if a.len() >= 2 {
                Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32])
            } else {
                None
            }
        });

    let mut obstacles: Vec<([f32; 2], [f32; 2])> = Vec::new();
    if avoid_overlap {
        if is_3d {
            let mut entries = Vec::new();
            for (meta, mesh, col) in world
                .ecs
                .query::<(&EntityMeta, Option<&Mesh3D>, Option<&Collider3D>)>()
                .iter()
            {
                if !world.is_entity_active_in_hierarchy(meta.id)
                    || is_plane_or_surface_3d(meta, mesh)
                    || col.is_some_and(|c| c.is_trigger)
                {
                    continue;
                }
                if mesh.is_some() || col.is_some() {
                    entries.push(meta.id);
                }
            }
            for eid in entries {
                if let Some((wmin, wmax)) = world.entity_world_aabb_3d(eid) {
                    obstacles.push(([wmin[0], wmin[2]], [wmax[0], wmax[2]]));
                }
            }
        } else {
            for (meta, col) in world.ecs.query::<(&EntityMeta, &Collider2D)>().iter() {
                if !world.is_entity_active_in_hierarchy(meta.id) || col.is_trigger {
                    continue;
                }
                let wt = world.world_transform(meta.id);
                let (hx, hy) = collider2d_half_size(col, wt.scale);
                let cx = wt.position[0] + col.offset[0] * wt.scale[0];
                let cy = wt.position[1] + col.offset[1] * wt.scale[1];
                obstacles.push(([cx - hx, cy - hy], [cx + hx, cy + hy]));
            }
        }
    }

    let candidate_pad = min_spacing * 0.35;
    let spacing_sq = min_spacing * min_spacing;
    let mut placed_pts: Vec<[f32; 2]> = Vec::with_capacity(count);
    let mut placed_out: Vec<Value> = Vec::with_capacity(count);
    let max_attempts = count.saturating_mul(24).max(32);

    for _ in 0..max_attempts {
        if placed_out.len() >= count {
            break;
        }
        let cx = min_x + next_rng_f32(&mut rng) * (max_x - min_x);
        let cz = min_z + next_rng_f32(&mut rng) * (max_z - min_z);
        if placed_pts
            .iter()
            .any(|p| (p[0] - cx) * (p[0] - cx) + (p[1] - cz) * (p[1] - cz) < spacing_sq)
        {
            continue;
        }
        if avoid_overlap
            && obstacles.iter().any(|(omin, omax)| {
                cx >= omin[0] - candidate_pad
                    && cx <= omax[0] + candidate_pad
                    && cz >= omin[1] - candidate_pad
                    && cz <= omax[1] + candidate_pad
            })
        {
            continue;
        }
        placed_pts.push([cx, cz]);

        let idx = placed_out.len() + 1;
        let name = format!("{prefix}_{idx:02}");
        let mut patch = template.cloned().unwrap_or_else(|| json!({}));
        let pos_arr = if is_3d {
            json!([cx, 0.0, cz])
        } else {
            json!([cx, cz, 0.0])
        };
        if let Some(obj) = patch.as_object_mut() {
            obj.insert(String::from("name"), Value::String(name.clone()));
            obj.insert(String::from("position"), pos_arr);
            if let Some(p) = args.get("parent") {
                obj.insert(String::from("parent"), p.clone());
            }
            if let Some([ymin, ymax]) = yaw_range {
                let deg = ymin + next_rng_f32(&mut rng) * (ymax - ymin);
                if is_3d {
                    obj.insert(String::from("rotation_deg"), json!([0.0, deg, 0.0]));
                } else {
                    obj.insert(String::from("rotation_deg"), json!([0.0, 0.0, deg]));
                }
            }
            if let Some([smin, smax]) = scale_range {
                let sc = (smin + next_rng_f32(&mut rng) * (smax - smin)).max(0.05);
                obj.insert(String::from("scale"), json!([sc, sc, sc]));
            }
            if let Some(ac) = args.get("auto_collider3d") {
                obj.insert(String::from("auto_collider3d"), ac.clone());
            }
            if snap_to_surface {
                obj.insert(String::from("snap_to_surface"), Value::Bool(true));
                obj.insert(
                    String::from("surface_offset"),
                    json!(surface_offset),
                );
            }
        }

        let id = if let Some(pp) = prefab_path {
            let init_pos = if is_3d {
                [cx, 0.0, cz]
            } else {
                [cx, cz, 0.0]
            };
            let eid = world
                .spawn_prefab(pp, Some(init_pos), Some(name.clone()))
                .map_err(|e| e.to_string())?;
            let mut data = world
                .get_entity_data(eid)
                .ok_or_else(|| format!("Spawned prefab {eid} missing"))?;
            crate::apply_entity_patch(world, &mut data, &patch)?;
            world.update_entity_data(data).map_err(|e| e.to_string())?;
            apply_post_spawn_spatial_opts(world, eid, &patch);
            eid
        } else {
            let mut data = EntityData::new_empty(0, &name);
            crate::apply_entity_patch(world, &mut data, &patch)?;
            let eid = world.spawn_from_data(data);
            apply_post_spawn_spatial_opts(world, eid, &patch);
            eid
        };

        let final_pos = world
            .get_entity_data(id)
            .map(|d| d.transform.position)
            .unwrap_or([0.0; 3]);
        placed_out.push(json!({
            "id": id,
            "name": name,
            "position": final_pos,
        }));
    }

    Ok((
        json!({
            "placed_count": placed_out.len(),
            "requested_count": count,
            "min_spacing": min_spacing,
            "seed": args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42),
            "entities": placed_out,
        }),
        None,
    ))
}

fn collect_parent_map(world: &EngineWorld) -> HashMap<u64, Option<u64>> {
    let mut map = HashMap::new();
    for meta in world.ecs.query::<&EntityMeta>().iter() {
        map.insert(meta.id, meta.parent);
    }
    map
}

fn push_capped(arr: &mut Vec<Value>, item: Value, max_items: usize, total_counter: &mut usize) {
    *total_counter += 1;
    if arr.len() < max_items {
        arr.push(item);
    }
}

pub(crate) fn inspect_scene_layout_data(
    world: &mut EngineWorld,
    grid_size: Option<f32>,
    max_issues: usize,
) -> (Value, SpatialAuditSummary) {
    let parent_map = collect_parent_map(world);
    let max_items = max_issues.clamp(1, 200);

    if world.view_mode == ViewMode::Mode3D {
        struct Ent3DInfo {
            id: u64,
            name: String,
            is_surface: bool,
            is_wall: bool,
            is_trigger: bool,
            is_static: bool,
            has_mesh: bool,
            has_non_plane_mesh: bool,
            mesh: Option<Mesh3D>,
            col: Option<Collider3D>,
            pos: [f32; 3],
            scale: [f32; 3],
            wmin: [f32; 3],
            wmax: [f32; 3],
        }

        let mut list = Vec::new();
        let mut raw_ids = Vec::new();
        for (meta, mesh, col) in world
            .ecs
            .query::<(&EntityMeta, Option<&Mesh3D>, Option<&Collider3D>)>()
            .iter()
        {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            if mesh.is_none() && col.is_none() {
                continue;
            }
            raw_ids.push((meta.id, meta.name.clone(), meta.tag.clone(), mesh.cloned(), col.cloned()));
        }

        for (id, name, tag, mesh, col) in raw_ids {
            let wt = world.world_transform(id);
            let Some((wmin, wmax)) = world.entity_world_aabb_3d(id) else {
                continue;
            };
            let is_surface = is_surface_or_overhead_tag(&tag)
                || mesh.as_ref().is_some_and(|m| m.kind == MeshKind::Plane);
            let is_trigger = col.as_ref().is_some_and(|c| c.is_trigger);
            let is_static = col.as_ref().map(|c| c.is_static).unwrap_or(true);
            let has_mesh = mesh.is_some();
            let has_non_plane_mesh = mesh.as_ref().is_some_and(|m| m.kind != MeshKind::Plane);
            list.push(Ent3DInfo {
                id,
                name,
                is_surface,
                is_wall: tag.trim().eq_ignore_ascii_case("wall"),
                is_trigger,
                is_static,
                has_mesh,
                has_non_plane_mesh,
                mesh,
                col,
                pos: wt.position,
                scale: wt.scale,
                wmin,
                wmax,
            });
        }

        let mut floating = Vec::new();
        let mut floating_total = 0usize;
        let mut sunken = Vec::new();
        let mut sunken_total = 0usize;
        let mut mismatches = Vec::new();
        let mut mismatch_total = 0usize;
        let mut off_grid = Vec::new();
        let mut off_grid_total = 0usize;

        for e in &list {
            if !e.is_surface && !e.is_trigger && e.has_mesh {
                let cx = (e.wmin[0] + e.wmax[0]) * 0.5;
                let cz = (e.wmin[2] + e.wmax[2]) * 0.5;
                let ignore = world.collect_subtree_ids(e.id);
                let surface_y = world
                    .raycast_static_surface_3d(cx, e.wmax[1] + 0.05, cz, &ignore)
                    .unwrap_or(0.0);
                let gap = e.wmin[1] - surface_y;
                let wall_supported = gap > 0.15
                    && list.iter().any(|other| {
                        other.id != e.id
                            && other.has_mesh
                            && other.is_static
                            && !is_ancestor(&parent_map, e.id, other.id)
                            && !is_ancestor(&parent_map, other.id, e.id)
                            && other.is_wall
                            && !other.is_trigger
                            && other.wmin[1] < e.wmax[1]
                            && other.wmax[1] > e.wmin[1]
                            && [0, 2].into_iter().any(|axis| {
                                let tangent = 2 - axis;
                                let gap = (other.wmin[axis] - e.wmax[axis])
                                    .max(e.wmin[axis] - other.wmax[axis]);
                                gap.abs() <= 0.05
                                    && other.wmin[tangent] < e.wmax[tangent]
                                    && other.wmax[tangent] > e.wmin[tangent]
                            })
                    });
                if gap > 0.15 && !wall_supported {
                    push_capped(
                        &mut floating,
                        json!({
                            "id": e.id,
                            "name": e.name,
                            "bottom_y": e.wmin[1],
                            "surface_y": surface_y,
                            "gap": gap,
                        }),
                        max_items,
                        &mut floating_total,
                    );
                } else if gap < -0.15 && e.wmax[1] > surface_y {
                    push_capped(
                        &mut sunken,
                        json!({
                            "id": e.id,
                            "name": e.name,
                            "bottom_y": e.wmin[1],
                            "surface_y": surface_y,
                            "depth": -gap,
                        }),
                        max_items,
                        &mut sunken_total,
                    );
                }
            }

            if e.has_non_plane_mesh
                && let (Some(mesh), Some(col)) = (&e.mesh, &e.col)
                && col.shape != ColliderShape3D::TriMesh
            {
                let (ml_min, ml_max) = entity_mesh_local_aabb(world, mesh);
                let (cl_min, cl_max) = collider3d_local_aabb(col, Some(mesh), world);
                let mut ratio_bad = false;
                for ax in 0..3 {
                    let ms = ((ml_max[ax] - ml_min[ax]) * e.scale[ax].abs()).max(0.05);
                    let cs = ((cl_max[ax] - cl_min[ax]) * e.scale[ax].abs()).max(0.05);
                    let ratio = cs / ms;
                    if ratio > 2.5 || ratio < 0.35 {
                        ratio_bad = true;
                        break;
                    }
                }
                let mc_y = (ml_min[1] + ml_max[1]) * 0.5 * e.scale[1].abs();
                let cc_y = (cl_min[1] + cl_max[1]) * 0.5 * e.scale[1].abs();
                if ratio_bad || (mc_y - cc_y).abs() > 0.6 {
                    push_capped(
                        &mut mismatches,
                        json!({
                            "id": e.id,
                            "name": e.name,
                            "mesh_size": [
                                (ml_max[0] - ml_min[0]) * e.scale[0].abs(),
                                (ml_max[1] - ml_min[1]) * e.scale[1].abs(),
                                (ml_max[2] - ml_min[2]) * e.scale[2].abs(),
                            ],
                            "collider_size": [
                                (cl_max[0] - cl_min[0]) * e.scale[0].abs(),
                                (cl_max[1] - cl_min[1]) * e.scale[1].abs(),
                                (cl_max[2] - cl_min[2]) * e.scale[2].abs(),
                            ],
                        }),
                        max_items,
                        &mut mismatch_total,
                    );
                }
            }

            if let Some(gs) = grid_size
                && gs > 0.01
                && !e.is_surface
                && e.is_static
            {
                let dx = (e.pos[0] - (e.pos[0] / gs).round() * gs).abs();
                let dz = (e.pos[2] - (e.pos[2] / gs).round() * gs).abs();
                if dx > 0.05 || dz > 0.05 {
                    push_capped(
                        &mut off_grid,
                        json!({
                            "id": e.id,
                            "name": e.name,
                            "position": e.pos,
                            "grid_size": gs,
                            "delta_xz": [dx, dz],
                        }),
                        max_items,
                        &mut off_grid_total,
                    );
                }
            }
        }

        let mut overlaps = Vec::new();
        let mut overlap_total = 0usize;
        for i in 0..list.len() {
            if list[i].is_surface || list[i].is_trigger {
                continue;
            }
            for j in (i + 1)..list.len() {
                if list[j].is_surface || list[j].is_trigger {
                    continue;
                }
                if is_ancestor(&parent_map, list[i].id, list[j].id)
                    || is_ancestor(&parent_map, list[j].id, list[i].id)
                {
                    continue;
                }
                let ox = list[i].wmax[0].min(list[j].wmax[0]) - list[i].wmin[0].max(list[j].wmin[0]);
                let oy = list[i].wmax[1].min(list[j].wmax[1]) - list[i].wmin[1].max(list[j].wmin[1]);
                let oz = list[i].wmax[2].min(list[j].wmax[2]) - list[i].wmin[2].max(list[j].wmin[2]);
                if ox > 0.08 && oy > 0.08 && oz > 0.08 {
                    push_capped(
                        &mut overlaps,
                        json!({
                            "a_id": list[i].id,
                            "a_name": list[i].name,
                            "b_id": list[j].id,
                            "b_name": list[j].name,
                            "overlap": [ox, oy, oz],
                        }),
                        max_items,
                        &mut overlap_total,
                    );
                }
            }
        }

        let issue_count = floating_total + sunken_total + overlap_total + mismatch_total;
        let json_out = json!({
            "view_mode": "Mode3D",
            "entity_count": list.len(),
            "issue_count": issue_count,
            "passed": issue_count == 0,
            "floating_entities": floating,
            "sunken_entities": sunken,
            "overlapping_pairs": overlaps,
            "collider_mismatches": mismatches,
            "off_grid": off_grid,
            "off_grid_count": off_grid_total,
        });
        let summary = SpatialAuditSummary {
            floating_props: floating_total,
            overlapping_props: overlap_total,
            collider_mismatches: mismatch_total,
            ysort_issues: 0,
        };
        (json_out, summary)
    } else {
        struct Col2DInfo {
            id: u64,
            name: String,
            min: [f32; 2],
            max: [f32; 2],
            is_tilemap: bool,
        }
        let mut cols = Vec::new();
        let mut ysort_sprites = 0usize;
        let mut ysort_layers: HashMap<i32, usize> = HashMap::new();
        let mut sprite_entries = Vec::new();

        for (meta, col, sp, tm, ui) in world
            .ecs
            .query::<(
                &EntityMeta,
                Option<&Collider2D>,
                Option<&Sprite2D>,
                Option<&TileMap2D>,
                Option<&flopr_core::UiElement>,
            )>()
            .iter()
        {
            if !world.is_entity_active_in_hierarchy(meta.id) || ui.is_some() {
                continue;
            }
            let wt = world.world_transform(meta.id);
            if let Some(c) = col
                && !c.is_trigger
            {
                let (hx, hy) = collider2d_half_size(c, wt.scale);
                let cx = wt.position[0] + c.offset[0] * wt.scale[0];
                let cy = wt.position[1] + c.offset[1] * wt.scale[1];
                cols.push(Col2DInfo {
                    id: meta.id,
                    name: meta.name.clone(),
                    min: [cx - hx, cy - hy],
                    max: [cx + hx, cy + hy],
                    is_tilemap: tm.is_some(),
                });
            }
            if let Some(s) = sp {
                if s.y_sort {
                    ysort_sprites += 1;
                    *ysort_layers.entry(s.layer).or_default() += 1;
                }
                sprite_entries.push((
                    meta.id,
                    meta.name.clone(),
                    wt.scale,
                    s.clone(),
                    col.copied(),
                ));
            }
        }

        let mut overlaps = Vec::new();
        let mut overlap_total = 0usize;
        for i in 0..cols.len() {
            for j in (i + 1)..cols.len() {
                if cols[i].is_tilemap && cols[j].is_tilemap {
                    continue;
                }
                if is_ancestor(&parent_map, cols[i].id, cols[j].id)
                    || is_ancestor(&parent_map, cols[j].id, cols[i].id)
                {
                    continue;
                }
                let ox = cols[i].max[0].min(cols[j].max[0]) - cols[i].min[0].max(cols[j].min[0]);
                let oy = cols[i].max[1].min(cols[j].max[1]) - cols[i].min[1].max(cols[j].min[1]);
                if ox > 2.0 && oy > 2.0 {
                    push_capped(
                        &mut overlaps,
                        json!({
                            "a_id": cols[i].id,
                            "a_name": cols[i].name,
                            "b_id": cols[j].id,
                            "b_name": cols[j].name,
                            "overlap": [ox, oy],
                        }),
                        max_items,
                        &mut overlap_total,
                    );
                }
            }
        }

        let dom_layer = ysort_layers
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(l, _)| l)
            .unwrap_or(0);
        let mut ysort_issues = Vec::new();
        let mut ysort_total = 0usize;
        let mut mismatches = Vec::new();
        let mut mismatch_total = 0usize;

        for (id, name, scale, sp, col_opt) in &sprite_entries {
            let sw = sp.size[0].abs() * scale[0].abs();
            let sh = sp.size[1].abs() * scale[1].abs();
            if ysort_sprites >= 2 {
                if sp.layer == dom_layer
                    && sh >= 24.0
                    && (!sp.y_sort || (sp.pivot[1] > 0.25 && sp.y_sort_offset.abs() < 1.0))
                {
                    push_capped(
                        &mut ysort_issues,
                        json!({
                            "id": id,
                            "name": name,
                            "reason": if !sp.y_sort {
                                "missing_y_sort_on_dominant_layer"
                            } else {
                                "y_sort_pivot_not_at_foot_baseline"
                            },
                            "layer": sp.layer,
                            "pivot_y": sp.pivot[1],
                        }),
                        max_items,
                        &mut ysort_total,
                    );
                }
            }
            if let Some(c) = col_opt
                && !c.is_trigger
                && sw > 1.0
                && sh > 1.0
            {
                let (hx, hy) = collider2d_half_size(c, *scale);
                let (cw, ch) = (hx * 2.0, hy * 2.0);
                let rw = cw / sw;
                let rh = ch / sh;
                if rw > 2.2 || rh > 2.2 || (!sp.y_sort && (rw < 0.2 || rh < 0.2)) {
                    push_capped(
                        &mut mismatches,
                        json!({
                            "id": id,
                            "name": name,
                            "sprite_size": [sw, sh],
                            "collider_size": [cw, ch],
                        }),
                        max_items,
                        &mut mismatch_total,
                    );
                }
            }
        }

        let issue_count = overlap_total + ysort_total + mismatch_total;
        let json_out = json!({
            "view_mode": "Mode2D",
            "entity_count": sprite_entries.len().max(cols.len()),
            "issue_count": issue_count,
            "passed": issue_count == 0,
            "overlapping_solid_colliders": overlaps,
            "ysort_issues": ysort_issues,
            "collider_mismatches": mismatches,
        });
        let summary = SpatialAuditSummary {
            floating_props: 0,
            overlapping_props: overlap_total,
            collider_mismatches: mismatch_total,
            ysort_issues: ysort_total,
        };
        (json_out, summary)
    }
}

pub(crate) fn summarize_layout_issues(world: &mut EngineWorld) -> SpatialAuditSummary {
    inspect_scene_layout_data(world, None, 16).1
}

pub(crate) fn execute_inspect_scene_layout(
    world: &mut EngineWorld,
    args: &Value,
) -> Result<(Value, Option<String>), String> {
    let grid_size = args
        .get("grid_size")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);
    let max_issues = args
        .get("max_issues")
        .and_then(|v| v.as_u64())
        .unwrap_or(40) as usize;
    let (res, _) = inspect_scene_layout_data(world, grid_size, max_issues);
    Ok((res, None))
}

pub(crate) fn tool_definition_scatter_entities() -> Value {
    json!({
        "name": "scatter_entities",
        "description": "Scatter prefab/template entities inside bounds with min_spacing and surface snap.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "prefab_path": { "type": "string" },
                "template": {},
                "count": { "type": "integer" },
                "bounds_min": { "type": "array" },
                "bounds_max": { "type": "array" },
                "min_spacing": { "type": "number" },
                "seed": { "type": "integer" },
                "name_prefix": { "type": "string" },
                "parent": {},
                "yaw_range": { "type": "array" },
                "scale_range": { "type": "array" },
                "snap_to_surface": { "type": "boolean" },
                "surface_offset": { "type": "number" },
                "avoid_overlap": { "type": "boolean" },
                "auto_collider3d": {}
            },
            "required": ["bounds_min", "bounds_max"]
        }
    })
}

pub(crate) fn tool_definition_inspect_scene_layout() -> Value {
    json!({
        "name": "inspect_scene_layout",
        "description": "Detect floating/sunken 3D meshes, solid overlaps, collider mismatches, and 2D y_sort issues.",
        "inputSchema": {
            "type": "object",
            "properties": { "grid_size": { "type": "number" }, "max_issues": { "type": "integer" } }
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;
    use std::fs;

    #[test]
    fn wall_supported_requires_a_wall_and_contact() {
        let mut rt = EngineRuntime::new_headless();
        let built = rt.execute_tool("build_scene_blueprint", &json!({
            "view_mode":"3d", "clear_scene":true, "entities":[
                {"name":"Partition","tag":"wall","position":[0,1.5,0],"scale":[4,3,0.2],"mesh":{"kind":"cube"}},
                {"name":"Lamp","position":[0,2,0.2],"scale":[0.2,0.2,0.2],"mesh":{"kind":"cube"}},
                {"name":"Loose","position":[1,2,0.31],"scale":[0.2,0.2,0.2],"mesh":{"kind":"cube"}},
                {"name":"Crate","position":[5,1.5,0],"scale":[1,3,1],"mesh":{"kind":"cube"}},
                {"name":"Prop","position":[5,2,0.62],"scale":[0.2,0.2,0.2],"mesh":{"kind":"cube"}}
            ]
        }), None);
        assert!(built.ok, "{:?}", built.error);
        let audit = rt.execute_tool("inspect_scene_layout", &json!({}), None);
        let mut names: Vec<_> = audit.result["floating_entities"].as_array().unwrap()
            .iter().map(|e| e["name"].as_str().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["Loose", "Prop"]);
    }

    #[test]
    fn spawn_snap_auto_collider_scatter_and_layout_audit_work() {
        let dir = std::env::temp_dir().join("flopr_mcp_spatial_p3_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "SpatialP3" }),
                None
            )
            .ok
        );
        assert!(
            rt.execute_tool("set_view_mode", &json!({ "mode": "3d" }), None)
                .ok
        );

        assert!(
            rt.execute_tool(
                "spawn_entity",
                &json!({
                    "name": "Terrain",
                    "tag": "ground",
                    "position": [0.0, -0.5, 0.0],
                    "scale": [30.0, 1.0, 30.0],
                    "mesh": { "kind": "cube" },
                    "collider3d": { "shape": "box", "half_extents": [0.5, 0.5, 0.5], "is_static": true }
                }),
                None
            )
            .ok
        );

        let snapped = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Pillar",
                "position": [0.0, 10.0, 0.0],
                "scale": [1.0, 2.0, 1.0],
                "mesh": { "kind": "cylinder" },
                "auto_collider3d": "cylinder",
                "snap_to_surface": true
            }),
            None,
        );
        assert!(snapped.ok, "{:?}", snapped.error);
        let py = snapped.result["entity"]["transform"]["position"][1]
            .as_f64()
            .unwrap();
        assert!((py - 1.0).abs() < 1e-2, "snapped py={py}");

        let sc = rt.execute_tool(
            "scatter_entities",
            &json!({
                "count": 6,
                "bounds_min": [-8.0, -8.0],
                "bounds_max": [8.0, 8.0],
                "min_spacing": 2.5,
                "seed": 7,
                "name_prefix": "Crate",
                "yaw_range": [0.0, 180.0],
                "template": {
                    "mesh": { "kind": "cube" },
                    "collider3d": { "is_static": true }
                }
            }),
            None,
        );
        assert!(sc.ok, "{:?}", sc.error);
        assert_eq!(sc.result["placed_count"].as_u64().unwrap(), 6);

        let clean = rt.execute_tool("inspect_scene_layout", &json!({}), None);
        assert!(clean.ok);
        assert_eq!(clean.result["passed"], true, "{:?}", clean.result);

        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "Floater", "position": [4.0, 4.0, 4.0], "mesh": { "kind": "cube" } },
                        { "name": "OverlapA", "position": [-4.0, 0.5, -4.0], "mesh": { "kind": "cube" } },
                        { "name": "OverlapB", "position": [-3.7, 0.5, -3.8], "mesh": { "kind": "cube" } },
                        {
                            "name": "TinyCol",
                            "position": [6.0, 0.5, -6.0],
                            "scale": [2.0, 2.0, 2.0],
                            "mesh": { "kind": "cube" },
                            "collider3d": { "shape": "box", "half_extents": [0.05, 0.05, 0.05], "is_static": true }
                        }
                    ]
                }),
                None
            )
            .ok
        );

        let dirty = rt.execute_tool("inspect_scene_layout", &json!({}), None);
        assert!(dirty.ok);
        assert_eq!(dirty.result["passed"], false);
        assert!(!dirty.result["floating_entities"].as_array().unwrap().is_empty());
        assert!(!dirty.result["overlapping_pairs"].as_array().unwrap().is_empty());
        assert!(!dirty.result["collider_mismatches"].as_array().unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspect_scene_layout_catches_2d_overlaps_and_ysort_issues() {
        let dir = std::env::temp_dir().join("flopr_mcp_spatial_2d_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "Spatial2D" }),
                None
            )
            .ok
        );

        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "Hero", "position": [0.0, 0.0, 0.0], "sprite": { "size": [32.0, 48.0], "pivot": [0.5, 0.0], "y_sort": true, "layer": 0 }, "collider2d": { "half_extents": [16.0, 16.0] } },
                        { "name": "Npc", "position": [8.0, 4.0, 0.0], "sprite": { "size": [32.0, 48.0], "pivot": [0.5, 0.0], "y_sort": true, "layer": 0 }, "collider2d": { "half_extents": [16.0, 16.0] } },
                        { "name": "Tree", "position": [200.0, 0.0, 0.0], "sprite": { "size": [64.0, 96.0], "pivot": [0.5, 0.5], "y_sort": false, "layer": 0 } }
                    ]
                }),
                None
            )
            .ok
        );

        let res = rt.execute_tool("inspect_scene_layout", &json!({}), None);
        assert!(res.ok);
        assert_eq!(res.result["passed"], false);
        assert!(!res.result["overlapping_solid_colliders"].as_array().unwrap().is_empty());
        assert!(!res.result["ysort_issues"].as_array().unwrap().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
