use crate::branch_loft::{BranchNodeSpec, build_branch_loft};
use crate::builders::{
    build_extrude, build_extrude_poly, build_lathe_poly, build_loft_poly, build_subdiv_box_poly,
};
use crate::decimate::{smooth_mesh_taubin, smooth_mesh_taubin_preserving};
use crate::garment::build_garment_poly;
use crate::hard_surface::{
    build_bevel_box_poly, build_bevel_cylinder_poly, build_optic_lens_poly, build_panel_frame_poly,
};
use crate::humanoid::{HumanoidMetrics, HumanoidParams, build_humanoid_poly};
use crate::round_mesh;
use crate::sdf3d;
use crate::sdf_eval::SdfEvalContext;
use crate::spec::{Model3DSpec, ModelPartSpec, PartGeometrySpec};
use crate::subd::{
    MeshModifierSpec, PolyMesh3D, apply_mesh_modifiers, apply_poly_modifiers, apply_solidify_poly,
    build_subd_poly, poly_to_raw, subdivide_poly,
};
use crate::surface_nets::{RawMesh3D, extract_surface_nets};
use crate::{stylized, stylized_face};

pub(crate) fn humanoid_metrics_from_geometry(geom: &PartGeometrySpec) -> Option<HumanoidMetrics> {
    if let PartGeometrySpec::HumanoidBody {
        archetype,
        build,
        height,
        head_scale,
        shoulder_width,
        waist_width,
        hip_width,
        limb_thickness,
        arm_pose_deg,
        hand_style,
        foot_style,
        part_mode,
        subdivisions,
    } = geom
    {
        Some(HumanoidMetrics::from_params(&HumanoidParams {
            archetype: *archetype,
            build: *build,
            height: *height,
            head_scale: *head_scale,
            shoulder_width: *shoulder_width,
            waist_width: *waist_width,
            hip_width: *hip_width,
            limb_thickness: *limb_thickness,
            arm_pose_deg: *arm_pose_deg,
            hand_style: *hand_style,
            foot_style: *foot_style,
            part_mode: *part_mode,
            subdivisions: *subdivisions,
        }))
    } else {
        None
    }
}

#[derive(Clone, Default)]
pub(crate) struct PartExtraData {
    pub primary_mat: Option<String>,
    pub primary_raw: Option<RawMesh3D>,
    pub primary_colors: Option<Vec<[f32; 4]>>,
    pub extras: Vec<(String, RawMesh3D, Vec<[f32; 4]>)>,
    pub branch_weights: Option<Vec<[(usize, f32); 4]>>,
    pub branch_nodes: Option<Vec<BranchNodeSpec>>,
}

fn finalize_poly(mut poly: PolyMesh3D, modifiers: &[MeshModifierSpec]) -> RawMesh3D {
    if !modifiers.is_empty() {
        apply_poly_modifiers(&mut poly, modifiers);
    }
    let smooth = poly.crease_angle_deg.unwrap_or(180.0);
    poly_to_raw(&poly, smooth)
}

pub(crate) fn build_part_data(spec: &Model3DSpec, part: &ModelPartSpec) -> (RawMesh3D, PartExtraData) {
    if let PartGeometrySpec::BranchLoft {
        nodes,
        profile_sides,
        subdivisions,
    } = &part.geometry
    {
        let res = build_branch_loft(nodes, *profile_sides, *subdivisions);
        if part.modifiers.is_empty() {
            let bweights =
                (res.mesh.positions.len() == res.node_weights.len()).then_some(res.node_weights);
            return (
                res.mesh,
                PartExtraData {
                    branch_weights: bweights,
                    branch_nodes: Some(nodes.clone()),
                    ..Default::default()
                },
            );
        }
        return (finalize_poly(res.poly, &part.modifiers), PartExtraData::default());
    }
    (build_part_raw(spec, part), PartExtraData::default())
}

pub(crate) fn build_part_raw(spec: &Model3DSpec, part: &ModelPartSpec) -> RawMesh3D {
    match &part.geometry {
        PartGeometrySpec::Sdf(node) => {
            let sharp = sdf3d::has_sharp_features(node);
            let res = match part.resolution {
                Some(r) => r,
                None if sharp && spec.resolution <= 36 => spec.resolution.max(44),
                None => spec.resolution,
            };
            let (sdf_ctx, _) =
                SdfEvalContext::build(node, &part.material, spec.palette.as_deref());
            if part.modifiers.is_empty()
                && !sdf_ctx.has_materials
                && !sdf_ctx.has_paint
                && let Some(mesh) = round_mesh::build(node, res, None)
            {
                return mesh;
            }
            let mut m = extract_surface_nets(node, res);
            if spec.smooth_iterations > 0 {
                if sharp || sdf_ctx.has_materials {
                    smooth_mesh_taubin_preserving(
                        &mut m,
                        spec.smooth_iterations.min(3),
                        34.0,
                        &[],
                    );
                } else {
                    smooth_mesh_taubin(&mut m, spec.smooth_iterations, 0.45, -0.48);
                }
            }
            if !part.modifiers.is_empty() {
                apply_mesh_modifiers(&mut m, &part.modifiers);
            }
            m
        }
        PartGeometrySpec::BranchLoft {
            nodes,
            profile_sides,
            subdivisions,
        } => {
            let res = build_branch_loft(nodes, *profile_sides, *subdivisions);
            if part.modifiers.is_empty() {
                res.mesh
            } else {
                finalize_poly(res.poly, &part.modifiers)
            }
        }
        PartGeometrySpec::Extrude {
            polygon,
            depth,
            bevel,
            bevel_steps,
        } => {
            let has_subdiv = part
                .modifiers
                .iter()
                .any(|m| matches!(m, MeshModifierSpec::Subdivide { .. }));
            if has_subdiv {
                let poly = build_extrude_poly(polygon, *depth, *bevel, *bevel_steps);
                finalize_poly(poly, &part.modifiers)
            } else {
                let mut m = build_extrude(polygon, *depth, *bevel, *bevel_steps);
                if !part.modifiers.is_empty() {
                    apply_mesh_modifiers(&mut m, &part.modifiers);
                }
                m
            }
        }
        PartGeometrySpec::SectionLoft {
            sections,
            sides,
            subdivisions,
        } => {
            let poly = crate::section_loft::build_section_loft_poly(sections, *sides, *subdivisions);
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::Lathe {
            points,
            segments,
            cap_bottom,
            cap_top,
            arc_deg,
            scale_xz,
            thickness,
            subdivisions,
        } => {
            let mut poly = build_lathe_poly(
                points,
                *segments,
                *cap_bottom,
                *cap_top,
                *arc_deg,
                *scale_xz,
                0,
            );
            if thickness.abs() > 1e-5 {
                apply_solidify_poly(&mut poly, *thickness, 0.0);
            }
            if *subdivisions > 0 {
                subdivide_poly(&mut poly, *subdivisions);
            }
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::Loft {
            spine,
            radii,
            profile_sides,
            cap_ends,
            smooth_spine,
            profile,
            scale_xy,
            twist_deg,
            subdivisions,
        } => {
            let poly = build_loft_poly(
                spine,
                radii,
                *profile_sides,
                *cap_ends,
                *smooth_spine,
                profile,
                scale_xy,
                twist_deg,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::SubdivBox { size, subdivisions } => {
            let poly = build_subdiv_box_poly(*size, *subdivisions);
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::SubdMesh {
            vertices,
            faces,
            subdivisions,
            mirror_x,
            solidify,
            creases,
            smooth_angle_deg,
        } => {
            let poly = build_subd_poly(
                vertices,
                faces,
                *subdivisions,
                *mirror_x,
                *solidify,
                creases,
                *smooth_angle_deg,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::StylizedHead {
            width,
            height,
            depth,
            chin_taper,
            cheek_fullness,
            cheek_y,
            front_flatness,
            sides,
            rings,
            subdivisions,
        } => {
            let poly = stylized::build_stylized_head_poly(
                *width,
                *height,
                *depth,
                *chin_taper,
                *cheek_fullness,
                *cheek_y,
                *front_flatness,
                *sides,
                *rings,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::PleatedSkirt {
            height,
            waist_rx,
            waist_rz,
            hem_rx,
            hem_rz,
            pleats,
            pleat_depth,
            pleat_skew,
            thickness,
            rings,
            flare_curve,
            crease_angle_deg,
            subdivisions,
            pleat_style,
            waistband_height,
        } => {
            let poly = stylized::build_pleated_skirt_poly(
                *height,
                *waist_rx,
                *waist_rz,
                *hem_rx,
                *hem_rz,
                *pleats,
                *pleat_depth,
                *pleat_skew,
                *thickness,
                *rings,
                *flare_curve,
                *crease_angle_deg,
                *subdivisions,
                *pleat_style,
                *waistband_height,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::HairLock {
            spine,
            widths,
            thicknesses,
            camber,
            ridge,
            twist_deg,
            smooth,
            tip_sharp,
            crease_angle_deg,
            profile,
            subdivisions,
        } => {
            let poly = stylized::build_hair_lock_poly(
                spine,
                widths,
                thicknesses,
                *camber,
                *ridge,
                twist_deg,
                *smooth,
                *tip_sharp,
                *crease_angle_deg,
                *profile,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::HairLayer {
            skull_radii,
            azimuth_start_deg,
            azimuth_end_deg,
            strands,
            root_y_frac,
            length,
            length_jitter,
            strand_width,
            thickness,
            flare,
            curl,
            tilt_deg,
            camber,
            ridge,
            seed,
            cap_crown,
            crease_angle_deg,
            profile,
            subdivisions,
            style,
            bangs_gap_deg,
            flare_curve,
            clump_variation,
        } => {
            let poly = stylized::build_hair_layer_poly(
                *skull_radii,
                *azimuth_start_deg,
                *azimuth_end_deg,
                *strands,
                *root_y_frac,
                *length,
                *length_jitter,
                *strand_width,
                *thickness,
                *flare,
                *curl,
                *tilt_deg,
                *camber,
                *ridge,
                *seed,
                *cap_crown,
                *crease_angle_deg,
                *profile,
                *subdivisions,
                *style,
                *bangs_gap_deg,
                *flare_curve,
                *clump_variation,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::HairAhoge {
            count,
            height,
            width,
            thickness,
            curve_deg,
            spread_deg,
            subdivisions,
        } => {
            let poly = stylized::build_hair_ahoge_poly(
                *count,
                *height,
                *width,
                *thickness,
                *curve_deg,
                *spread_deg,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::AnimalEar {
            width,
            height,
            depth,
            curve_back,
            tip_sharpness,
            hollow_depth,
            hollow_scale,
            part_mode,
            sides,
            rings,
            subdivisions,
            tuft_count,
            tuft_jag,
        } => {
            let poly = stylized::build_animal_ear_poly(
                *width,
                *height,
                *depth,
                *curve_back,
                *tip_sharpness,
                *hollow_depth,
                *hollow_scale,
                *part_mode,
                *sides,
                *rings,
                *subdivisions,
                *tuft_count,
                *tuft_jag,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::EyePair {
            spacing,
            eye_width,
            eye_height,
            eye_depth,
            iris_width,
            iris_height,
            iris_protrude,
            iris_offset,
            eyelid_cover,
            tilt_deg,
            wrap_curve,
            part_mode,
            sides,
            rings,
            subdivisions,
            eye_shape,
            brow_angle_deg,
            brow_height,
        } => {
            let poly = stylized_face::build_eye_pair_poly(
                *spacing,
                *eye_width,
                *eye_height,
                *eye_depth,
                *iris_width,
                *iris_height,
                *iris_protrude,
                *iris_offset,
                *eyelid_cover,
                *tilt_deg,
                *wrap_curve,
                *part_mode,
                *sides,
                *rings,
                *subdivisions,
                *eye_shape,
                *brow_angle_deg,
                *brow_height,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::EarTuft {
            width,
            height,
            depth,
            curve_back,
            tufts,
            jag_depth,
            subdivisions,
        } => {
            let poly = stylized_face::build_ear_tuft_poly(
                *width,
                *height,
                *depth,
                *curve_back,
                *tufts,
                *jag_depth,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::StylizedMuzzle {
            width,
            height,
            depth,
            stroke_radius,
            wrap_curve,
            style,
            part_mode,
            subdivisions,
        } => {
            let poly = stylized_face::build_stylized_muzzle_poly(
                *width,
                *height,
                *depth,
                *stroke_radius,
                *wrap_curve,
                *style,
                *part_mode,
                *subdivisions,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::BevelBox {
            size,
            bevel,
            segments,
            taper_top,
            crease_angle_deg,
        } => {
            let poly = build_bevel_box_poly(*size, *bevel, *segments, *taper_top, *crease_angle_deg);
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::BevelCylinder {
            radius_bottom,
            radius_top,
            height,
            inner_radius,
            bevel,
            bevel_segments,
            sides,
            arc_deg,
            crease_angle_deg,
        } => {
            let rt = radius_top.unwrap_or(*radius_bottom);
            let poly = build_bevel_cylinder_poly(
                *radius_bottom,
                rt,
                *height,
                *inner_radius,
                *bevel,
                *bevel_segments,
                *sides,
                *arc_deg,
                *crease_angle_deg,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::PanelFrame {
            width,
            height,
            depth,
            border,
            recess_depth,
            bevel,
            louvers,
            crease_angle_deg,
        } => {
            let poly = build_panel_frame_poly(
                *width,
                *height,
                *depth,
                *border,
                *recess_depth,
                *bevel,
                *louvers,
                *crease_angle_deg,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::OpticLens {
            outer_radius,
            housing_depth,
            bevel,
            lens_bulge,
            recess,
            sides,
            part_mode,
        } => {
            let poly = build_optic_lens_poly(
                *outer_radius,
                *housing_depth,
                *bevel,
                *lens_bulge,
                *recess,
                *sides,
                *part_mode,
            );
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::HumanoidBody {
            archetype,
            build,
            height,
            head_scale,
            shoulder_width,
            waist_width,
            hip_width,
            limb_thickness,
            arm_pose_deg,
            hand_style,
            foot_style,
            part_mode,
            subdivisions,
        } => {
            let poly = build_humanoid_poly(&HumanoidParams {
                archetype: *archetype,
                build: *build,
                height: *height,
                head_scale: *head_scale,
                shoulder_width: *shoulder_width,
                waist_width: *waist_width,
                hip_width: *hip_width,
                limb_thickness: *limb_thickness,
                arm_pose_deg: *arm_pose_deg,
                hand_style: *hand_style,
                foot_style: *foot_style,
                part_mode: *part_mode,
                subdivisions: *subdivisions,
            });
            finalize_poly(poly, &part.modifiers)
        }
        PartGeometrySpec::Garment {
            kind,
            fit_target,
            subdivisions,
        } => {
            let target_metrics = fit_target
                .as_deref()
                .and_then(|tn| spec.parts.iter().find(|p| p.name == tn))
                .or_else(|| {
                    part.parent
                        .as_deref()
                        .and_then(|pn| spec.parts.iter().find(|p| p.name == pn))
                })
                .and_then(|tp| humanoid_metrics_from_geometry(&tp.geometry))
                .or_else(|| {
                    spec.parts
                        .iter()
                        .find_map(|p| humanoid_metrics_from_geometry(&p.geometry))
                });
            let poly = build_garment_poly(kind, target_metrics.as_ref(), *subdivisions);
            finalize_poly(poly, &part.modifiers)
        }
    }
}
