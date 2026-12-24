use crate::render3d::types::{
    Camera3DUniform, MAX_REFLECTION_PROBES, PROBE_EQUIRECT_H, PROBE_EQUIRECT_W, PROBE_FACE_SIZE,
    PROBE_MIP_LEVELS, ProbeEntryGpu, ProbeUniformGpu, Vertex3DGpu,
};
use bytemuck::{Pod, Zeroable};
use flopr_core::{EngineWorld, EntityMeta, ReflectionProbe3D};
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx::perspective, view::look_at_mat4},
};
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

const PROBE_FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::NEG_Y),
    (Vec3::NEG_X, Vec3::NEG_Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::NEG_Z),
    (Vec3::Z, Vec3::NEG_Y),
    (Vec3::NEG_Z, Vec3::NEG_Y),
];

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct PrefilterUniform {
    roughness_mip: [f32; 4],
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct ProbeBakeKey {
    pos_q: [i32; 3],
    extents_q: [i32; 3],
    hdri_gen: u64,
    indoor_only: bool,
}

#[derive(Copy, Clone, Debug)]
struct BakedProbeState {
    key: ProbeBakeKey,
    bake_dirty: bool,
}

fn quantize_cm(v: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    (v * 100.0).round() as i32
}

impl ProbeBakeKey {
    fn from_probe(pos: Vec3, probe: &ReflectionProbe3D, hdri_gen: u64) -> Self {
        Self {
            pos_q: [quantize_cm(pos.x), quantize_cm(pos.y), quantize_cm(pos.z)],
            extents_q: [
                quantize_cm(probe.box_extents[0].max(0.25)),
                quantize_cm(probe.box_extents[1].max(0.25)),
                quantize_cm(probe.box_extents[2].max(0.25)),
            ],
            hdri_gen,
            indoor_only: probe.indoor_only,
        }
    }
}

pub(crate) struct ProbeDrawRef<'a> {
    pub vertex_buffer: &'a wgpu::Buffer,
    pub index_buffer: &'a wgpu::Buffer,
    pub index_count: u32,
    pub instance_range: std::ops::Range<u32>,
    pub mat_bg: &'a wgpu::BindGroup,
    pub double_sided: bool,
}

pub(crate) struct ReflectionProbeSystem {
    pub probe_u_buffer: wgpu::Buffer,
    pub probe_env_view: wgpu::TextureView,
    _probe_env_tex: wgpu::Texture,
    _scratch_cube_tex: wgpu::Texture,
    scratch_face_views: [wgpu::TextureView; 6],
    _scratch_depth_tex: wgpu::Texture,
    scratch_depth_view: wgpu::TextureView,
    face_cam_buffers: Vec<wgpu::Buffer>,
    empty_probe_u_buffer: wgpu::Buffer,
    probe_mip_views: Vec<Vec<wgpu::TextureView>>,
    _prefilter_sampler: wgpu::Sampler,
    prefilter_mip_bgs: [wgpu::BindGroup; PROBE_MIP_LEVELS as usize],
    prefilter_pipe: wgpu::RenderPipeline,
    pbr_1x_pipe: wgpu::RenderPipeline,
    pbr_1x_ds_pipe: wgpu::RenderPipeline,
    sky_1x_pipe: wgpu::RenderPipeline,
    slots_by_entity: HashMap<u64, usize>,
    baked_state: HashMap<u64, BakedProbeState>,
    pending_state: HashMap<u64, BakedProbeState>,
    hdri_gen: u64,
    bake_count: u64,
}

impl ReflectionProbeSystem {
    pub fn new(
        device: &wgpu::Device,
        pbr_shader: &wgpu::ShaderModule,
        pbr_layout: &wgpu::PipelineLayout,
        sky_shader: &wgpu::ShaderModule,
        sky_layout: &wgpu::PipelineLayout,
    ) -> Self {
        let probe_u_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_probe_u"),
            contents: bytemuck::bytes_of(&ProbeUniformGpu::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let empty_probe_u_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("flopr_probe_empty_u"),
            contents: bytemuck::bytes_of(&ProbeUniformGpu::default()),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let probe_env_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_probe_env_array"),
            size: wgpu::Extent3d {
                width: PROBE_EQUIRECT_W,
                height: PROBE_EQUIRECT_H,
                depth_or_array_layers: MAX_REFLECTION_PROBES as u32,
            },
            mip_level_count: PROBE_MIP_LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let probe_env_view = probe_env_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let probe_mip_views: Vec<Vec<wgpu::TextureView>> = (0..MAX_REFLECTION_PROBES)
            .map(|layer| {
                (0..PROBE_MIP_LEVELS)
                    .map(|mip| {
                        probe_env_tex.create_view(&wgpu::TextureViewDescriptor {
                            dimension: Some(wgpu::TextureViewDimension::D2),
                            base_array_layer: layer as u32,
                            array_layer_count: Some(1),
                            base_mip_level: mip,
                            mip_level_count: Some(1),
                            ..Default::default()
                        })
                    })
                    .collect()
            })
            .collect();

        let scratch_cube_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_probe_scratch_cube"),
            size: wgpu::Extent3d {
                width: PROBE_FACE_SIZE,
                height: PROBE_FACE_SIZE,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let scratch_cube_view = scratch_cube_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let scratch_face_views = std::array::from_fn(|f| {
            scratch_cube_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: f as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });
        let scratch_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_probe_scratch_depth"),
            size: wgpu::Extent3d {
                width: PROBE_FACE_SIZE,
                height: PROBE_FACE_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let scratch_depth_view = scratch_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let init_cam = Camera3DUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            view: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [0.0; 4],
            ambient_ibl: [0.25, 0.25, 0.30, 0.65],
            sun_dir_int: [0.4, 0.85, 0.35, 2.0],
            sun_color_flags: [1.0; 4],
            sky_top: [0.16, 0.38, 0.78, 0.0],
            sky_horizon: [0.64, 0.78, 0.92, 0.0],
            sky_ground: [0.18, 0.16, 0.14, 0.01],
            fog_color_range: [0.6, 0.7, 0.8, 25.0],
            fog_end_exposure: [180.0, 1.0, 0.0, 0.0],
            viewport_params: [
                PROBE_FACE_SIZE as f32,
                PROBE_FACE_SIZE as f32,
                1.0 / PROBE_FACE_SIZE as f32,
                1.0 / PROBE_FACE_SIZE as f32,
            ],
            sky_atmosphere: [0.42, 0.015, 0.35, 0.0],
            hdri_params: [0.0; 4],
            vol_params: [0.0, 0.62, 24.0, 0.1],
        };
        let face_cam_buffers: Vec<wgpu::Buffer> = (0..6)
            .map(|i| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&format!("flopr_probe_cam_{i}")),
                    contents: bytemuck::bytes_of(&init_cam),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                })
            })
            .collect();

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flopr_probe_prefilter_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let prefilter_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flopr_probe_prefilter_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(
                            std::mem::size_of::<PrefilterUniform>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let prefilter_u_bufs: [wgpu::Buffer; PROBE_MIP_LEVELS as usize] =
            std::array::from_fn(|mip| {
            let roughness = mip as f32 / (PROBE_MIP_LEVELS - 1).max(1) as f32;
            let u = PrefilterUniform {
                roughness_mip: [roughness, mip as f32, 0.0, 0.0],
            };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("flopr_probe_pre_u_{mip}")),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        let prefilter_mip_bgs: [wgpu::BindGroup; PROBE_MIP_LEVELS as usize] =
            std::array::from_fn(|mip| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("flopr_probe_mip_bg_{mip}")),
                    layout: &prefilter_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: prefilter_u_bufs[mip].as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&scratch_cube_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                    ],
                })
            });
        let prefilter_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_probe_prefilter_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders3d/probe_prefilter.wgsl").into()),
        });
        let prefilter_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_probe_prefilter_layout"),
            bind_group_layouts: &[Some(&prefilter_bgl)],
            immediate_size: 0,
        });
        let prefilter_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_probe_prefilter_pipe"),
            layout: Some(&prefilter_layout),
            vertex: wgpu::VertexState {
                module: &prefilter_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &prefilter_shader,
                entry_point: Some("fs_prefilter"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let mk_pbr_1x = |cull: Option<wgpu::Face>, lbl: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(lbl),
                layout: Some(pbr_layout),
                vertex: wgpu::VertexState {
                    module: pbr_shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(Vertex3DGpu::layout())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: pbr_shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let pbr_1x_pipe = mk_pbr_1x(Some(wgpu::Face::Back), "flopr_probe_pbr_1x");
        let pbr_1x_ds_pipe = mk_pbr_1x(None, "flopr_probe_pbr_1x_ds");

        let sky_1x_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flopr_probe_sky_1x"),
            layout: Some(sky_layout),
            vertex: wgpu::VertexState {
                module: sky_shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: sky_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        Self {
            probe_u_buffer,
            probe_env_view,
            _probe_env_tex: probe_env_tex,
            _scratch_cube_tex: scratch_cube_tex,
            scratch_face_views,
            _scratch_depth_tex: scratch_depth_tex,
            scratch_depth_view,
            face_cam_buffers,
            empty_probe_u_buffer,
            probe_mip_views,
            _prefilter_sampler: sampler,
            prefilter_mip_bgs,
            prefilter_pipe,
            pbr_1x_pipe,
            pbr_1x_ds_pipe,
            sky_1x_pipe,
            slots_by_entity: HashMap::new(),
            baked_state: HashMap::new(),
            pending_state: HashMap::new(),
            hdri_gen: 0,
            bake_count: 0,
        }
    }

    pub fn clear(&mut self) {
        self.slots_by_entity.clear();
        self.invalidate_all();
    }

    pub fn invalidate_all(&mut self) {
        self.baked_state.clear();
        self.pending_state.clear();
        self.hdri_gen = self.hdri_gen.wrapping_add(1);
    }

    #[cfg(test)]
    pub fn bake_count(&self) -> u64 {
        self.bake_count
    }

    pub fn face_cam_buffer(&self, face: usize) -> &wgpu::Buffer {
        &self.face_cam_buffers[face]
    }

    pub fn empty_probe_u_buffer(&self) -> &wgpu::Buffer {
        &self.empty_probe_u_buffer
    }

    pub fn collect_and_upload(
        &mut self,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        force_rebake: bool,
    ) -> Vec<(u64, usize, Vec3)> {
        let mut active: Vec<(u64, Vec3, ReflectionProbe3D)> = Vec::new();
        for (meta, probe) in world.ecs.query::<(&EntityMeta, &ReflectionProbe3D)>().iter() {
            if !world.is_entity_active_in_hierarchy(meta.id) {
                continue;
            }
            let pos = Vec3::from_array(world.world_transform(meta.id).position);
            active.push((meta.id, pos, probe.clone()));
        }
        active.sort_by(|a, b| b.2.priority.cmp(&a.2.priority).then_with(|| a.0.cmp(&b.0)));
        active.truncate(MAX_REFLECTION_PROBES);

        if force_rebake {
            self.hdri_gen = self.hdri_gen.wrapping_add(1);
        }

        let live_ids: HashSet<u64> = active.iter().map(|(id, _, _)| *id).collect();
        self.slots_by_entity.retain(|id, _| live_ids.contains(id));
        self.baked_state.retain(|id, _| live_ids.contains(id));
        self.pending_state.retain(|id, _| live_ids.contains(id));

        let mut used_slots = [false; MAX_REFLECTION_PROBES];
        for &slot in self.slots_by_entity.values() {
            if slot < MAX_REFLECTION_PROBES {
                used_slots[slot] = true;
            }
        }

        let mut uniform = ProbeUniformGpu::default();
        let mut to_bake = Vec::new();
        for (idx, (id, pos, probe)) in active.iter().enumerate() {
            let slot = if let Some(&s) = self.slots_by_entity.get(id) {
                s
            } else {
                let free = used_slots.iter().position(|u| !u).unwrap_or(0);
                used_slots[free] = true;
                self.slots_by_entity.insert(*id, free);
                free
            };
            uniform.items[idx] = ProbeEntryGpu {
                center_intensity: [pos.x, pos.y, pos.z, probe.intensity.max(0.0)],
                extents_blend: [
                    probe.box_extents[0].max(0.25),
                    probe.box_extents[1].max(0.25),
                    probe.box_extents[2].max(0.25),
                    probe.blend_distance.max(0.01),
                ],
                meta: [
                    slot as f32,
                    probe.priority as f32,
                    if probe.indoor_only { 1.0 } else { 0.0 },
                    1.0,
                ],
            };
            let key = ProbeBakeKey::from_probe(*pos, probe, self.hdri_gen);
            let needs_bake = match self.baked_state.get_mut(id) {
                None => true,
                Some(prev) => {
                    let dirty_edge = probe.bake_dirty && !prev.bake_dirty;
                    if prev.key != key || dirty_edge {
                        true
                    } else {
                        prev.bake_dirty = probe.bake_dirty;
                        false
                    }
                }
            };
            if needs_bake {
                self.pending_state.insert(
                    *id,
                    BakedProbeState {
                        key,
                        bake_dirty: probe.bake_dirty,
                    },
                );
                to_bake.push((*id, slot, *pos));
            }
        }
        uniform.count[0] = active.len() as u32;
        queue.write_buffer(&self.probe_u_buffer, 0, bytemuck::bytes_of(&uniform));
        to_bake
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bake_probe(
        &mut self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        entity_id: u64,
        slot: usize,
        center: Vec3,
        base_cam: &Camera3DUniform,
        face_scene_bgs: &[wgpu::BindGroup; 6],
        object_bg: &wgpu::BindGroup,
        draws: &[ProbeDrawRef<'_>],
    ) {
        if slot >= MAX_REFLECTION_PROBES {
            return;
        }
        let proj = perspective(FRAC_PI_2, 1.0, 0.1, 200.0);
        for (face, &(dir, up)) in PROBE_FACES.iter().enumerate() {
            let view = look_at_mat4(center, center + dir, up);
            let vp = proj * view;
            let mut face_cam = *base_cam;
            face_cam.view_proj = vp.to_cols_array_2d();
            face_cam.inv_view_proj = vp.inverse().to_cols_array_2d();
            face_cam.view = view.to_cols_array_2d();
            face_cam.camera_pos = [center.x, center.y, center.z, 1.0];
            face_cam.sun_color_flags[3] = 0.0;
            face_cam.fog_end_exposure[2] = 0.0;
            face_cam.viewport_params = [
                PROBE_FACE_SIZE as f32,
                PROBE_FACE_SIZE as f32,
                1.0 / PROBE_FACE_SIZE as f32,
                1.0 / PROBE_FACE_SIZE as f32,
            ];
            queue.write_buffer(&self.face_cam_buffers[face], 0, bytemuck::bytes_of(&face_cam));

            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_probe_face_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.scratch_face_views[face],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.scratch_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            rpass.set_pipeline(&self.sky_1x_pipe);
            rpass.set_bind_group(0, &face_scene_bgs[face], &[]);
            rpass.draw(0..3, 0..1);

            if !draws.is_empty() {
                rpass.set_bind_group(0, &face_scene_bgs[face], &[]);
                rpass.set_bind_group(1, object_bg, &[]);
                let mut last_ds: Option<bool> = None;
                for d in draws {
                    if last_ds != Some(d.double_sided) {
                        rpass.set_pipeline(if d.double_sided {
                            &self.pbr_1x_ds_pipe
                        } else {
                            &self.pbr_1x_pipe
                        });
                        last_ds = Some(d.double_sided);
                    }
                    rpass.set_bind_group(2, d.mat_bg, &[]);
                    rpass.set_vertex_buffer(0, d.vertex_buffer.slice(..));
                    rpass.set_index_buffer(d.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..d.index_count, 0, d.instance_range.clone());
                }
            }
        }

        for mip in 0..PROBE_MIP_LEVELS as usize {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_probe_prefilter_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.probe_mip_views[slot][mip],
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(&self.prefilter_pipe);
            rpass.set_bind_group(0, &self.prefilter_mip_bgs[mip], &[]);
            rpass.draw(0..3, 0..1);
        }
        if let Some(st) = self.pending_state.remove(&entity_id) {
            self.baked_state.insert(entity_id, st);
        }
        self.bake_count = self.bake_count.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use crate::{RenderOptions, SceneRenderer};
    use flopr_core::{Camera, CameraMode, EngineWorld, EntityData, ReflectionProbe3D, ViewMode};

    #[test]
    fn reflection_probe_bakes_once_for_unchanged_frames_and_rebakes_on_invalidation() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;
        let mut cam = EntityData::new_empty(0, "Cam");
        cam.transform.position = [0.0, 2.0, 5.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.8, 0.0],
            },
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut probe_ent = EntityData::new_empty(0, "DefaultProbe");
        probe_ent.transform.position = [0.0, 1.5, 0.0];
        probe_ent.reflection_probe3d = Some(ReflectionProbe3D::default());
        let probe_id = world.spawn_from_data(probe_ent);
        let probe_handle = *world.id_to_entity.get(&probe_id).expect("probe handle");

        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 1");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 1);

        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 2");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 1);

        if let Ok(mut tr) = world.ecs.get::<&mut flopr_core::Transform>(probe_handle) {
            tr.position[0] += 0.5;
        }
        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 3 after move");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 2);

        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 4 unchanged after move");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 2);

        if let Ok(mut p) = world.ecs.get::<&mut ReflectionProbe3D>(probe_handle) {
            p.bake_dirty = false;
        }
        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 5 clear dirty flag");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 2);

        if let Ok(mut p) = world.ecs.get::<&mut ReflectionProbe3D>(probe_handle) {
            p.bake_dirty = true;
        }
        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 6 dirty edge rebake");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 3);

        if let Ok(mut p) = world.ecs.get::<&mut ReflectionProbe3D>(probe_handle) {
            p.box_extents[0] += 1.0;
        }
        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 7 after extents change");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 4);

        renderer.clear_scene_caches();
        renderer
            .render_to_png(&device, &queue, &world, 96, 64, RenderOptions::default())
            .expect("frame 8 after clear_scene_caches");
        assert_eq!(renderer.renderer_3d.probe_system.bake_count(), 5);
    }
}
