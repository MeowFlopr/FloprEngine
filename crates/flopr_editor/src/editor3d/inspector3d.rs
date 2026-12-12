use crate::locale::tr;
use crate::inspector::{edit_srgb_rgb, edit_srgb_rgba, edit_vec2, edit_vec3};
use crate::{EditorApp, heading};
use flopr_core::{
    AlphaMode3D, Animator3D, Billboard3D, BodyType3D, Camera, CharacterController3D, Collider3D,
    ColliderShape3D, EntityData, Environment3D, Light3D, LightKind3D, Material3D, Mesh3D, MeshKind,
    ParticleEmitter3D, RigidBody3D, SkyMode3D, TonemapMode3D,
};

pub(crate) fn draw_camera3d_extra(ui: &mut egui::Ui, cam: &mut Camera) -> bool {
    let mut changed = false;
    changed |= ui
        .add(
            egui::DragValue::new(&mut cam.near)
                .speed(0.02)
                .range(0.01..=10.0)
                .prefix("Near: "),
        )
        .changed();
    changed |= ui
        .add(
            egui::DragValue::new(&mut cam.far)
                .speed(2.0)
                .range(10.0..=5000.0)
                .prefix("Far: "),
        )
        .changed();
    changed |= ui
        .checkbox(&mut cam.use_transform_rotation, "Use Transform Rotation")
        .changed();
    changed
}

pub(crate) fn draw_mesh3d_inspector(
    ui: &mut egui::Ui,
    mesh: &mut Mesh3D,
    textures: &[String],
) -> bool {
    let mut changed = false;
    let kind_label = match mesh.kind {
        MeshKind::Cube => "Cube",
        MeshKind::Plane => "Plane",
        MeshKind::Pyramid => "Pyramid",
        MeshKind::Sphere => "Sphere",
        MeshKind::Capsule => "Capsule",
        MeshKind::Cylinder => "Cylinder",
        MeshKind::Cone => "Cone",
        MeshKind::Torus => "Torus",
        MeshKind::Asset => "Asset (.glb/.gltf)",
    };
    egui::ComboBox::from_id_salt("mesh3d_kind")
        .selected_text(kind_label)
        .show_ui(ui, |ui| {
            for (k, lbl) in [
                (MeshKind::Cube, "Cube"),
                (MeshKind::Plane, "Plane"),
                (MeshKind::Pyramid, "Pyramid"),
                (MeshKind::Sphere, "Sphere"),
                (MeshKind::Capsule, "Capsule"),
                (MeshKind::Cylinder, "Cylinder"),
                (MeshKind::Cone, "Cone"),
                (MeshKind::Torus, "Torus"),
                (MeshKind::Asset, "Asset (.glb/.gltf)"),
            ] {
                if ui.selectable_value(&mut mesh.kind, k, lbl).changed() {
                    changed = true;
                }
            }
        });
    if mesh.kind == MeshKind::Asset {
        let mut ap = mesh.asset_path.clone().unwrap_or_default();
        if ui
            .add(egui::TextEdit::singleline(&mut ap).hint_text("assets/models/hero.glb"))
            .changed()
        {
            mesh.asset_path = if ap.trim().is_empty() {
                None
            } else {
                Some(ap)
            };
            changed = true;
        }
        changed |= ui
            .add(egui::DragValue::new(&mut mesh.submesh).prefix("Submesh: "))
            .changed();
    }
    let _ = textures;
    changed |= edit_srgb_rgba(ui, &mut mesh.color);
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut mesh.unlit, "Unlit").changed();
        changed |= ui.checkbox(&mut mesh.cast_shadows, tr("Cast Shadows")).changed();
        changed |= ui.checkbox(&mut mesh.receive_shadows, tr("Recv Shadows")).changed();
    });
    changed
}

pub(crate) fn draw_material3d_inspector(
    ui: &mut egui::Ui,
    mat: &mut Material3D,
    textures: &[String],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.weak(tr("Base Color:"));
        changed |= edit_srgb_rgba(ui, &mut mat.base_color);
    });
    changed |= ui
        .add(egui::Slider::new(&mut mat.metallic, 0.0..=1.0).text("Metallic"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut mat.roughness, 0.04..=1.0).text("Roughness"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut mat.normal_scale, 0.0..=3.0).text("Normal Scale"))
        .changed();
    changed |= ui
        .add(egui::Slider::new(&mut mat.ao_strength, 0.0..=1.0).text("AO Strength"))
        .changed();
    ui.horizontal(|ui| {
        ui.weak("Emissive:");
        changed |= edit_srgb_rgb(ui, &mut mat.emissive);
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.emissive_strength)
                    .speed(0.1)
                    .range(0.0..=20.0)
                    .prefix("x"),
            )
            .changed();
    });
    let alpha_lbl = match mat.alpha_mode {
        AlphaMode3D::Opaque => "Opaque",
        AlphaMode3D::Mask { .. } => "Mask",
        AlphaMode3D::Blend => "Blend",
    };
    egui::ComboBox::from_id_salt("mat3d_alpha")
        .selected_text(format!("Alpha: {alpha_lbl}"))
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(matches!(mat.alpha_mode, AlphaMode3D::Opaque), "Opaque")
                .clicked()
            {
                mat.alpha_mode = AlphaMode3D::Opaque;
                changed = true;
            }
            if ui
                .selectable_label(matches!(mat.alpha_mode, AlphaMode3D::Mask { .. }), "Mask")
                .clicked()
            {
                mat.alpha_mode = AlphaMode3D::Mask { cutoff: 0.5 };
                changed = true;
            }
            if ui
                .selectable_label(matches!(mat.alpha_mode, AlphaMode3D::Blend), "Blend")
                .clicked()
            {
                mat.alpha_mode = AlphaMode3D::Blend;
                changed = true;
            }
        });
    if let AlphaMode3D::Mask { ref mut cutoff } = mat.alpha_mode {
        changed |= ui
            .add(egui::Slider::new(cutoff, 0.0..=1.0).text("Cutoff"))
            .changed();
    }
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut mat.double_sided, "Double Sided").changed();
        changed |= ui.checkbox(&mut mat.unlit, "Unlit").changed();
        changed |= ui.checkbox(&mut mat.pixel_art, "Pixel Art").changed();
    });
    changed |= edit_vec2(ui, "UV Scale", &mut mat.uv_scale, 0.05);
    changed |= edit_vec2(ui, "UV Offset", &mut mat.uv_offset, 0.02);
    ui.horizontal(|ui| {
        let mut steps = mat.toon_steps as u32;
        if ui
            .add(egui::Slider::new(&mut steps, 0..=16).text("Toon Steps"))
            .changed()
        {
            mat.toon_steps = steps as u8;
            changed = true;
        }
    });
    changed |= ui
        .add(egui::Slider::new(&mut mat.diffuse_wrap, 0.0..=1.0).text("Diffuse Wrap"))
        .changed();
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.rim_strength)
                    .speed(0.05)
                    .range(0.0..=10.0)
                    .prefix("Rim: "),
            )
            .changed();
        changed |= edit_srgb_rgb(ui, &mut mat.rim_color);
    });
    ui.horizontal(|ui| {
        let mut custom_shadow = mat.shadow_color.is_some();
        if ui.checkbox(&mut custom_shadow, tr("Shadow Tint")).changed() {
            mat.shadow_color = if custom_shadow {
                Some([0.62, 0.64, 0.72])
            } else {
                None
            };
            changed = true;
        }
        if let Some(ref mut sc) = mat.shadow_color {
            changed |= edit_srgb_rgb(ui, sc);
        }
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.outline_width)
                    .speed(0.0005)
                    .range(0.0..=0.1)
                    .prefix(tr("Outline: ")),
            )
            .changed();
        changed |= edit_srgb_rgb(ui, &mut mat.outline_color);
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.clearcoat)
                    .speed(0.02)
                    .range(0.0..=1.0)
                    .prefix("Clearcoat: "),
            )
            .changed();
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.clearcoat_roughness)
                    .speed(0.02)
                    .range(0.04..=1.0)
                    .prefix("CC Rough: "),
            )
            .changed();
    });
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::DragValue::new(&mut mat.subsurface)
                    .speed(0.02)
                    .range(0.0..=1.0)
                    .prefix("Subsurface: "),
            )
            .changed();
        changed |= edit_srgb_rgb(ui, &mut mat.subsurface_color);
    });
    changed |= ui
        .add(egui::Slider::new(&mut mat.sheen, 0.0..=1.0).text("Sheen"))
        .changed();

    changed |= tex_slot_picker(ui, "Albedo Map", &mut mat.albedo_texture, textures, "m3d_alb");
    changed |= tex_slot_picker(ui, "Normal Map", &mut mat.normal_texture, textures, "m3d_nrm");
    changed |= tex_slot_picker(
        ui,
        "Metal/Rough Map",
        &mut mat.metallic_roughness_texture,
        textures,
        "m3d_mr",
    );
    changed |= tex_slot_picker(ui, "AO Map", &mut mat.ao_texture, textures, "m3d_ao");
    changed |= tex_slot_picker(
        ui,
        "Emissive Map",
        &mut mat.emissive_texture,
        textures,
        "m3d_em",
    );
    changed
}

fn tex_slot_picker(
    ui: &mut egui::Ui,
    label: &str,
    slot: &mut Option<String>,
    textures: &[String],
    salt: &str,
) -> bool {
    let mut changed = false;
    let cur = slot.as_deref().unwrap_or("(None)");
    egui::ComboBox::from_id_salt(salt)
        .selected_text(format!("{label}: {cur}"))
        .show_ui(ui, |ui| {
            if ui.selectable_label(slot.is_none(), tr("(None)")).clicked() {
                *slot = None;
                changed = true;
            }
            for t in textures {
                if ui.selectable_label(slot.as_deref() == Some(t.as_str()), t).clicked() {
                    *slot = Some(t.clone());
                    changed = true;
                }
            }
        });
    changed
}

pub(crate) fn draw_light3d_inspector(ui: &mut egui::Ui, lgt: &mut Light3D) -> bool {
    let mut changed = false;
    changed |= ui.checkbox(&mut lgt.enabled, tr("Enabled")).changed();
    ui.horizontal(|ui| {
        ui.weak(tr("Color:"));
        changed |= edit_srgb_rgb(ui, &mut lgt.color);
    });
    changed |= ui
        .add(
            egui::DragValue::new(&mut lgt.intensity)
                .speed(0.1)
                .range(0.0..=100.0)
                .prefix("Intensity: "),
        )
        .changed();
    let kind_lbl = match lgt.kind {
        LightKind3D::Directional => "Directional",
        LightKind3D::Point { .. } => "Point",
        LightKind3D::Spot { .. } => "Spot",
        LightKind3D::Area { .. } => "Area",
    };
    egui::ComboBox::from_id_salt("lgt3d_kind")
        .selected_text(kind_lbl)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(matches!(lgt.kind, LightKind3D::Directional), "Directional")
                .clicked()
            {
                lgt.kind = LightKind3D::Directional;
                changed = true;
            }
            if ui
                .selectable_label(matches!(lgt.kind, LightKind3D::Point { .. }), "Point")
                .clicked()
            {
                lgt.kind = LightKind3D::Point { range: 12.0 };
                changed = true;
            }
            if ui
                .selectable_label(matches!(lgt.kind, LightKind3D::Spot { .. }), "Spot")
                .clicked()
            {
                lgt.kind = LightKind3D::Spot {
                    range: 16.0,
                    inner_cone_deg: 20.0,
                    outer_cone_deg: 38.0,
                };
                changed = true;
            }
            if ui
                .selectable_label(matches!(lgt.kind, LightKind3D::Area { .. }), "Area")
                .clicked()
            {
                lgt.kind = LightKind3D::Area {
                    width: 2.0,
                    height: 1.0,
                    range: 14.0,
                    double_sided: false,
                };
                changed = true;
            }
        });
    match &mut lgt.kind {
        LightKind3D::Directional => {
            changed |= ui.checkbox(&mut lgt.cast_shadows, tr("Cast Shadows")).changed();
            changed |= ui
                .add(egui::Slider::new(&mut lgt.volumetric, 0.0..=5.0).text("Volumetric"))
                .changed();
        }
        LightKind3D::Point { range } => {
            changed |= ui
                .add(
                    egui::DragValue::new(range)
                        .speed(0.25)
                        .range(0.5..=200.0)
                        .prefix("Range: "),
                )
                .changed();
            changed |= ui.checkbox(&mut lgt.cast_shadows, tr("Cast Shadows")).changed();
            if lgt.cast_shadows {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut lgt.shadow_bias)
                            .speed(0.0002)
                            .range(0.0001..=0.02)
                            .prefix("Shadow Bias: "),
                    )
                    .changed();
            }
        }
        LightKind3D::Spot {
            range,
            inner_cone_deg,
            outer_cone_deg,
        } => {
            changed |= ui
                .add(
                    egui::DragValue::new(range)
                        .speed(0.25)
                        .range(0.5..=200.0)
                        .prefix("Range: "),
                )
                .changed();
            changed |= ui
                .add(
                    egui::DragValue::new(inner_cone_deg)
                        .speed(0.5)
                        .range(1.0..=85.0)
                        .prefix("Inner: "),
                )
                .changed();
            changed |= ui
                .add(
                    egui::DragValue::new(outer_cone_deg)
                        .speed(0.5)
                        .range(2.0..=89.0)
                        .prefix("Outer: "),
                )
                .changed();
            changed |= ui.checkbox(&mut lgt.cast_shadows, tr("Cast Shadows")).changed();
            if lgt.cast_shadows {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut lgt.shadow_bias)
                            .speed(0.0002)
                            .range(0.0001..=0.02)
                            .prefix("Shadow Bias: "),
                    )
                    .changed();
            }
            changed |= ui
                .add(egui::Slider::new(&mut lgt.volumetric, 0.0..=5.0).text("Volumetric"))
                .changed();
        }
        LightKind3D::Area {
            width,
            height,
            range,
            double_sided,
        } => {
            ui.horizontal(|ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(width)
                            .speed(0.1)
                            .range(0.1..=40.0)
                            .prefix("W: "),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::DragValue::new(height)
                            .speed(0.1)
                            .range(0.1..=40.0)
                            .prefix("H: "),
                    )
                    .changed();
            });
            changed |= ui
                .add(
                    egui::DragValue::new(range)
                        .speed(0.25)
                        .range(0.5..=200.0)
                        .prefix("Range: "),
                )
                .changed();
            changed |= ui.checkbox(double_sided, "Double Sided").changed();
        }
    }
    changed
}

pub(crate) fn draw_extra_3d_components(
    ui: &mut egui::Ui,
    world: &flopr_core::EngineWorld,
    data: &mut EntityData,
    textures: &[String],
    undo_needed: &mut bool,
    changed: &mut bool,
) {
    if data.material3d.is_some() {
        egui::CollapsingHeader::new(heading("Material3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut mat) = data.material3d {
                    *changed |= draw_material3d_inspector(ui, mat, textures);
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.material3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.light3d.is_some() {
        egui::CollapsingHeader::new(heading("Light3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut lgt) = data.light3d {
                    *changed |= draw_light3d_inspector(ui, lgt);
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.light3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.billboard3d.is_some() {
        egui::CollapsingHeader::new(heading("Billboard3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut bb) = data.billboard3d {
                    *changed |= edit_vec2(ui, "Size", &mut bb.size, 0.05);
                    *changed |= edit_srgb_rgba(ui, &mut bb.color);
                    *changed |= ui.checkbox(&mut bb.cylindrical, "Cylindrical").changed();
                    *changed |= ui.checkbox(&mut bb.pixel_art, "Pixel Art").changed();
                    *changed |= tex_slot_picker(ui, "Texture", &mut bb.texture, textures, "bb3d_tex");
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.billboard3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.particles3d.is_some() {
        egui::CollapsingHeader::new(heading("ParticleEmitter3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut em) = data.particles3d {
                    *changed |= draw_particles3d_inspector(ui, em, textures);
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.particles3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.animator3d.is_some() {
        egui::CollapsingHeader::new(heading("Animator3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut anim) = data.animator3d {
                    *changed |= ui.text_edit_singleline(&mut anim.current_clip).changed();
                    ui.horizontal(|ui| {
                        *changed |= ui.checkbox(&mut anim.playing, tr("Playing")).changed();
                        *changed |= ui.checkbox(&mut anim.looping, tr("Loop")).changed();
                    });
                    *changed |= ui
                        .add(
                            egui::DragValue::new(&mut anim.speed)
                                .speed(0.05)
                                .range(0.0..=10.0)
                                .prefix("Speed: "),
                        )
                        .changed();
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.animator3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    draw_physics_3d_components(ui, world, data, undo_needed, changed);
}

fn draw_physics_3d_components(
    ui: &mut egui::Ui,
    world: &flopr_core::EngineWorld,
    data: &mut EntityData,
    undo_needed: &mut bool,
    changed: &mut bool,
) {
    if data.collider3d.is_some() {
        egui::CollapsingHeader::new(heading("Collider3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut col) = data.collider3d {
                    let slbl = match col.shape {
                        ColliderShape3D::Box { .. } => "Box",
                        ColliderShape3D::Sphere { .. } => "Sphere",
                        ColliderShape3D::Capsule { .. } => "Capsule",
                        ColliderShape3D::Cylinder { .. } => "Cylinder",
                        ColliderShape3D::TriMesh => "TriMesh",
                    };
                    egui::ComboBox::from_id_salt("col3d_shape")
                        .selected_text(format!("Shape: {slbl}"))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(matches!(col.shape, ColliderShape3D::Box { .. }), "Box").clicked() {
                                col.shape = ColliderShape3D::Box { half_extents: [0.5, 0.5, 0.5] };
                                *changed = true;
                            }
                            if ui.selectable_label(matches!(col.shape, ColliderShape3D::Sphere { .. }), "Sphere").clicked() {
                                col.shape = ColliderShape3D::Sphere { radius: 0.5 };
                                *changed = true;
                            }
                            if ui.selectable_label(matches!(col.shape, ColliderShape3D::Capsule { .. }), "Capsule").clicked() {
                                col.shape = ColliderShape3D::Capsule { radius: 0.4, half_height: 0.4 };
                                *changed = true;
                            }
                            if ui.selectable_label(matches!(col.shape, ColliderShape3D::Cylinder { .. }), "Cylinder").clicked() {
                                col.shape = ColliderShape3D::Cylinder { radius: 0.5, half_height: 0.5 };
                                *changed = true;
                            }
                            if ui.selectable_label(matches!(col.shape, ColliderShape3D::TriMesh), "TriMesh").clicked() {
                                col.shape = ColliderShape3D::TriMesh;
                                *changed = true;
                            }
                        });
                    match &mut col.shape {
                        ColliderShape3D::Box { half_extents } => {
                            *changed |= edit_vec3(ui, "HalfExtents", half_extents, 0.05);
                        }
                        ColliderShape3D::Sphere { radius } => {
                            *changed |= ui
                                .add(egui::DragValue::new(radius).speed(0.02).range(0.05..=100.0).prefix("Radius: "))
                                .changed();
                        }
                        ColliderShape3D::Capsule { radius, half_height }
                        | ColliderShape3D::Cylinder { radius, half_height } => {
                            *changed |= ui
                                .add(egui::DragValue::new(radius).speed(0.02).range(0.05..=100.0).prefix("Radius: "))
                                .changed();
                            *changed |= ui
                                .add(egui::DragValue::new(half_height).speed(0.02).range(0.05..=100.0).prefix("HalfH: "))
                                .changed();
                        }
                        ColliderShape3D::TriMesh => {
                            ui.weak("Uses attached Mesh3D geometry");
                        }
                    }
                    *changed |= edit_vec3(ui, "Offset", &mut col.offset, 0.02);
                    ui.horizontal(|ui| {
                        *changed |= ui.checkbox(&mut col.is_static, "Static").changed();
                        *changed |= ui.checkbox(&mut col.is_trigger, "Trigger").changed();
                        *changed |= ui.checkbox(&mut col.ccd, "CCD").changed();
                    });
                    ui.horizontal(|ui| {
                        *changed |= ui
                            .add(egui::DragValue::new(&mut col.friction).speed(0.02).range(0.0..=2.0).prefix(tr("Friction: ")))
                            .changed();
                        *changed |= ui
                            .add(egui::DragValue::new(&mut col.restitution).speed(0.02).range(0.0..=1.0).prefix("Bounce: "))
                            .changed();
                    });
                    if data.mesh.is_some()
                        && ui.small_button("Fit to Mesh").clicked()
                        && let Some(ref mesh) = data.mesh
                    {
                        let (lmin, lmax) = flopr_core::entity_mesh_local_aabb(world, mesh);
                        let kind = match col.shape {
                            ColliderShape3D::Sphere { .. } => "sphere",
                            ColliderShape3D::Cylinder { .. } => "cylinder",
                            ColliderShape3D::Capsule { .. } => "capsule",
                            _ => "box",
                        };
                        *col = flopr_core::fit_collider3d_to_aabb(lmin, lmax, kind, *col);
                        *undo_needed = true;
                        *changed = true;
                    }
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.collider3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.rigidbody3d.is_some() {
        egui::CollapsingHeader::new(heading("RigidBody3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut rb) = data.rigidbody3d {
                    let tlbl = match rb.body_type {
                        BodyType3D::Dynamic => "Dynamic",
                        BodyType3D::Static => "Static",
                        BodyType3D::Kinematic => "Kinematic",
                    };
                    egui::ComboBox::from_id_salt("rb3d_type")
                        .selected_text(format!("Type: {tlbl}"))
                        .show_ui(ui, |ui| {
                            *changed |= ui.selectable_value(&mut rb.body_type, BodyType3D::Dynamic, "Dynamic").changed();
                            *changed |= ui.selectable_value(&mut rb.body_type, BodyType3D::Static, "Static").changed();
                            *changed |= ui.selectable_value(&mut rb.body_type, BodyType3D::Kinematic, "Kinematic").changed();
                        });
                    ui.horizontal(|ui| {
                        *changed |= ui
                            .add(egui::DragValue::new(&mut rb.mass).speed(0.1).range(0.05..=1000.0).prefix(tr("Mass: ")))
                            .changed();
                        *changed |= ui
                            .add(egui::DragValue::new(&mut rb.gravity_scale).speed(0.05).range(-5.0..=5.0).prefix("Grav: "))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        *changed |= ui
                            .add(egui::DragValue::new(&mut rb.linear_damping).speed(0.02).range(0.0..=10.0).prefix("Damp: "))
                            .changed();
                        *changed |= ui
                            .add(egui::DragValue::new(&mut rb.max_speed).speed(0.5).range(0.0..=500.0).prefix("MaxSpd: "))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.weak("LockRot:");
                        *changed |= ui.checkbox(&mut rb.lock_rotation[0], "X").changed();
                        *changed |= ui.checkbox(&mut rb.lock_rotation[1], "Y").changed();
                        *changed |= ui.checkbox(&mut rb.lock_rotation[2], "Z").changed();
                    });
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.rigidbody3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
    if data.character3d.is_some() {
        egui::CollapsingHeader::new(heading("CharacterController3D", 14.0))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(ref mut ch) = data.character3d {
                    *changed |= ui.checkbox(&mut ch.enabled, tr("Enabled")).changed();
                    ui.horizontal(|ui| {
                        *changed |= ui
                            .add(egui::DragValue::new(&mut ch.radius).speed(0.02).range(0.05..=5.0).prefix("Radius: "))
                            .changed();
                        *changed |= ui
                            .add(egui::DragValue::new(&mut ch.half_height).speed(0.02).range(0.05..=5.0).prefix("HalfH: "))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        *changed |= ui
                            .add(egui::DragValue::new(&mut ch.max_slope_deg).speed(1.0).range(5.0..=85.0).prefix("Slope: "))
                            .changed();
                        *changed |= ui
                            .add(egui::DragValue::new(&mut ch.step_height).speed(0.02).range(0.0..=2.0).prefix("StepH: "))
                            .changed();
                    });
                }
                if ui.add(egui::Button::new(tr("Remove")).frame_when_inactive(false)).clicked() {
                    data.character3d = None;
                    *undo_needed = true;
                    *changed = true;
                }
            });
    }
}

fn draw_particles3d_inspector(
    ui: &mut egui::Ui,
    em: &mut ParticleEmitter3D,
    textures: &[String],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut em.emitting, "Emitting").changed();
        changed |= ui.checkbox(&mut em.additive, tr("Additive")).changed();
        changed |= ui.checkbox(&mut em.local_space, tr("Local")).changed();
    });
    changed |= ui
        .add(egui::DragValue::new(&mut em.rate).speed(1.0).range(0.0..=500.0).prefix("Rate: "))
        .changed();
    changed |= ui
        .add(egui::DragValue::new(&mut em.spread_deg).speed(1.0).range(0.0..=180.0).prefix("Spread: "))
        .changed();
    changed |= edit_vec3(ui, "Direction", &mut em.direction, 0.05);
    changed |= edit_vec3(ui, "Gravity", &mut em.gravity, 0.1);
    ui.horizontal(|ui| {
        ui.weak("Start:");
        changed |= edit_srgb_rgba(ui, &mut em.color_start);
        ui.weak("End:");
        changed |= edit_srgb_rgba(ui, &mut em.color_end);
    });
    changed |= tex_slot_picker(ui, "Texture", &mut em.texture, textures, "p3d_tex");
    changed
}

pub(crate) fn draw_environment3d_inspector(app: &mut EditorApp, ui: &mut egui::Ui) {
    let mut env: Environment3D = app.runtime.world.env3d.clone();
    let mut changed = false;

    egui::CollapsingHeader::new(heading(tr("3D Environment & Sky"), 14.0))
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Preset:");
                for (key, lbl) in [
                    ("studio", "Studio"),
                    ("daylight", "Daylight"),
                    ("stylized", "Stylized"),
                    ("scifi", "SciFi"),
                    ("golden_hour", "Golden Hour"),
                    ("noir", "Noir"),
                    ("neon_club", "Neon Club"),
                ] {
                    if ui.small_button(lbl).clicked()
                        && let Some(p) = Environment3D::from_preset(key)
                    {
                        env = p;
                        changed = true;
                    }
                }
            });
            let sky_lbl = match env.sky_mode {
                SkyMode3D::Procedural => "Procedural",
                SkyMode3D::Gradient => "Gradient",
                SkyMode3D::SolidColor => "Solid Color",
                SkyMode3D::Hdri => "HDRI",
            };
            egui::ComboBox::from_id_salt("env3d_sky_mode")
                .selected_text(format!("Sky: {sky_lbl}"))
                .show_ui(ui, |ui| {
                    for (m, lbl) in [
                        (SkyMode3D::Procedural, "Procedural"),
                        (SkyMode3D::Gradient, "Gradient"),
                        (SkyMode3D::SolidColor, "Solid Color"),
                        (SkyMode3D::Hdri, "HDRI"),
                    ] {
                        changed |= ui.selectable_value(&mut env.sky_mode, m, lbl).changed();
                    }
                });
            ui.horizontal(|ui| {
                ui.weak("HDRI:");
                let mut hdri_str = env.hdri_path.clone().unwrap_or_default();
                if ui.text_edit_singleline(&mut hdri_str).changed() {
                    env.hdri_path = if hdri_str.trim().is_empty() {
                        None
                    } else {
                        Some(hdri_str)
                    };
                    changed = true;
                }
            });
            if env.hdri_path.is_some() {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut env.hdri_rotation_deg, -180.0..=180.0)
                            .text("HDRI Rot"),
                    )
                    .changed();
            }
            ui.horizontal(|ui| {
                ui.weak("Top:");
                changed |= edit_srgb_rgb(ui, &mut env.sky_top_color);
                ui.weak("Horizon:");
                changed |= edit_srgb_rgb(ui, &mut env.sky_horizon_color);
                ui.weak("Ground:");
                changed |= edit_srgb_rgb(ui, &mut env.sky_ground_color);
            });
            changed |= edit_vec3(ui, "SunDir", &mut env.sun_direction, 0.05);
            ui.horizontal(|ui| {
                ui.weak("Sun:");
                changed |= edit_srgb_rgb(ui, &mut env.sun_color);
                changed |= ui
                    .add(egui::DragValue::new(&mut env.sun_intensity).speed(0.1).range(0.0..=20.0).prefix("Int: "))
                    .changed();
            });
            ui.horizontal(|ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut env.ambient_intensity).speed(0.05).range(0.0..=5.0).prefix("Amb: "))
                    .changed();
                changed |= ui
                    .add(egui::DragValue::new(&mut env.ibl_intensity).speed(0.05).range(0.0..=5.0).prefix("IBL: "))
                    .changed();
            });
            changed |= ui.checkbox(&mut env.shadows_enabled, "CSM Shadows").changed();
            if env.shadows_enabled {
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(egui::DragValue::new(&mut env.shadow_distance).speed(1.0).range(10.0..=400.0).prefix("Dist: "))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut env.shadow_bias).speed(0.0001).range(0.0001..=0.02).prefix("Bias: "))
                        .changed();
                });
            }
            changed |= ui.checkbox(&mut env.fog_enabled, tr("Fog")).changed();
            if env.fog_enabled {
                ui.horizontal(|ui| {
                    ui.weak(tr("Fog:"));
                    changed |= edit_srgb_rgb(ui, &mut env.fog_color);
                    changed |= ui
                        .add(egui::DragValue::new(&mut env.fog_density).speed(0.002).range(0.0..=0.5).prefix("Dens: "))
                        .changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(egui::DragValue::new(&mut env.fog_height_falloff).speed(0.01).range(0.0..=2.0).prefix("H-Fall: "))
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut env.fog_base_height).speed(0.25).range(-200.0..=200.0).prefix("H-Base: "))
                        .changed();
                });
            }
            egui::CollapsingHeader::new("Volumetric Lighting")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= ui
                        .add(egui::Slider::new(&mut env.volumetric_intensity, 0.0..=3.0).text("Intensity"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut env.volumetric_anisotropy, -0.85..=0.92).text("Anisotropy"))
                        .changed();
                    let mut steps = env.volumetric_steps;
                    if ui.add(egui::Slider::new(&mut steps, 8..=48).text("Steps")).changed() {
                        env.volumetric_steps = steps;
                        changed = true;
                    }
                });
            egui::CollapsingHeader::new("Depth of Field")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= ui.checkbox(&mut env.dof_enabled, tr("Enabled")).changed();
                    if env.dof_enabled {
                        changed |= ui
                            .add(egui::DragValue::new(&mut env.dof_focus_distance).speed(0.2).range(0.2..=200.0).prefix("Focus Dist: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut env.dof_focus_range).speed(0.2).range(0.25..=100.0).prefix("Range: "))
                            .changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut env.dof_bokeh_radius, 0.0..=20.0).text("Bokeh"))
                            .changed();
                    }
                });
            egui::CollapsingHeader::new("Color Grading & Film")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= ui
                        .add(egui::Slider::new(&mut env.grade_temperature, -1.0..=1.0).text("Temp"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut env.grade_tint, -1.0..=1.0).text("Tint"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut env.grade_saturation, 0.0..=2.5).text("Sat"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut env.grade_contrast, 0.2..=2.5).text("Contrast"))
                        .changed();
                    changed |= edit_vec3(ui, "Lift", &mut env.grade_lift, 0.01);
                    changed |= edit_vec3(ui, "Gamma", &mut env.grade_gamma, 0.02);
                    changed |= edit_vec3(ui, "Gain", &mut env.grade_gain, 0.02);
                    changed |= ui
                        .add(egui::Slider::new(&mut env.film_grain, 0.0..=0.25).text("Film Grain"))
                        .changed();
                });
            let tm_lbl = match env.tonemap {
                TonemapMode3D::Aces => "ACES",
                TonemapMode3D::Reinhard => "Reinhard",
                TonemapMode3D::None => "None",
                TonemapMode3D::AgX => "AgX",
                TonemapMode3D::Neutral => "Neutral",
            };
            egui::ComboBox::from_id_salt("env3d_tonemap")
                .selected_text(format!("Tonemap: {tm_lbl}"))
                .show_ui(ui, |ui| {
                    for (m, lbl) in [
                        (TonemapMode3D::AgX, "AgX"),
                        (TonemapMode3D::Aces, "ACES"),
                        (TonemapMode3D::Neutral, "Neutral"),
                        (TonemapMode3D::Reinhard, "Reinhard"),
                        (TonemapMode3D::None, "None"),
                    ] {
                        changed |= ui.selectable_value(&mut env.tonemap, m, lbl).changed();
                    }
                });
            changed |= ui
                .add(egui::DragValue::new(&mut env.exposure).speed(0.05).range(0.1..=5.0).prefix(tr("Exposure: ")))
                .changed();
        });

    if changed {
        app.push_undo();
        app.runtime.world.env3d = env;
        app.scene_dirty = true;
    }
}

pub(crate) fn add_component_3d_options(data: &EntityData) -> Vec<(&'static str, bool)> {
    vec![
        ("Material3D", data.material3d.is_none()),
        ("Light3D", data.light3d.is_none()),
        ("Billboard3D", data.billboard3d.is_none()),
        ("ParticleEmitter3D", data.particles3d.is_none()),
        ("Animator3D", data.animator3d.is_none()),
        ("Collider3D", data.collider3d.is_none()),
        ("RigidBody3D", data.rigidbody3d.is_none()),
        ("CharacterController3D", data.character3d.is_none()),
    ]
}

pub(crate) fn apply_add_component_3d(data: &mut EntityData, label: &str) -> bool {
    match label {
        "Material3D" => data.material3d = Some(Material3D::default()),
        "Light3D" => data.light3d = Some(Light3D::default()),
        "Billboard3D" => data.billboard3d = Some(Billboard3D::default()),
        "ParticleEmitter3D" => data.particles3d = Some(ParticleEmitter3D::default()),
        "Animator3D" => data.animator3d = Some(Animator3D::default()),
        "Collider3D" => data.collider3d = Some(Collider3D::default()),
        "RigidBody3D" => data.rigidbody3d = Some(RigidBody3D::default()),
        "CharacterController3D" => data.character3d = Some(CharacterController3D::default()),
        _ => return false,
    }
    true
}
