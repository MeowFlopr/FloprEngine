use crate::rig_skin::BoneSpec;
use crate::spec::{ModelPartSpec, PartGeometrySpec};
use crate::surface_nets::RawMesh3D;
use crate::{derive_mirrored_name, rot_from_deg};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

fn default_true() -> bool {
    true
}

fn default_one() -> f32 {
    1.0
}

fn default_conform_dir() -> [f32; 3] {
    [0.0, 0.0, -1.0]
}

fn default_conform_offset() -> f32 {
    0.003
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AttachAnchor {
    #[default]
    #[serde(alias = "center")]
    Center,
    #[serde(alias = "top")]
    Top,
    #[serde(alias = "bottom")]
    Bottom,
    #[serde(alias = "front")]
    Front,
    #[serde(alias = "back")]
    Back,
    #[serde(alias = "left")]
    Left,
    #[serde(alias = "right")]
    Right,
    #[serde(alias = "top_left", alias = "shoulder_l")]
    TopLeft,
    #[serde(alias = "top_right", alias = "shoulder_r")]
    TopRight,
}

impl AttachAnchor {
    fn mirror_axes(self, axes: [bool; 3]) -> Self {
        let mut a = self;
        if axes[0] {
            a = match a {
                Self::Left => Self::Right,
                Self::Right => Self::Left,
                Self::TopLeft => Self::TopRight,
                Self::TopRight => Self::TopLeft,
                other => other,
            };
        }
        if axes[1] {
            a = match a {
                Self::Top => Self::Bottom,
                Self::Bottom => Self::Top,
                other => other,
            };
        }
        if axes[2] {
            a = match a {
                Self::Front => Self::Back,
                Self::Back => Self::Front,
                other => other,
            };
        }
        a
    }

    fn point_in_aabb(self, bmin: Vec3, bmax: Vec3) -> Vec3 {
        let c = (bmin + bmax) * 0.5;
        match self {
            Self::Center => c,
            Self::Top => Vec3::new(c.x, bmax.y, c.z),
            Self::Bottom => Vec3::new(c.x, bmin.y, c.z),
            Self::Front => Vec3::new(c.x, c.y, bmax.z),
            Self::Back => Vec3::new(c.x, c.y, bmin.z),
            Self::Left => Vec3::new(bmax.x, c.y, c.z),
            Self::Right => Vec3::new(bmin.x, c.y, c.z),
            Self::TopLeft => Vec3::new(bmax.x, bmax.y, c.z),
            Self::TopRight => Vec3::new(bmin.x, bmax.y, c.z),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PartAttachSpec {
    #[serde(alias = "surface")]
    Surface {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(default)]
        azimuth_deg: f32,
        #[serde(default)]
        elevation_deg: f32,
        #[serde(default)]
        offset: f32,
        #[serde(default = "default_true")]
        align_normal: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align_axis: Option<String>,
    },
    #[serde(alias = "socket")]
    Socket {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(default)]
        anchor: AttachAnchor,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        socket_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        norm_pos: Option<[f32; 3]>,
        #[serde(default)]
        offset: [f32; 3],
    },
    #[serde(alias = "conform_surface", alias = "conform")]
    ConformSurface {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        #[serde(default = "default_conform_offset")]
        surface_offset: f32,
        #[serde(default = "default_conform_dir")]
        direction: [f32; 3],
        #[serde(default = "default_one")]
        blend: f32,
    },
}

impl PartAttachSpec {
    pub fn target_name(&self) -> Option<&str> {
        match self {
            Self::Surface { target, .. }
            | Self::Socket { target, .. }
            | Self::ConformSurface { target, .. } => target.as_deref(),
        }
    }

    pub fn mirrored(
        &self,
        axes: [bool; 3],
        mirrored_names: &HashSet<String>,
        bone_names: &HashSet<String>,
    ) -> Self {
        let remap_target = |t: &Option<String>| -> Option<String> {
            t.as_ref().map(|tn| {
                let cand = derive_mirrored_name(tn, axes);
                if mirrored_names.contains(&cand) || bone_names.contains(&cand) {
                    cand
                } else {
                    tn.clone()
                }
            })
        };
        match self {
            Self::Surface {
                target,
                azimuth_deg,
                elevation_deg,
                offset,
                align_normal,
                align_axis,
            } => {
                let mut az = *azimuth_deg;
                let mut el = *elevation_deg;
                if axes[0] {
                    az = -az;
                }
                if axes[1] {
                    el = -el;
                }
                if axes[2] {
                    az = 180.0 - az;
                }
                Self::Surface {
                    target: remap_target(target),
                    azimuth_deg: az,
                    elevation_deg: el,
                    offset: *offset,
                    align_normal: *align_normal,
                    align_axis: align_axis.clone(),
                }
            }
            Self::Socket {
                target,
                anchor,
                socket_name,
                norm_pos,
                offset,
            } => {
                let mut np = *norm_pos;
                if let Some(ref mut arr) = np {
                    if axes[0] {
                        arr[0] = 1.0 - arr[0];
                    }
                    if axes[1] {
                        arr[1] = 1.0 - arr[1];
                    }
                    if axes[2] {
                        arr[2] = 1.0 - arr[2];
                    }
                }
                let mut off = *offset;
                if axes[0] {
                    off[0] = -off[0];
                }
                if axes[1] {
                    off[1] = -off[1];
                }
                if axes[2] {
                    off[2] = -off[2];
                }
                let mirrored_sname = socket_name.as_ref().map(|s| {
                    if axes[0] {
                        if let Some(stem) = s.strip_suffix("Left") {
                            format!("{stem}Right")
                        } else if let Some(stem) = s.strip_suffix("Right") {
                            format!("{stem}Left")
                        } else {
                            s.clone()
                        }
                    } else {
                        s.clone()
                    }
                });
                Self::Socket {
                    target: remap_target(target),
                    anchor: anchor.mirror_axes(axes),
                    socket_name: mirrored_sname,
                    norm_pos: np,
                    offset: off,
                }
            }
            Self::ConformSurface {
                target,
                surface_offset,
                direction,
                blend,
            } => {
                let mut dir = *direction;
                if axes[0] {
                    dir[0] = -dir[0];
                }
                if axes[1] {
                    dir[1] = -dir[1];
                }
                if axes[2] {
                    dir[2] = -dir[2];
                }
                Self::ConformSurface {
                    target: remap_target(target),
                    surface_offset: *surface_offset,
                    direction: dir,
                    blend: *blend,
                }
            }
        }
    }
}

fn ray_triangle_bary(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
) -> Option<(f32, f32, f32)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-7 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = origin - v0;
    let u = s.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t > 0.0 {
        Some((t, u, v))
    } else {
        None
    }
}

fn local_part_bounds(raw: &RawMesh3D, geom_pivot: Vec3) -> (Vec3, Vec3) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in &raw.positions {
        let lp = Vec3::from_array(p) - geom_pivot;
        bmin = bmin.min(lp);
        bmax = bmax.max(lp);
    }
    if !bmin.x.is_finite() {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (bmin, bmax)
    }
}

fn world_part_bounds(raw: &RawMesh3D, geom_pivot: Vec3, world_mat: Mat4) -> (Vec3, Vec3) {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for &p in &raw.positions {
        let wp = world_mat.transform_point3(Vec3::from_array(p) - geom_pivot);
        bmin = bmin.min(wp);
        bmax = bmax.max(wp);
    }
    if !bmin.x.is_finite() {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (bmin, bmax)
    }
}

fn raycast_part_surface(
    raw: &RawMesh3D,
    geom_pivot: Vec3,
    world_mat: Mat4,
    azimuth_deg: f32,
    elevation_deg: f32,
) -> (Vec3, Vec3) {
    let az = azimuth_deg.to_radians();
    let el = elevation_deg.to_radians();
    let dir = Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize();
    let (bmin, bmax) = world_part_bounds(raw, geom_pivot, world_mat);
    let center = (bmin + bmax) * 0.5;
    let radius = (bmax - bmin).length() * 0.65 + 0.5;
    let origin = center + dir * (radius * 2.0);
    let ray_dir = -dir;
    let nrm_mat = world_mat.inverse().transpose();
    let n = raw.positions.len();

    let world_verts: Vec<Vec3> = raw
        .positions
        .iter()
        .map(|&p| world_mat.transform_point3(Vec3::from_array(p) - geom_pivot))
        .collect();
    let world_nrms: Vec<Vec3> = if raw.normals.len() == n {
        raw.normals
            .iter()
            .map(|&nr| nrm_mat.transform_vector3(Vec3::from_array(nr)).normalize_or_zero())
            .collect()
    } else {
        vec![Vec3::ZERO; n]
    };

    let mut best_t = f32::INFINITY;
    let mut best_hit = None;
    for tri in raw.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= n || ib >= n || ic >= n {
            continue;
        }
        let (pa, pb, pc) = (world_verts[ia], world_verts[ib], world_verts[ic]);
        if let Some((t, u, v)) = ray_triangle_bary(origin, ray_dir, pa, pb, pc)
            && t < best_t
        {
            let w = 1.0 - u - v;
            let pos = pa * w + pb * u + pc * v;
            let interp_n =
                (world_nrms[ia] * w + world_nrms[ib] * u + world_nrms[ic] * v).normalize_or_zero();
            let face_n = (pb - pa).cross(pc - pa).normalize_or_zero();
            let mut nrm = if interp_n.length_squared() > 0.25 {
                interp_n
            } else {
                face_n
            };
            if nrm.dot(dir) < 0.0 {
                nrm = -nrm;
            }
            if nrm.length_squared() < 0.25 {
                nrm = dir;
            }
            best_t = t;
            best_hit = Some((pos, nrm.normalize()));
        }
    }

    if let Some(hit) = best_hit {
        return hit;
    }

    let mut best_proj = f32::NEG_INFINITY;
    let mut best_p = center;
    let mut best_n = dir;
    for (i, &wp) in world_verts.iter().enumerate() {
        let proj = (wp - center).dot(dir);
        if proj > best_proj {
            best_proj = proj;
            best_p = wp;
            if world_nrms[i].length_squared() > 0.25 {
                best_n = world_nrms[i];
            }
        }
    }
    (best_p, best_n)
}

fn resolve_align_rotation(
    geometry: &PartGeometrySpec,
    align_axis: Option<&str>,
    hit_normal: Vec3,
    tweak_deg: [f32; 3],
) -> Quat {
    let n = hit_normal.normalize_or_zero();
    if n.length_squared() < 0.25 {
        return rot_from_deg(tweak_deg);
    }
    let axis_str = align_axis
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| match geometry {
            PartGeometrySpec::Extrude { .. }
            | PartGeometrySpec::EyePair { .. }
            | PartGeometrySpec::StylizedMuzzle { .. }
            | PartGeometrySpec::PanelFrame { .. }
            | PartGeometrySpec::OpticLens { .. } => String::from("z"),
            _ => String::from("y"),
        });

    let base_q = match axis_str.as_str() {
        "z" | "+z" => {
            let up = if n.y.abs() < 0.98 { Vec3::Y } else { Vec3::Z };
            let right = up.cross(n).normalize_or_zero();
            let ortho_up = n.cross(right).normalize_or_zero();
            Quat::from_mat3(&glam::Mat3::from_cols(right, ortho_up, n))
        }
        "-z" => {
            let neg_n = -n;
            let up = if neg_n.y.abs() < 0.98 { Vec3::Y } else { Vec3::Z };
            let right = up.cross(neg_n).normalize_or_zero();
            let ortho_up = neg_n.cross(right).normalize_or_zero();
            Quat::from_mat3(&glam::Mat3::from_cols(right, ortho_up, neg_n))
        }
        "-y" => Quat::from_rotation_arc(Vec3::NEG_Y, n),
        _ => Quat::from_rotation_arc(Vec3::Y, n),
    };
    (base_q * rot_from_deg(tweak_deg)).normalize()
}

fn topological_part_order(
    parts: &[ModelPartSpec],
    part_idx_map: &HashMap<String, usize>,
) -> Vec<usize> {
    let n = parts.len();
    let mut indeg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, part) in parts.iter().enumerate() {
        let mut deps: Vec<usize> = Vec::new();
        if let Some(ref pname) = part.parent
            && let Some(&pi) = part_idx_map.get(pname)
            && pi != i
        {
            deps.push(pi);
        }
        if let Some(ref att) = part.attach
            && let Some(tname) = att.target_name()
            && let Some(&ti) = part_idx_map.get(tname)
            && ti != i
            && !deps.contains(&ti)
        {
            deps.push(ti);
        }
        indeg[i] = deps.len();
        for d in deps {
            adj[d].push(i);
        }
    }
    let mut q: VecDeque<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(u) = q.pop_front() {
        order.push(u);
        for &v in &adj[u] {
            indeg[v] -= 1;
            if indeg[v] == 0 {
                q.push_back(v);
            }
        }
    }
    if order.len() < n {
        for i in 0..n {
            if !order.contains(&i) {
                order.push(i);
            }
        }
    }
    order
}

pub(crate) fn resolve_part_transforms(
    expanded: &[(ModelPartSpec, RawMesh3D)],
    skeleton: &[BoneSpec],
    world_coords: bool,
) -> (Vec<Mat4>, Vec<[f32; 3]>, bool) {
    let n = expanded.len();
    let specs: Vec<ModelPartSpec> = expanded.iter().map(|(p, _)| p.clone()).collect();
    let part_idx_map: HashMap<String, usize> = specs
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.clone(), i))
        .collect();
    let bone_head_map: HashMap<String, Vec3> = skeleton
        .iter()
        .map(|b| (b.name.clone(), Vec3::from_array(b.head)))
        .collect();

    let order = topological_part_order(&specs, &part_idx_map);
    let mut world_mats = vec![Mat4::IDENTITY; n];
    let mut geom_pivots = vec![[0.0_f32; 3]; n];
    let any_attach = specs.iter().any(|p| p.attach.is_some());

    for idx in order {
        let (part, _) = &expanded[idx];
        let parent_world = if let Some(ref pname) = part.parent {
            if let Some(&pi) = part_idx_map.get(pname)
                && pi != idx
            {
                world_mats[pi]
            } else if let Some(&bh) = bone_head_map.get(pname) {
                Mat4::from_translation(bh)
            } else {
                Mat4::IDENTITY
            }
        } else {
            Mat4::IDENTITY
        };

        if let Some(ref att) = part.attach {
            let target_name = att.target_name().or(part.parent.as_deref());
            let target_idx = target_name.and_then(|tn| part_idx_map.get(tn).copied());
            let (world_anchor, world_rot) = match att {
                PartAttachSpec::Surface {
                    azimuth_deg,
                    elevation_deg,
                    offset,
                    align_normal,
                    align_axis,
                    ..
                } => {
                    if let Some(ti) = target_idx
                        && ti != idx
                    {
                        let (hit_pos, hit_nrm) = raycast_part_surface(
                            &expanded[ti].1,
                            Vec3::from_array(geom_pivots[ti]),
                            world_mats[ti],
                            *azimuth_deg,
                            *elevation_deg,
                        );
                        let anchor = hit_pos + hit_nrm * *offset + Vec3::from_array(part.position);
                        let rot = if *align_normal {
                            resolve_align_rotation(
                                &part.geometry,
                                align_axis.as_deref(),
                                hit_nrm,
                                part.rotation_deg,
                            )
                        } else {
                            rot_from_deg(part.rotation_deg)
                        };
                        (anchor, rot)
                    } else {
                        (
                            Vec3::from_array(part.position),
                            rot_from_deg(part.rotation_deg),
                        )
                    }
                }
                PartAttachSpec::Socket {
                    anchor,
                    socket_name,
                    norm_pos,
                    offset,
                    ..
                } => {
                    if let Some(ti) = target_idx
                        && ti != idx
                    {
                        let (lmin, lmax) = local_part_bounds(
                            &expanded[ti].1,
                            Vec3::from_array(geom_pivots[ti]),
                        );
                        let named_pos = socket_name.as_deref().and_then(|sname| {
                            crate::part_build::humanoid_metrics_from_geometry(&expanded[ti].0.geometry)
                                .and_then(|m| {
                                    crate::humanoid::humanoid_named_sockets(&m)
                                        .get(sname)
                                        .copied()
                                        .map(|p| Vec3::from_array(p) - Vec3::from_array(geom_pivots[ti]))
                                })
                        });
                        let local_base = if let Some(sp) = named_pos {
                            sp
                        } else if let Some(np) = norm_pos {
                            lmin + (lmax - lmin) * Vec3::from_array(*np)
                        } else {
                            anchor.point_in_aabb(lmin, lmax)
                        };
                        let (_, target_rot, _) = world_mats[ti].to_scale_rotation_translation();
                        let world_base = world_mats[ti].transform_point3(local_base);
                        let world_pos = world_base
                            + target_rot * Vec3::from_array(*offset)
                            + Vec3::from_array(part.position);
                        (world_pos, rot_from_deg(part.rotation_deg))
                    } else {
                        (
                            Vec3::from_array(part.position) + Vec3::from_array(*offset),
                            rot_from_deg(part.rotation_deg),
                        )
                    }
                }
                PartAttachSpec::ConformSurface { .. } => {
                    if let Some(ti) = target_idx
                        && ti != idx
                        && Vec3::from_array(part.position).length_squared() <= 1e-8
                    {
                        let (_, t_rot, t_pos) = world_mats[ti].to_scale_rotation_translation();
                        (t_pos, t_rot * rot_from_deg(part.rotation_deg))
                    } else if world_coords {
                        let wo = if Vec3::from_array(part.pivot).length_squared() > 1e-8 {
                            Vec3::from_array(part.pivot)
                        } else {
                            Vec3::from_array(part.position)
                        };
                        (wo, rot_from_deg(part.rotation_deg))
                    } else {
                        let local_origin = Vec3::from_array(part.position) + Vec3::from_array(part.pivot);
                        let local_mat = Mat4::from_scale_rotation_translation(
                            Vec3::from_array(part.scale),
                            rot_from_deg(part.rotation_deg),
                            local_origin,
                        );
                        let wm = parent_world * local_mat;
                        let (_, r, t) = wm.to_scale_rotation_translation();
                        (t, r)
                    }
                }
            };
            geom_pivots[idx] = if matches!(att, PartAttachSpec::ConformSurface { .. })
                && world_coords
                && !(target_idx.is_some_and(|ti| ti != idx)
                    && Vec3::from_array(part.position).length_squared() <= 1e-8)
            {
                let wo = if Vec3::from_array(part.pivot).length_squared() > 1e-8 {
                    Vec3::from_array(part.pivot)
                } else {
                    Vec3::from_array(part.position)
                };
                let safe_scale = Vec3::new(
                    if part.scale[0].abs() > 1e-5 { part.scale[0] } else { 1.0 },
                    if part.scale[1].abs() > 1e-5 { part.scale[1] } else { 1.0 },
                    if part.scale[2].abs() > 1e-5 { part.scale[2] } else { 1.0 },
                );
                ((wo - Vec3::from_array(part.position)) / safe_scale).to_array()
            } else {
                part.pivot
            };
            world_mats[idx] = Mat4::from_scale_rotation_translation(
                Vec3::from_array(part.scale),
                world_rot,
                world_anchor,
            );
        } else if world_coords {
            let wo = if Vec3::from_array(part.pivot).length_squared() > 1e-8 {
                Vec3::from_array(part.pivot)
            } else {
                Vec3::from_array(part.position)
            };
            let safe_scale = Vec3::new(
                if part.scale[0].abs() > 1e-5 { part.scale[0] } else { 1.0 },
                if part.scale[1].abs() > 1e-5 { part.scale[1] } else { 1.0 },
                if part.scale[2].abs() > 1e-5 { part.scale[2] } else { 1.0 },
            );
            geom_pivots[idx] = ((wo - Vec3::from_array(part.position)) / safe_scale).to_array();
            world_mats[idx] = Mat4::from_scale_rotation_translation(
                Vec3::from_array(part.scale),
                rot_from_deg(part.rotation_deg),
                wo,
            );
        } else {
            let local_origin = Vec3::from_array(part.position) + Vec3::from_array(part.pivot);
            geom_pivots[idx] = part.pivot;
            let local_mat = Mat4::from_scale_rotation_translation(
                Vec3::from_array(part.scale),
                rot_from_deg(part.rotation_deg),
                local_origin,
            );
            world_mats[idx] = parent_world * local_mat;
        }
    }

    (world_mats, geom_pivots, world_coords || any_attach)
}

pub(crate) fn apply_conform_surface_attachments(
    expanded: &mut [(ModelPartSpec, RawMesh3D)],
    world_mats: &[Mat4],
    geom_pivots: &[[f32; 3]],
) {
    let n = expanded.len();
    let part_idx_map: HashMap<String, usize> = expanded
        .iter()
        .enumerate()
        .map(|(i, (p, _))| (p.name.clone(), i))
        .collect();
    let order = topological_part_order(
        &expanded.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
        &part_idx_map,
    );

    for idx in order {
        let Some(PartAttachSpec::ConformSurface {
            target,
            surface_offset,
            direction,
            blend,
        }) = expanded[idx].0.attach.clone()
        else {
            continue;
        };
        let target_name = target.as_deref().or(expanded[idx].0.parent.as_deref());
        let Some(ti) = target_name.and_then(|tn| part_idx_map.get(tn).copied()) else {
            continue;
        };
        if ti == idx || expanded[idx].1.positions.is_empty() || expanded[ti].1.indices.len() < 3 {
            continue;
        }

        let ray_dir = {
            let d = Vec3::from_array(direction).normalize_or_zero();
            if d.length_squared() > 0.25 { d } else { Vec3::NEG_Z }
        };
        let out_dir = -ray_dir;
        let bl = blend.clamp(0.0, 1.0);

        let twm = world_mats[ti];
        let tpiv = Vec3::from_array(geom_pivots[ti]);
        let t_pos = &expanded[ti].1.positions;
        let mut t_tris: Vec<[Vec3; 3]> = Vec::with_capacity(expanded[ti].1.indices.len() / 3);
        let mut t_min = Vec3::splat(f32::INFINITY);
        let mut t_max = Vec3::splat(f32::NEG_INFINITY);
        for tri in expanded[ti].1.indices.chunks_exact(3) {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a < t_pos.len() && b < t_pos.len() && c < t_pos.len() {
                let va = twm.transform_point3(Vec3::from_array(t_pos[a]) - tpiv);
                let vb = twm.transform_point3(Vec3::from_array(t_pos[b]) - tpiv);
                let vc = twm.transform_point3(Vec3::from_array(t_pos[c]) - tpiv);
                t_min = t_min.min(va).min(vb).min(vc);
                t_max = t_max.max(va).max(vb).max(vc);
                t_tris.push([va, vb, vc]);
            }
        }
        if t_tris.is_empty() {
            continue;
        }
        let diag = (t_max - t_min).length().max(0.2);
        let probe_dist = diag * 2.0;
        let t_center = (t_min + t_max) * 0.5;

        let wm = world_mats[idx];
        let piv = Vec3::from_array(geom_pivots[idx]);
        let wm_inv = wm.inverse();

        let world_verts: Vec<Vec3> = expanded[idx]
            .1
            .positions
            .iter()
            .map(|&p| wm.transform_point3(Vec3::from_array(p) - piv))
            .collect();

        let mut min_s = f32::INFINITY;
        for &wv in &world_verts {
            min_s = min_s.min(wv.dot(out_dir));
        }

        let mut hits: Vec<Option<(Vec3, f32)>> = vec![None; world_verts.len()];
        for (vi, &wv) in world_verts.iter().enumerate() {
            let lateral = wv - out_dir * wv.dot(out_dir);
            let origin = lateral + out_dir * (t_center.dot(out_dir) + probe_dist);
            let mut best_t = f32::INFINITY;
            for &[v0, v1, v2] in &t_tris {
                if let Some((t, _, _)) = ray_triangle_bary(origin, ray_dir, v0, v1, v2)
                    && t > 0.0
                    && t < best_t
                {
                    best_t = t;
                }
            }
            if best_t.is_finite() {
                let hit_p = origin + ray_dir * best_t;
                hits[vi] = Some((lateral, hit_p.dot(out_dir)));
            }
        }

        let valid_hits: Vec<(Vec3, f32)> = hits.iter().filter_map(|&h| h).collect();
        if valid_hits.is_empty() {
            continue;
        }

        for (vi, &wv) in world_verts.iter().enumerate() {
            let target_s = if let Some((_, s)) = hits[vi] {
                s
            } else {
                let lateral = wv - out_dir * wv.dot(out_dir);
                valid_hits
                    .iter()
                    .min_by(|a, b| {
                        a.0.distance_squared(lateral)
                            .total_cmp(&b.0.distance_squared(lateral))
                    })
                    .map(|h| h.1)
                    .unwrap_or(min_s)
            };
            let local_relief = wv.dot(out_dir) - min_s;
            let desired_s = target_s + surface_offset + local_relief;
            let cur_s = wv.dot(out_dir);
            let new_wv = wv + out_dir * ((desired_s - cur_s) * bl);
            let new_local = wm_inv.transform_point3(new_wv) + piv;
            expanded[idx].1.positions[vi] = new_local.to_array();
        }
        crate::decimate::recompute_normals(&mut expanded[idx].1);
        let _ = n;
    }
}

pub(crate) fn mirror_attach_if_needed(
    part: &mut ModelPartSpec,
    axes: [bool; 3],
    mirrored_names: &HashSet<String>,
    bone_names: &HashSet<String>,
) {
    if let Some(ref att) = part.attach {
        part.attach = Some(att.mirrored(axes, mirrored_names, bone_names));
    }
}
