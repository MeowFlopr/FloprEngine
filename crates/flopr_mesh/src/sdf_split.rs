//! Exact sub-voxel multi-material splitting and vertex paint sampling for SDF meshes.

use crate::sdf3d::Sdf3DNode;
use crate::sdf_eval::{SdfEvalContext, eval_sdf, eval_sdf_sample, sdf_normal};
use crate::surface_nets::RawMesh3D;
use glam::Vec3;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct SdfSubPrimitive {
    pub material_index: u16,
    pub mesh: RawMesh3D,
    pub vertex_colors: Vec<[f32; 4]>,
}

struct SplitVert {
    pos: Vec3,
    nrm: Vec3,
    paint: [f32; 3],
    mat_id: u16,
}

fn project_to_surface(node: &Sdf3DNode, mut p: Vec3) -> Vec3 {
    for _ in 0..2 {
        let d = eval_sdf(node, p);
        if d.abs() < 1e-5 {
            break;
        }
        let g = sdf_normal(node, p);
        p -= g * d.clamp(-0.04, 0.04);
    }
    p
}

pub fn split_sdf_mesh_by_material(
    raw: &RawMesh3D,
    node: &Sdf3DNode,
    ctx: &SdfEvalContext,
) -> Vec<SdfSubPrimitive> {
    let n = raw.positions.len();
    if n == 0 || raw.indices.len() < 3 {
        return Vec::new();
    }

    if !ctx.has_materials {
        let colors = if ctx.has_paint {
            raw.positions
                .iter()
                .map(|&p| {
                    let s = eval_sdf_sample(
                        node,
                        Vec3::from_array(p),
                        ctx,
                        0,
                        [1.0, 1.0, 1.0],
                        false,
                    );
                    [s.paint_linear[0], s.paint_linear[1], s.paint_linear[2], 1.0]
                })
                .collect()
        } else {
            vec![[1.0, 1.0, 1.0, 1.0]; n]
        };
        return vec![SdfSubPrimitive {
            material_index: 0,
            mesh: raw.clone(),
            vertex_colors: colors,
        }];
    }

    let mut verts = Vec::with_capacity(n + 256);
    for i in 0..n {
        let p = Vec3::from_array(raw.positions[i]);
        let nrm = raw
            .normals
            .get(i)
            .copied()
            .map(Vec3::from_array)
            .unwrap_or(Vec3::Y)
            .normalize_or_zero();
        let s = eval_sdf_sample(node, p, ctx, 0, [1.0, 1.0, 1.0], false);
        verts.push(SplitVert {
            pos: p,
            nrm: if nrm.length_squared() > 0.25 { nrm } else { Vec3::Y },
            paint: s.paint_linear,
            mat_id: s.mat_id,
        });
    }

    let mut edge_cache: HashMap<(usize, usize), usize> = HashMap::new();
    let mut get_split_vert = |u: usize, v: usize, verts: &mut Vec<SplitVert>| -> usize {
        let key = (u.min(v), u.max(v));
        if let Some(&existing) = edge_cache.get(&key) {
            return existing;
        }
        let pa = verts[u].pos;
        let pb = verts[v].pos;
        let na = verts[u].nrm;
        let nb = verts[v].nrm;
        let mat_a = verts[u].mat_id;
        let mat_b = verts[v].mat_id;

        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        for _ in 0..7 {
            let mid = 0.5 * (lo + hi);
            let pm = pa.lerp(pb, mid);
            let sm = eval_sdf_sample(node, pm, ctx, 0, [1.0, 1.0, 1.0], false);
            if sm.mat_id == mat_a {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let t = 0.5 * (lo + hi);
        let p_mid = project_to_surface(node, pa.lerp(pb, t));
        let sm = eval_sdf_sample(node, p_mid, ctx, 0, [1.0, 1.0, 1.0], false);
        let n_interp = na.lerp(nb, t).normalize_or_zero();
        let n_final = if n_interp.length_squared() > 0.25 {
            n_interp
        } else {
            sdf_normal(node, p_mid)
        };
        let vid = verts.len();
        verts.push(SplitVert {
            pos: p_mid,
            nrm: n_final,
            paint: sm.paint_linear,
            mat_id: if sm.mat_id == mat_a || sm.mat_id == mat_b {
                sm.mat_id
            } else {
                mat_a
            },
        });
        edge_cache.insert(key, vid);
        vid
    };

    let mut buckets: HashMap<u16, Vec<[usize; 3]>> = HashMap::new();
    for tri in raw.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= n || b >= n || c >= n || a == b || b == c || a == c {
            continue;
        }
        let ma = verts[a].mat_id;
        let mb = verts[b].mat_id;
        let mc = verts[c].mat_id;
        if ma == mb && mb == mc {
            buckets.entry(ma).or_default().push([a, b, c]);
            continue;
        }
        if ma == mb || mb == mc || ma == mc {
            let (v0, v1, v2) = if mb == mc {
                (a, b, c)
            } else if ma == mc {
                (b, c, a)
            } else {
                (c, a, b)
            };
            let m_lone = verts[v0].mat_id;
            let m_pair = verts[v1].mat_id;
            let s01 = get_split_vert(v0, v1, &mut verts);
            let s02 = get_split_vert(v0, v2, &mut verts);
            buckets.entry(m_lone).or_default().push([v0, s01, s02]);
            let pair_tris = buckets.entry(m_pair).or_default();
            pair_tris.push([s01, v1, v2]);
            pair_tris.push([s01, v2, s02]);
        } else {
            let s01 = get_split_vert(a, b, &mut verts);
            let s12 = get_split_vert(b, c, &mut verts);
            let s20 = get_split_vert(c, a, &mut verts);
            let center_p =
                project_to_surface(node, (verts[a].pos + verts[b].pos + verts[c].pos) / 3.0);
            let sc = eval_sdf_sample(node, center_p, ctx, 0, [1.0, 1.0, 1.0], false);
            let center_n = (verts[a].nrm + verts[b].nrm + verts[c].nrm).normalize_or_zero();
            let vc = verts.len();
            verts.push(SplitVert {
                pos: center_p,
                nrm: if center_n.length_squared() > 0.25 {
                    center_n
                } else {
                    sdf_normal(node, center_p)
                },
                paint: sc.paint_linear,
                mat_id: sc.mat_id,
            });
            buckets.entry(ma).or_default().extend([[a, s01, vc], [a, vc, s20]]);
            buckets.entry(mb).or_default().extend([[b, s12, vc], [b, vc, s01]]);
            buckets.entry(mc).or_default().extend([[c, s20, vc], [c, vc, s12]]);
        }
    }

    let mut mat_keys: Vec<u16> = buckets.keys().copied().collect();
    mat_keys.sort_unstable();
    let mut out = Vec::with_capacity(mat_keys.len());

    for mat_idx in mat_keys {
        let Some(tris) = buckets.get(&mat_idx) else {
            continue;
        };
        if tris.is_empty() {
            continue;
        }
        let mut remap: HashMap<usize, u32> = HashMap::new();
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut vertex_colors = Vec::new();
        let mut indices = Vec::with_capacity(tris.len() * 3);

        for &[a, b, c] in tris {
            if a == b || b == c || a == c {
                continue;
            }
            for &vi in &[a, b, c] {
                let mapped = *remap.entry(vi).or_insert_with(|| {
                    let nid = positions.len() as u32;
                    let v = &verts[vi];
                    positions.push(v.pos.to_array());
                    normals.push(v.nrm.to_array());
                    vertex_colors.push([v.paint[0], v.paint[1], v.paint[2], 1.0]);
                    nid
                });
                indices.push(mapped);
            }
        }
        if !indices.is_empty() {
            out.push(SdfSubPrimitive {
                material_index: mat_idx,
                mesh: RawMesh3D {
                    positions,
                    normals,
                    indices,
                },
                vertex_colors,
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdf_eval::SdfEvalContext;
    use crate::surface_nets::{extract_surface_nets, signed_volume};

    #[test]
    fn multi_material_sdf_splits_cleanly_without_losing_volume_or_creating_cracks() {
        let tree = Sdf3DNode::SmoothUnion {
            k: 0.05,
            children: vec![
                Sdf3DNode::Material {
                    material: String::from("skin"),
                    child: Box::new(Sdf3DNode::Sphere {
                        center: [0.0, 0.0, 0.0],
                        radius: 0.4,
                    }),
                },
                Sdf3DNode::Material {
                    material: String::from("hair"),
                    child: Box::new(Sdf3DNode::Sphere {
                        center: [0.0, 0.25, -0.1],
                        radius: 0.35,
                    }),
                },
            ],
        };
        let raw = extract_surface_nets(&tree, 28);
        let (ctx, mats) = SdfEvalContext::build(&tree, "skin", None);
        assert_eq!(mats, vec!["skin", "hair"]);
        let subs = split_sdf_mesh_by_material(&raw, &tree, &ctx);
        assert_eq!(subs.len(), 2);
        let total_tris: usize = subs.iter().map(|s| s.mesh.indices.len() / 3).sum();
        assert!(total_tris >= raw.indices.len() / 3);
        let mut combined = RawMesh3D::default();
        for s in &subs {
            let base = combined.positions.len() as u32;
            combined.positions.extend_from_slice(&s.mesh.positions);
            combined.normals.extend_from_slice(&s.mesh.normals);
            combined.indices.extend(s.mesh.indices.iter().map(|&i| base + i));
        }
        assert!(signed_volume(&combined) > 0.2);
        let mut edge_counts: HashMap<(i64, i64, i64, i64, i64, i64), u32> = HashMap::new();
        let q = |p: [f32; 3]| ((p[0] * 10000.0).round() as i64, (p[1] * 10000.0).round() as i64, (p[2] * 10000.0).round() as i64);
        for t in combined.indices.chunks_exact(3) {
            let p = [q(combined.positions[t[0] as usize]), q(combined.positions[t[1] as usize]), q(combined.positions[t[2] as usize])];
            for &(u, v) in &[(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
                let k = if u <= v { (u.0, u.1, u.2, v.0, v.1, v.2) } else { (v.0, v.1, v.2, u.0, u.1, u.2) };
                *edge_counts.entry(k).or_insert(0) += 1;
            }
        }
        let boundary = edge_counts.values().filter(|&&c| c == 1).count();
        assert_eq!(boundary, 0, "multi-material split introduced cracks");
    }

    #[test]
    fn multimat_and_paint_sdf_compile_to_multiprimitive_glb() {
        use crate::spec::{MeshMaterialSpec, Model3DSpec, ModelPartSpec, PartGeometrySpec};
        use crate::compile_spec;
        use std::collections::BTreeMap;

        let mut materials = BTreeMap::new();
        materials.insert(
            String::from("skin"),
            MeshMaterialSpec {
                color: String::from("#f2c8a2"),
                roughness: 0.65,
                ..Default::default()
            },
        );
        materials.insert(
            String::from("hat"),
            MeshMaterialSpec {
                color: String::from("#c93434"),
                roughness: 0.72,
                ..Default::default()
            },
        );
        let head = Sdf3DNode::PaintZone {
            base: Box::new(Sdf3DNode::MaterialZone {
                base: Box::new(Sdf3DNode::Sphere {
                    center: [0.0, 0.0, 0.0],
                    radius: 0.35,
                }),
                zone: Box::new(Sdf3DNode::Box {
                    center: [0.0, 0.25, 0.0],
                    half_extents: [0.4, 0.2, 0.4],
                    rotate_deg: [0.0, 0.0, 0.0],
                }),
                material: String::from("hat"),
            }),
            zone: Box::new(Sdf3DNode::Sphere {
                center: [0.15, 0.0, 0.3],
                radius: 0.14,
            }),
            color: String::from("#f08080"),
            blend: 0.0,
        };
        let spec = Model3DSpec {
            name: String::from("MultiMatHead"),
            resolution: 24,
            materials,
            parts: vec![ModelPartSpec {
                name: String::from("head"),
                material: String::from("skin"),
                geometry: PartGeometrySpec::Sdf(head),
                ..Default::default()
            }],
            ..Default::default()
        };
        let compiled = compile_spec(&spec).expect("compile multi-mat SDF");
        let parsed = flopr_core::parse_gltf_bytes(&compiled.glb_bytes, None).expect("parse glb");
        assert_eq!(parsed.meshes.len(), 1);
        assert_eq!(parsed.meshes[0].primitives.len(), 2, "must emit 2 primitives for skin & hat");
        let has_red_cheek = parsed.meshes[0]
            .primitives
            .iter()
            .flat_map(|p| p.mesh.vertices.iter())
            .any(|v| v.color[0] > v.color[2] + 0.15);
        assert!(has_red_cheek, "PaintZone tint must survive contact AO");
    }
}
