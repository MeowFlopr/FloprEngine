//! `wgpu` renderer for isolated 2D (batch + lightmap + postprocess) and 3D (MSAA PBR/toon + CSM + bloom) passes.
//!
//! All scene/swapchain render targets use `Rgba8UnormSrgb`; CPU vertex and clear colors must convert sRGB -> linear once before GPU upload.

mod batch2d;
mod font;
mod mesh3d;
mod pipeline;
mod postprocess;
mod render3d;
mod shape2d;
mod texture;
mod tilemap_mesh;
mod types;
mod ui_loading;
mod ui_pass;
mod ui_widgets;

pub use types::{
    EditorCameraOverride, LoadingOverlayState, OffscreenTarget, RenderError, RenderOptions,
};

use batch2d::{
    Frustum2D, push_circle_outline_2d, push_grid_2d, push_oriented_rect_outline_2d,
    push_particle_quads, push_quad, push_rect_outline_2d, push_selection_rect_2d, push_sprite_quad,
};
use flopr_core::{
    BlendMode2D, Camera, CameraAspectMode, CameraMode, Collider2D, ColliderShape2D, EngineWorld,
    EntityMeta, Mesh3D, MeshKind, ParticleEmitter2D, Shape2D, Sprite2D, TileMap2D, UiElement,
    UiKind, ViewMode,
};
use glam::{
    Mat4, Vec3, Vec4,
    camera::rh::{
        proj::directx::{orthographic, perspective},
        view::look_at_mat4,
    },
};
use image::{ImageEncoder, codecs::png::PngEncoder};
use mesh3d::{push_cube, push_grid_3d, push_plane, push_pyramid, push_wire_box_3d};
use pipeline::{ShaderCache, additive_blend_state, create_render_pipeline};
use postprocess::PostProcessPass;
use std::collections::HashMap;
use std::num::NonZeroU64;
use texture::TextureCache;
use tilemap_mesh::TileMapChunkCache;
use types::{CameraUniform, DrawBatch, GpuMeshBuffers, GpuTtfFont, UiBatchTex, Vertex};
use ui_loading::build_loading_overlay_geometry;
use ui_pass::build_ui_geometry;
use wgpu::util::DeviceExt;

pub struct VideoCaptureTarget {
    target: OffscreenTarget,
    staging: wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
}

pub struct PendingRgbaCapture {
    rx: std::sync::mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
}

impl VideoCaptureTarget {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

pub struct SceneRenderer {
    pipeline_2d: wgpu::RenderPipeline,
    pipeline_2d_additive: wgpu::RenderPipeline,
    pipeline_layout: wgpu::PipelineLayout,
    shaders: ShaderCache,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    ui_camera_buffer: wgpu::Buffer,
    ui_camera_bind_group: wgpu::BindGroup,
    textures: TextureCache,
    ttf_fonts: HashMap<String, GpuTtfFont>,
    scene_buffers: GpuMeshBuffers,
    ui_buffers: GpuMeshBuffers,
    tilemap_cache: TileMapChunkCache,
    last_scene_generation: u64,
    postprocess: PostProcessPass,
    renderer_3d: render3d::Renderer3D,
    depth_texture: Option<wgpu::Texture>,
    depth_view: Option<wgpu::TextureView>,
    depth_size: (u32, u32),
    target_format: wgpu::TextureFormat,
}

impl SceneRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flopr_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let camera_uniform = CameraUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            light_dir: [-0.4, -0.8, -0.5, 0.0],
            ambient: [0.25, 0.25, 0.30, 1.0],
            params: [0.0; 4],
        };

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera_uniform"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let ui_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui_camera_uniform"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera_bind_group_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(std::mem::size_of::<CameraUniform>() as u64),
                },
                count: None,
            }],
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_bind_group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let ui_camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui_camera_bind_group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: ui_camera_buffer.as_entire_binding(),
            }],
        });

        let textures = TextureCache::new(device, queue);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flopr_pipeline_layout"),
            bind_group_layouts: &[Some(&bind_group_layout), Some(&textures.bind_group_layout)],
            immediate_size: 0,
        });

        let additive_blend = additive_blend_state();

        let pipeline_2d = create_render_pipeline(
            device,
            &shader,
            &pipeline_layout,
            target_format,
            Some(false),
            Some(wgpu::CompareFunction::Always),
            wgpu::BlendState::ALPHA_BLENDING,
            "flopr_2d_pipeline",
        );

        let pipeline_2d_additive = create_render_pipeline(
            device,
            &shader,
            &pipeline_layout,
            target_format,
            Some(false),
            Some(wgpu::CompareFunction::Always),
            additive_blend,
            "flopr_2d_additive_pipeline",
        );

        let postprocess = PostProcessPass::new(device, target_format, &bind_group_layout);
        let renderer_3d =
            render3d::Renderer3D::new(device, queue, target_format, &textures.bind_group_layout);

        Self {
            pipeline_2d,
            pipeline_2d_additive,
            pipeline_layout,
            shaders: ShaderCache::default(),
            camera_buffer,
            camera_bind_group,
            ui_camera_buffer,
            ui_camera_bind_group,
            textures,
            ttf_fonts: HashMap::new(),
            scene_buffers: GpuMeshBuffers::default(),
            ui_buffers: GpuMeshBuffers::default(),
            tilemap_cache: TileMapChunkCache::default(),
            last_scene_generation: 0,
            postprocess,
            renderer_3d,
            depth_texture: None,
            depth_view: None,
            depth_size: (0, 0),
            target_format,
        }
    }

    pub fn new_headless() -> Result<(wgpu::Device, wgpu::Queue, Self), RenderError> {
        #[cfg(windows)]
        let backend_order = [wgpu::Backends::DX12, wgpu::Backends::PRIMARY];
        #[cfg(not(windows))]
        let backend_order = [wgpu::Backends::PRIMARY];

        let mut adapter = None;
        for backends in backend_order {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = backends;
            let instance = wgpu::Instance::new(desc);
            if let Ok(found) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                ..Default::default()
            })) {
                adapter = Some(found);
                break;
            }
        }
        let adapter = adapter.ok_or(RenderError::NoAdapter)?;

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("flopr_headless_device"),
            ..Default::default()
        }))?;

        let renderer = Self::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        Ok((device, queue, renderer))
    }

    pub fn invalidate_texture(&mut self, project_root: Option<&std::path::Path>, rel_path: &str) {
        self.textures.invalidate(project_root, rel_path);
        self.renderer_3d.materials.invalidate(rel_path);
        self.renderer_3d.meshes.invalidate(rel_path);
        self.renderer_3d.ibl_cache.invalidate(rel_path);
    }

    pub fn invalidate_shader(&mut self, rel_path: &str) {
        self.shaders.invalidate(rel_path);
    }

    pub fn clear_scene_caches(&mut self) {
        self.tilemap_cache.clear();
        self.renderer_3d.clear_caches();
    }

    pub fn last_3d_batch_stats(&self) -> (u32, u32) {
        self.renderer_3d.last_3d_batch_stats()
    }

    pub fn gltf_material_slots(&self, asset_path: &str) -> Option<Vec<(usize, String)>> {
        self.renderer_3d.meshes.get_asset(asset_path).map(|a| {
            a.materials
                .iter()
                .enumerate()
                .map(|(i, m)| (i, m.name.clone()))
                .collect()
        })
    }

    pub fn clear_all_caches(&mut self) {
        self.tilemap_cache.clear();
        self.textures.clear_dynamic();
        self.shaders.clear();
        self.ttf_fonts.clear();
        self.renderer_3d.clear_caches();
    }

    pub fn create_offscreen_target(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> OffscreenTarget {
        let w = width.max(1);
        let h = height.max(1);
        let view_formats: &[wgpu::TextureFormat] =
            if self.target_format == wgpu::TextureFormat::Rgba8UnormSrgb {
                &[wgpu::TextureFormat::Rgba8Unorm]
            } else {
                &[]
            };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_offscreen_target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let unorm_view = if self.target_format == wgpu::TextureFormat::Rgba8UnormSrgb {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(wgpu::TextureFormat::Rgba8Unorm),
                ..Default::default()
            })
        } else {
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        OffscreenTarget {
            texture,
            view,
            unorm_view,
            width: w,
            height: h,
        }
    }

    fn ensure_depth(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.depth_size == (w, h) && self.depth_view.is_some() {
            return;
        }
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("flopr_depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth_texture = Some(tex);
        self.depth_view = Some(view);
        self.depth_size = (w, h);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_world(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        world: &EngineWorld,
        options: RenderOptions,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        self.ensure_depth(device, w, h);
        if self.last_scene_generation != world.scene_generation {
            self.tilemap_cache.clear();
            self.last_scene_generation = world.scene_generation;
        }

        let (view_proj, clear_color, is_3d, cam_center, frustum, vp) =
            compute_camera(world, w, h, options.camera_override);
        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();
        let depth_view = self.depth_view.as_ref().unwrap();

        if !world.active_render_target_cameras().is_empty() {
            self.renderer_3d
                .render_render_targets(device, queue, world, &mut self.textures);
        }

        // INVARIANT: 2D and 3D render spaces are strictly isolated; `Mode3D` bypasses all 2D passes.
        if is_3d {
            self.renderer_3d.render(
                device,
                queue,
                encoder,
                target_view,
                depth_view,
                w,
                h,
                world,
                &options,
                &mut self.textures,
            );
        } else {
        let is_letterboxed = vp[0] > 0.5
            || vp[1] > 0.5
            || (vp[2] - w as f32).abs() > 0.5
            || (vp[3] - h as f32).abs() > 0.5;
        let uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            light_dir: [
                world.light_dir[0],
                world.light_dir[1],
                world.light_dir[2],
                0.0,
            ],
            ambient: [
                world.ambient_color[0],
                world.ambient_color[1],
                world.ambient_color[2],
                1.0,
            ],
            params: [world.elapsed as f32, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));

        let (vertices, indices, batches) = build_scene_geometry(
            world,
            w,
            h,
            &options,
            is_3d,
            cam_center,
            frustum,
            is_letterboxed.then_some(clear_color),
            &mut self.tilemap_cache,
            &mut self.textures,
        );
        for batch in &batches {
            if batch.texture.is_some() {
                self.textures.ensure_loaded_ex(
                    device,
                    queue,
                    project_root,
                    pack,
                    batch.texture.as_deref(),
                    batch.pixel_art,
                    batch.repeat,
                );
            }
            if let Some(shader_path) = &batch.shader {
                self.shaders.ensure_loaded(
                    device,
                    &self.pipeline_layout,
                    self.target_format,
                    world,
                    shader_path,
                    batch.blend_mode,
                );
            }
        }
        self.scene_buffers
            .upload(device, queue, &vertices, &indices, "scene");

        let use_lightmap = world.light2d_ambient.is_some();
        let use_post_or_light = use_lightmap || world.post_process.is_active();
        let scene_target_view: &wgpu::TextureView = if use_post_or_light {
            self.postprocess.ensure_targets(device, w, h)
        } else {
            target_view
        };

        // INVARIANT: Under `CameraAspectMode::Fit`, clear the full target to pure black so letterbox bars
        // stay untouched while `letterbox_clear` in `build_scene_geometry` fills only the `vp` frustum.
        let clear_wgpu = if is_letterboxed {
            wgpu::Color::BLACK
        } else {
            let lin_clear = types::srgb_rgba_to_linear(clear_color);
            wgpu::Color {
                r: lin_clear[0] as f64,
                g: lin_clear[1] as f64,
                b: lin_clear[2] as f64,
                a: lin_clear[3] as f64,
            }
        };

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flopr_scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene_target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_wgpu),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            if !batches.is_empty()
                && let (Some(vb), Some(ib)) = (
                    &self.scene_buffers.vertex_buffer,
                    &self.scene_buffers.index_buffer,
                )
            {
                let mut active_pipeline_key: Option<(Option<String>, BlendMode2D)> =
                    Some((None, BlendMode2D::Alpha));
                let mut scissor_restricted = false;
                let vx = vp[0].floor().clamp(0.0, w as f32) as u32;
                let vy = vp[1].floor().clamp(0.0, h as f32) as u32;
                let vw = vp[2]
                    .ceil()
                    .clamp(1.0, w.saturating_sub(vx).max(1) as f32) as u32;
                let vh = vp[3]
                    .ceil()
                    .clamp(1.0, h.saturating_sub(vy).max(1) as f32) as u32;
                if is_letterboxed {
                    rpass.set_viewport(
                        vp[0],
                        vp[1],
                        vp[2].max(1.0),
                        vp[3].max(1.0),
                        0.0,
                        1.0,
                    );
                    rpass.set_scissor_rect(vx, vy, vw, vh);
                }
                rpass.set_pipeline(&self.pipeline_2d);
                rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                rpass.set_vertex_buffer(0, vb.slice(..));
                rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                for batch in &batches {
                    if batch.index_count == 0 {
                        continue;
                    }
                    if let Some(cr) = batch.clip_rect {
                        let Some((sx, sy, sw, sh)) = world_rect_to_scissor(view_proj, cr, vp, w, h)
                        else {
                            continue;
                        };
                        rpass.set_scissor_rect(sx, sy, sw, sh);
                        scissor_restricted = true;
                    } else if scissor_restricted {
                        rpass.set_scissor_rect(vx, vy, vw, vh);
                        scissor_restricted = false;
                    }
                    let custom = batch
                        .shader
                        .as_deref()
                        .and_then(|p| self.shaders.get(p, batch.blend_mode));
                    let desired_key = (
                        if custom.is_some() {
                            batch.shader.clone()
                        } else {
                            None
                        },
                        batch.blend_mode,
                    );
                    if active_pipeline_key.as_ref() != Some(&desired_key) {
                        active_pipeline_key = Some(desired_key);
                        if let Some(p) = custom {
                            rpass.set_pipeline(p);
                        } else {
                            rpass.set_pipeline(match batch.blend_mode {
                                BlendMode2D::Alpha => &self.pipeline_2d,
                                BlendMode2D::Additive => &self.pipeline_2d_additive,
                            });
                        }
                    }
                    let tex_bg = self.textures.get_bind_group_ex(
                        project_root,
                        pack,
                        batch.texture.as_deref(),
                        batch.pixel_art,
                        batch.repeat,
                    );
                    rpass.set_bind_group(1, tex_bg, &[]);
                    let end = batch.index_start + batch.index_count;
                    rpass.draw_indexed(batch.index_start..end, 0, 0..1);
                }
            }
        }

        if use_post_or_light {
            self.postprocess.render_lightmap_and_composite(
                device,
                queue,
                encoder,
                target_view,
                &self.camera_bind_group,
                world,
                w,
                h,
                vp,
                use_lightmap,
                world.light2d_ambient.unwrap_or([1.0, 1.0, 1.0, 1.0]),
                world.post_process,
            );
        }
        }

        if options.show_ui {
            for gf in self.ttf_fonts.values_mut() {
                gf.atlas.begin_frame();
            }
            let (ui_verts, ui_inds, ui_batches) = build_ui_geometry(
                world,
                w as f32,
                h as f32,
                &mut self.ttf_fonts,
                &mut self.textures,
            );
            if !ui_batches.is_empty() {
                for batch in &ui_batches {
                    match &batch.tex {
                        UiBatchTex::Image(path, pixel_art) => {
                            self.textures.ensure_loaded_ex(
                                device,
                                queue,
                                project_root,
                                pack,
                                Some(path.as_str()),
                                *pixel_art,
                                false,
                            );
                        }
                        UiBatchTex::TtfFont(key) => {
                            if let Some(gf) = self.ttf_fonts.get_mut(key) {
                                if gf.texture.is_none()
                                    || gf.bind_group.is_none()
                                    || gf.atlas.needs_full_upload
                                {
                                    let (aw, ah) = gf.atlas.dimensions();
                                    let (tex, bg) = self.textures.create_linear_texture_and_bind_group(
                                        device,
                                        queue,
                                        aw,
                                        ah,
                                        gf.atlas.rgba_bytes(),
                                        key,
                                    );
                                    gf.texture = Some(tex);
                                    gf.bind_group = Some(bg);
                                    gf.atlas.needs_full_upload = false;
                                    gf.atlas.dirty = false;
                                    let _ = gf.atlas.take_dirty_rects();
                                } else if gf.atlas.dirty {
                                    let rects = gf.atlas.take_dirty_rects();
                                    if let Some(tex) = &gf.texture {
                                        for [rx, ry, rw, rh] in rects {
                                            let sub = gf.atlas.extract_subrect_rgba(rx, ry, rw, rh);
                                            TextureCache::update_texture_subrect(
                                                queue, tex, rx, ry, rw, rh, &sub,
                                            );
                                        }
                                    }
                                    gf.atlas.dirty = false;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let ui_proj = orthographic(0.0, w as f32, h as f32, 0.0, -100.0, 100.0);
                let ui_uniform = CameraUniform {
                    view_proj: ui_proj.to_cols_array_2d(),
                    light_dir: [0.0, 0.0, -1.0, 0.0],
                    ambient: [1.0, 1.0, 1.0, 1.0],
                    params: [world.elapsed as f32, 0.0, 0.0, 0.0],
                };
                queue.write_buffer(&self.ui_camera_buffer, 0, bytemuck::bytes_of(&ui_uniform));
                self.ui_buffers
                    .upload(device, queue, &ui_verts, &ui_inds, "ui");

                let mut ui_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("flopr_ui_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });

                if let (Some(vb), Some(ib)) = (
                    &self.ui_buffers.vertex_buffer,
                    &self.ui_buffers.index_buffer,
                ) {
                    ui_pass.set_pipeline(&self.pipeline_2d);
                    ui_pass.set_bind_group(0, &self.ui_camera_bind_group, &[]);
                    ui_pass.set_vertex_buffer(0, vb.slice(..));
                    ui_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    let mut ui_scissor_restricted = false;
                    for batch in &ui_batches {
                        if batch.index_count == 0 {
                            continue;
                        }
                        if let Some(cr) = batch.clip_rect {
                            let x0 = cr[0].floor().clamp(0.0, w as f32) as u32;
                            let y0 = cr[1].floor().clamp(0.0, h as f32) as u32;
                            let x1 = (cr[0] + cr[2]).ceil().clamp(0.0, w as f32) as u32;
                            let y1 = (cr[1] + cr[3]).ceil().clamp(0.0, h as f32) as u32;
                            let sw = x1.saturating_sub(x0);
                            let sh = y1.saturating_sub(y0);
                            if sw == 0 || sh == 0 {
                                continue;
                            }
                            ui_pass.set_scissor_rect(x0, y0, sw, sh);
                            ui_scissor_restricted = true;
                        } else if ui_scissor_restricted {
                            ui_pass.set_scissor_rect(0, 0, w, h);
                            ui_scissor_restricted = false;
                        }
                        let bg = match &batch.tex {
                            UiBatchTex::White => self.textures.white_bind_group(),
                            UiBatchTex::Font => self.textures.font_bind_group(),
                            UiBatchTex::BrandLogo => self.textures.brand_logo_bind_group(),
                            UiBatchTex::TtfFont(key) => self
                                .ttf_fonts
                                .get(key)
                                .and_then(|gf| gf.bind_group.as_ref())
                                .unwrap_or_else(|| self.textures.font_bind_group()),
                            UiBatchTex::Image(path, pixel_art) => self.textures.get_bind_group_ex(
                                project_root,
                                pack,
                                Some(path.as_str()),
                                *pixel_art,
                                false,
                            ),
                        };
                        ui_pass.set_bind_group(1, bg, &[]);
                        let end = batch.index_start + batch.index_count;
                        ui_pass.draw_indexed(batch.index_start..end, 0, 0..1);
                    }
                }
            }
        }
    }

    pub fn create_video_capture_target(
        &self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> VideoCaptureTarget {
        let w = width.max(1);
        let h = height.max(1);
        let target = self.create_offscreen_target(device, w, h);
        let unpadded_bytes_per_row = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flopr_video_capture_staging"),
            size: (padded_bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        VideoCaptureTarget {
            target,
            staging,
            width: w,
            height: h,
            padded_bytes_per_row,
        }
    }

    fn submit_capture_readback(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        capture: &VideoCaptureTarget,
        options: RenderOptions,
    ) -> PendingRgbaCapture {
        let w = capture.width;
        let h = capture.height;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("flopr_capture_encoder"),
        });

        self.render_world(device, queue, &mut encoder, &capture.target.view, w, h, world, options);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &capture.target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &capture.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(capture.padded_bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(Some(encoder.finish()));

        let slice = capture.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        PendingRgbaCapture {
            rx,
            width: w,
            height: h,
            padded_bytes_per_row: capture.padded_bytes_per_row,
        }
    }

    fn read_mapped_capture_rgba(
        capture: &VideoCaptureTarget,
        width: u32,
        height: u32,
        padded_bytes_per_row: u32,
        out_rgba: &mut Vec<u8>,
    ) -> Result<(), RenderError> {
        let unpadded_bytes_per_row = width * 4;
        let slice = capture.staging.slice(..);
        let data = slice
            .get_mapped_range()
            .map_err(|_| RenderError::BufferMap)?;
        out_rgba.clear();
        out_rgba.reserve((unpadded_bytes_per_row * height) as usize);
        for row in 0..height as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            out_rgba.extend_from_slice(&data[start..end]);
        }
        drop(data);
        capture.staging.unmap();
        Ok(())
    }

    pub fn start_rgba_capture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        capture: &VideoCaptureTarget,
        options: RenderOptions,
    ) -> PendingRgbaCapture {
        self.submit_capture_readback(device, queue, world, capture, options)
    }

    pub fn poll_rgba_capture(
        &self,
        device: &wgpu::Device,
        capture: &VideoCaptureTarget,
        pending: &PendingRgbaCapture,
        out_rgba: &mut Vec<u8>,
    ) -> Option<Result<(), RenderError>> {
        let _ = device.poll(wgpu::PollType::Poll);
        match pending.rx.try_recv() {
            Ok(Ok(())) => Some(Self::read_mapped_capture_rgba(
                capture,
                pending.width,
                pending.height,
                pending.padded_bytes_per_row,
                out_rgba,
            )),
            Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Some(Err(RenderError::BufferMap))
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        }
    }

    pub fn render_to_rgba_into(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        capture: &VideoCaptureTarget,
        options: RenderOptions,
        out_rgba: &mut Vec<u8>,
    ) -> Result<(), RenderError> {
        let pending = self.submit_capture_readback(device, queue, world, capture, options);
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        pending
            .rx
            .recv()
            .map_err(|_| RenderError::BufferMap)?
            .map_err(|_| RenderError::BufferMap)?;
        Self::read_mapped_capture_rgba(
            capture,
            pending.width,
            pending.height,
            pending.padded_bytes_per_row,
            out_rgba,
        )
    }

    pub fn render_to_png(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        width: u32,
        height: u32,
        options: RenderOptions,
    ) -> Result<Vec<u8>, RenderError> {
        let capture = self.create_video_capture_target(device, width, height);
        let mut pixels = Vec::new();
        self.render_to_rgba_into(device, queue, world, &capture, options, &mut pixels)?;
        let mut png_bytes = Vec::new();
        PngEncoder::new(&mut png_bytes).write_image(
            &pixels,
            capture.width,
            capture.height,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(png_bytes)
    }

    pub fn warmup_world_2d_and_ui(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
    ) {
        self.textures.ensure_brand_logo(device, queue);
        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();
        if let Some(cfg) = &world.project_config
            && let Some(custom_logo) = cfg
                .startup
                .custom_logo_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            self.textures.ensure_loaded_ex(
                device,
                queue,
                project_root,
                pack,
                Some(custom_logo),
                false,
                false,
            );
        }
        for sprite in world.ecs.query::<&Sprite2D>().iter() {
            if let Some(path) = sprite
                .texture
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.textures.ensure_loaded_ex(
                    device,
                    queue,
                    project_root,
                    pack,
                    Some(path),
                    sprite.pixel_art,
                    sprite.uv_scale != [1.0, 1.0],
                );
            }
            if let Some(shader_path) = sprite
                .shader
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.shaders.ensure_loaded(
                    device,
                    &self.pipeline_layout,
                    self.target_format,
                    world,
                    shader_path,
                    sprite.blend_mode,
                );
            }
        }
        for tilemap in world.ecs.query::<&TileMap2D>().iter() {
            if let Some(path) = tilemap
                .tileset
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.textures.ensure_loaded_ex(
                    device,
                    queue,
                    project_root,
                    pack,
                    Some(path),
                    tilemap.pixel_art,
                    false,
                );
            }
        }
        for ui in world.ecs.query::<&UiElement>().iter() {
            match &ui.kind {
                UiKind::Image {
                    texture, pixel_art, ..
                } => {
                    let path = texture.trim();
                    if !path.is_empty() {
                        self.textures.ensure_loaded_ex(
                            device,
                            queue,
                            project_root,
                            pack,
                            Some(path),
                            *pixel_art,
                            false,
                        );
                    }
                }
                UiKind::Panel {
                    texture: Some(tex),
                    pixel_art,
                    ..
                } => {
                    let path = tex.trim();
                    if !path.is_empty() {
                        self.textures.ensure_loaded_ex(
                            device,
                            queue,
                            project_root,
                            pack,
                            Some(path),
                            *pixel_art,
                            false,
                        );
                    }
                }
                UiKind::Button {
                    texture,
                    pixel_art,
                    font,
                    ..
                } => {
                    if let Some(tex) = texture {
                        let path = tex.trim();
                        if !path.is_empty() {
                            self.textures.ensure_loaded_ex(
                                device,
                                queue,
                                project_root,
                                pack,
                                Some(path),
                                *pixel_art,
                                false,
                            );
                        }
                    }
                    let _ = ui_pass::resolve_ttf_font(world, &mut self.ttf_fonts, font.as_deref());
                }
                UiKind::Label { font, .. } => {
                    let _ = ui_pass::resolve_ttf_font(world, &mut self.ttf_fonts, font.as_deref());
                }
                _ => {}
            }
        }
    }

    pub fn warmup_world_3d(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
    ) {
        self.renderer_3d
            .warmup_world(device, queue, world, &mut self.textures);
    }

    pub fn warmup_world_textures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
    ) {
        self.warmup_world_2d_and_ui(device, queue, world);
        self.warmup_world_3d(device, queue, world);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_loading_overlay(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        world: &EngineWorld,
        state: &LoadingOverlayState<'_>,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        self.ensure_depth(device, w, h);
        self.textures.ensure_brand_logo(device, queue);
        for gf in self.ttf_fonts.values_mut() {
            gf.atlas.begin_frame();
        }
        let (ui_verts, ui_inds, ui_batches) =
            build_loading_overlay_geometry(world, w as f32, h as f32, &mut self.ttf_fonts, state);
        let project_root = world.project_root.as_deref();
        let pack = world.asset_pack.as_deref();
        for batch in &ui_batches {
            match &batch.tex {
                UiBatchTex::Image(path, pixel_art) => {
                    self.textures.ensure_loaded_ex(
                        device,
                        queue,
                        project_root,
                        pack,
                        Some(path.as_str()),
                        *pixel_art,
                        false,
                    );
                }
                UiBatchTex::TtfFont(key) => {
                    if let Some(gf) = self.ttf_fonts.get_mut(key) {
                        if gf.texture.is_none()
                            || gf.bind_group.is_none()
                            || gf.atlas.needs_full_upload
                        {
                            let (aw, ah) = gf.atlas.dimensions();
                            let (tex, bg) = self.textures.create_linear_texture_and_bind_group(
                                device,
                                queue,
                                aw,
                                ah,
                                gf.atlas.rgba_bytes(),
                                key,
                            );
                            gf.texture = Some(tex);
                            gf.bind_group = Some(bg);
                            gf.atlas.needs_full_upload = false;
                            gf.atlas.dirty = false;
                            let _ = gf.atlas.take_dirty_rects();
                        } else if gf.atlas.dirty {
                            let rects = gf.atlas.take_dirty_rects();
                            if let Some(tex) = &gf.texture {
                                for [rx, ry, rw, rh] in rects {
                                    let sub = gf.atlas.extract_subrect_rgba(rx, ry, rw, rh);
                                    TextureCache::update_texture_subrect(
                                        queue, tex, rx, ry, rw, rh, &sub,
                                    );
                                }
                            }
                            gf.atlas.dirty = false;
                        }
                    }
                }
                _ => {}
            }
        }

        let ui_proj = orthographic(0.0, w as f32, h as f32, 0.0, -100.0, 100.0);
        let ui_uniform = CameraUniform {
            view_proj: ui_proj.to_cols_array_2d(),
            light_dir: [0.0, 0.0, -1.0, 0.0],
            ambient: [1.0, 1.0, 1.0, 1.0],
            params: [state.elapsed, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.ui_camera_buffer, 0, bytemuck::bytes_of(&ui_uniform));
        self.ui_buffers
            .upload(device, queue, &ui_verts, &ui_inds, "loading_ui");

        let color_load = if state.clear_background {
            let lin = types::srgb_rgba_to_linear(state.config.background_color);
            wgpu::LoadOp::Clear(wgpu::Color {
                r: lin[0] as f64,
                g: lin[1] as f64,
                b: lin[2] as f64,
                a: 1.0,
            })
        } else {
            wgpu::LoadOp::Load
        };

        let depth_view = self.depth_view.as_ref().unwrap();
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("flopr_loading_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: color_load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });

        if !ui_batches.is_empty()
            && let (Some(vb), Some(ib)) = (
                &self.ui_buffers.vertex_buffer,
                &self.ui_buffers.index_buffer,
            )
        {
            rpass.set_pipeline(&self.pipeline_2d);
            rpass.set_bind_group(0, &self.ui_camera_bind_group, &[]);
            rpass.set_vertex_buffer(0, vb.slice(..));
            rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            for batch in &ui_batches {
                if batch.index_count == 0 {
                    continue;
                }
                let bg = match &batch.tex {
                    UiBatchTex::White => self.textures.white_bind_group(),
                    UiBatchTex::Font => self.textures.font_bind_group(),
                    UiBatchTex::BrandLogo => self.textures.brand_logo_bind_group(),
                    UiBatchTex::TtfFont(key) => self
                        .ttf_fonts
                        .get(key)
                        .and_then(|gf| gf.bind_group.as_ref())
                        .unwrap_or_else(|| self.textures.font_bind_group()),
                    UiBatchTex::Image(path, pixel_art) => self.textures.get_bind_group_ex(
                        project_root,
                        pack,
                        Some(path.as_str()),
                        *pixel_art,
                        false,
                    ),
                };
                rpass.set_bind_group(1, bg, &[]);
                let end = batch.index_start + batch.index_count;
                rpass.draw_indexed(batch.index_start..end, 0, 0..1);
            }
        }
    }

    pub fn render_loading_overlay_to_png(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        world: &EngineWorld,
        width: u32,
        height: u32,
        state: &LoadingOverlayState<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        let target = self.create_offscreen_target(device, w, h);

        let bytes_per_pixel = 4u32;
        let unpadded_bytes_per_row = w * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flopr_loading_staging"),
            size: (padded_bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("flopr_loading_png_encoder"),
        });

        self.render_loading_overlay(device, queue, &mut encoder, &target.view, w, h, world, state);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        rx.recv()
            .map_err(|_| RenderError::BufferMap)?
            .map_err(|_| RenderError::BufferMap)?;

        let data = slice
            .get_mapped_range()
            .map_err(|_| RenderError::BufferMap)?;
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * h) as usize);
        for row in 0..h as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            pixels.extend_from_slice(&data[start..end]);
        }
        drop(data);
        staging.unmap();

        let mut png = Vec::new();
        PngEncoder::new(&mut png).write_image(
            &pixels,
            w,
            h,
            image::ExtendedColorType::Rgba8,
        )?;
        Ok(png)
    }
}

/// Computes 2D orthographic half-extents `(half_w, half_h)` for the active camera viewport `vp`.
///
/// INVARIANT: Must match `flopr_core::physics::EngineWorld::screen_to_world_2d` identically.
fn ortho2d_half_extents(
    world: &EngineWorld,
    cam: &Camera,
    zoom: f32,
    vp: [f32; 4],
) -> (f32, f32) {
    let z = zoom.max(0.05);
    let vp_w = vp[2].max(1.0);
    let vp_h = vp[3].max(1.0);
    let vp_aspect = vp_w / vp_h;
    let base_h = cam.virtual_height.filter(|&vh| vh > 1.0).unwrap_or(vp_h);
    match cam.aspect_mode {
        CameraAspectMode::Expand | CameraAspectMode::Fit => {
            let hh = (base_h * 0.5) / z;
            (hh * vp_aspect, hh)
        }
        CameraAspectMode::Cover => {
            let target_aspect = world.camera_target_aspect(cam);
            let base_w = cam
                .virtual_width
                .filter(|&vw| vw > 1.0)
                .unwrap_or(base_h * target_aspect);
            let cover_scale = (vp_w / base_w).max(vp_h / base_h).max(1e-4);
            ((vp_w / cover_scale * 0.5) / z, (vp_h / cover_scale * 0.5) / z)
        }
    }
}

/// Projects a 2D world-space `clip_rect` into target pixel scissor bounds clamped inside `vp`.
fn world_rect_to_scissor(
    view_proj: Mat4,
    rect: [f32; 4],
    vp: [f32; 4],
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let p0 = view_proj * Vec4::new(rect[0], rect[1], 0.0, 1.0);
    let p1 = view_proj * Vec4::new(rect[0] + rect[2], rect[1] + rect[3], 0.0, 1.0);
    if p0.w.abs() < 1e-6 || p1.w.abs() < 1e-6 {
        return None;
    }
    let ndc0 = p0.truncate() / p0.w;
    let ndc1 = p1.truncate() / p1.w;
    let wf = width as f32;
    let hf = height as f32;
    let px0 = vp[0] + (ndc0.x * 0.5 + 0.5) * vp[2];
    let px1 = vp[0] + (ndc1.x * 0.5 + 0.5) * vp[2];
    let py0 = vp[1] + (0.5 - ndc0.y * 0.5) * vp[3];
    let py1 = vp[1] + (0.5 - ndc1.y * 0.5) * vp[3];
    let vp_min_x = vp[0].floor().clamp(0.0, wf) as u32;
    let vp_min_y = vp[1].floor().clamp(0.0, hf) as u32;
    let vp_max_x = (vp[0] + vp[2]).ceil().clamp(0.0, wf) as u32;
    let vp_max_y = (vp[1] + vp[3]).ceil().clamp(0.0, hf) as u32;
    let min_x = (px0.min(px1).floor().clamp(0.0, wf) as u32).max(vp_min_x);
    let max_x = (px0.max(px1).ceil().clamp(0.0, wf) as u32).min(vp_max_x);
    let min_y = (py0.min(py1).floor().clamp(0.0, hf) as u32).max(vp_min_y);
    let max_y = (py0.max(py1).ceil().clamp(0.0, hf) as u32).min(vp_max_y);
    let sw = max_x.saturating_sub(min_x);
    let sh = max_y.saturating_sub(min_y);
    if sw == 0 || sh == 0 {
        None
    } else {
        Some((min_x, min_y, sw, sh))
    }
}

fn compute_camera(
    world: &EngineWorld,
    width: u32,
    height: u32,
    override_cam: Option<EditorCameraOverride>,
) -> (Mat4, [f32; 4], bool, [f32; 2], Option<Frustum2D>, [f32; 4]) {
    let full_vp = [0.0, 0.0, width as f32, height as f32];
    let aspect = width as f32 / height.max(1) as f32;
    let default_clear = world
        .active_camera()
        .map(|(_, c)| c.clear_color)
        .unwrap_or([0.08, 0.09, 0.12, 1.0]);

    if let Some(ov) = override_cam {
        return match ov {
            EditorCameraOverride::Ortho2D { center, zoom } => {
                let half_h = (height as f32 * 0.5) / zoom.max(0.05);
                let half_w = half_h * aspect;
                let proj = orthographic(
                    center[0] - half_w,
                    center[0] + half_w,
                    center[1] - half_h,
                    center[1] + half_h,
                    -1000.0,
                    1000.0,
                );
                let frustum = Frustum2D {
                    min: [center[0] - half_w, center[1] - half_h],
                    max: [center[0] + half_w, center[1] + half_h],
                };
                (proj, default_clear, false, center, Some(frustum), full_vp)
            }
            EditorCameraOverride::Orbit3D {
                target,
                yaw,
                pitch,
                distance,
            } => {
                let tgt = Vec3::from_array(target);
                let d = distance.max(0.5);
                let eye = tgt
                    + Vec3::new(
                        d * pitch.cos() * yaw.sin(),
                        d * pitch.sin(),
                        d * pitch.cos() * yaw.cos(),
                    );
                let view = look_at_mat4(eye, tgt, Vec3::Y);
                let proj = perspective(55.0_f32.to_radians(), aspect, 0.1, 500.0);
                (proj * view, default_clear, true, [0.0, 0.0], None, full_vp)
            }
            EditorCameraOverride::Fly3D {
                position,
                yaw,
                pitch,
            } => {
                let eye = Vec3::from_array(position);
                let fwd = Vec3::new(
                    -pitch.cos() * yaw.sin(),
                    -pitch.sin(),
                    -pitch.cos() * yaw.cos(),
                )
                .normalize_or_zero();
                let view = look_at_mat4(eye, eye + fwd, Vec3::Y);
                let proj = perspective(60.0_f32.to_radians(), aspect, 0.1, 500.0);
                (proj * view, default_clear, true, [0.0, 0.0], None, full_vp)
            }
        };
    }

    if let Some((tr, cam)) = world.active_camera() {
        return match cam.mode {
            CameraMode::Ortho2D { zoom } => {
                let vp = world.compute_camera_viewport_rect(width as f32, height as f32);
                let (half_w, half_h) = ortho2d_half_extents(world, &cam, zoom, vp);
                let cx = tr.position[0] + world.camera_shake_offset[0];
                let cy = tr.position[1] + world.camera_shake_offset[1];
                let proj = orthographic(
                    cx - half_w,
                    cx + half_w,
                    cy - half_h,
                    cy + half_h,
                    -1000.0,
                    1000.0,
                );
                let frustum = Frustum2D {
                    min: [cx - half_w, cy - half_h],
                    max: [cx + half_w, cy + half_h],
                };
                (proj, cam.clear_color, false, [cx, cy], Some(frustum), vp)
            }
            CameraMode::Perspective3D { fov_deg, target } => {
                let eye = Vec3::from_array(tr.position);
                let tgt = Vec3::from_array(target);
                let view = look_at_mat4(eye, tgt, Vec3::Y);
                let proj = perspective(fov_deg.to_radians(), aspect, 0.1, 500.0);
                (proj * view, cam.clear_color, true, [0.0, 0.0], None, full_vp)
            }
            CameraMode::Ortho3D {
                ortho_height,
                target,
            } => {
                let eye = Vec3::from_array(tr.position);
                let tgt = Vec3::from_array(target);
                let view = look_at_mat4(eye, tgt, Vec3::Y);
                let half_h = (ortho_height * 0.5).max(0.1);
                let half_w = half_h * aspect;
                let proj = orthographic(-half_w, half_w, -half_h, half_h, cam.near.max(0.02), cam.far.max(cam.near.max(0.02) + 1.0));
                (proj * view, cam.clear_color, true, [0.0, 0.0], None, full_vp)
            }
        };
    }

    match world.view_mode {
        ViewMode::Mode2D => {
            let half_h = height as f32 * 0.5;
            let half_w = half_h * aspect;
            let sx = world.camera_shake_offset[0];
            let sy = world.camera_shake_offset[1];
            let proj = orthographic(
                sx - half_w,
                sx + half_w,
                sy - half_h,
                sy + half_h,
                -1000.0,
                1000.0,
            );
            let frustum = Frustum2D {
                min: [sx - half_w, sy - half_h],
                max: [sx + half_w, sy + half_h],
            };
            (proj, default_clear, false, [sx, sy], Some(frustum), full_vp)
        }
        ViewMode::Mode3D => {
            let view = look_at_mat4(Vec3::new(6.0, 5.0, 8.0), Vec3::ZERO, Vec3::Y);
            let proj = perspective(55.0_f32.to_radians(), aspect, 0.1, 500.0);
            (proj * view, default_clear, true, [0.0, 0.0], None, full_vp)
        }
    }
}

enum DrawItem2D {
    Sprite {
        id: u64,
        entity: flopr_core::hecs::Entity,
        layer: i32,
        y_sort: Option<f32>,
        z: f32,
        model: Mat4,
    },
    TileMap {
        id: u64,
        entity: flopr_core::hecs::Entity,
        layer: i32,
        z: f32,
        model: Mat4,
    },
    Particles {
        id: u64,
        entity: flopr_core::hecs::Entity,
        layer: i32,
        z: f32,
        origin: [f32; 2],
    },
    Shape2D {
        id: u64,
        entity: flopr_core::hecs::Entity,
        layer: i32,
        z: f32,
        model: Mat4,
    },
}

impl DrawItem2D {
    fn sort_key(&self) -> (i32, u64) {
        match self {
            Self::Sprite { id, layer, .. }
            | Self::TileMap { id, layer, .. }
            | Self::Particles { id, layer, .. }
            | Self::Shape2D { id, layer, .. } => (*layer, *id),
        }
    }

    fn y_sort(&self) -> Option<f32> {
        match self {
            Self::Sprite { y_sort, .. } => *y_sort,
            Self::TileMap { .. } | Self::Particles { .. } | Self::Shape2D { .. } => None,
        }
    }

    fn z(&self) -> f32 {
        match self {
            Self::Sprite { z, .. }
            | Self::TileMap { z, .. }
            | Self::Particles { z, .. }
            | Self::Shape2D { z, .. } => *z,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_scene_batch(
    batches: &mut Vec<DrawBatch>,
    index_start: u32,
    index_count: u32,
    texture: Option<String>,
    pixel_art: bool,
    repeat: bool,
    blend_mode: BlendMode2D,
    clip_rect: Option<[f32; 4]>,
    shader: Option<String>,
) {
    if index_count == 0 {
        return;
    }
    let coalesce = batches.last().is_some_and(|last| {
        last.texture == texture
            && last.blend_mode == blend_mode
            && last.clip_rect == clip_rect
            && last.shader == shader
            && (texture.is_none() || (last.pixel_art == pixel_art && last.repeat == repeat))
            && last.index_start + last.index_count == index_start
    });
    if coalesce {
        if let Some(last) = batches.last_mut() {
            last.index_count += index_count;
        }
    } else {
        batches.push(DrawBatch {
            index_start,
            index_count,
            texture,
            pixel_art,
            repeat,
            blend_mode,
            clip_rect,
            shader,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn build_scene_geometry(
    world: &EngineWorld,
    width: u32,
    height: u32,
    options: &RenderOptions,
    is_3d: bool,
    cam_center: [f32; 2],
    frustum: Option<Frustum2D>,
    letterbox_clear: Option<[f32; 4]>,
    tilemap_cache: &mut TileMapChunkCache,
    textures: &mut TextureCache,
) -> (Vec<Vertex>, Vec<u32>, Vec<DrawBatch>) {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut batches: Vec<DrawBatch> = Vec::new();

    let base_start = indices.len() as u32;
    if let (Some(bg), Some(fr)) = (letterbox_clear, frustum) {
        push_quad(
            &mut vertices,
            &mut indices,
            [
                Vec3::new(fr.min[0], fr.min[1], -999.0),
                Vec3::new(fr.max[0], fr.min[1], -999.0),
                Vec3::new(fr.max[0], fr.max[1], -999.0),
                Vec3::new(fr.min[0], fr.max[1], -999.0),
            ],
            Vec3::Z,
            bg,
            0.0,
        );
    }
    if options.show_grid {
        if is_3d {
            push_grid_3d(&mut vertices, &mut indices);
        } else {
            push_grid_2d(&mut vertices, &mut indices);
        }
    }

    let mut meshes: Vec<(u64, Mat4, Mesh3D)> = Vec::new();
    let mut items_2d: Vec<DrawItem2D> = Vec::new();
    let mut colliders: Vec<(flopr_core::Transform, Collider2D)> = Vec::new();

    for (meta, sprite, shape2d, tilemap, particles, mesh, col) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&Sprite2D>,
            Option<&Shape2D>,
            Option<&TileMap2D>,
            Option<&ParticleEmitter2D>,
            Option<&Mesh3D>,
            Option<&Collider2D>,
        )>()
        .iter()
    {
        let col = col.filter(|_| options.show_colliders && !is_3d);
        let particles = particles.filter(|em| !em.particles.is_empty());
        if sprite.is_none()
            && shape2d.is_none()
            && tilemap.is_none()
            && particles.is_none()
            && mesh.is_none()
            && col.is_none()
        {
            continue;
        }
        if !world.is_entity_active_in_hierarchy(meta.id) {
            continue;
        }
        let Some(&entity) = world.id_to_entity.get(&meta.id) else {
            continue;
        };
        // Keep the original root scale signs and the full (possibly sheared)
        // child matrix without walking the same parent chain twice.
        let (model, wt) = if meta.parent.is_some_and(|id| world.id_to_entity.contains_key(&id)) {
            let model = world.world_matrix(meta.id);
            (model, flopr_core::Transform::from_matrix(model))
        } else {
            let wt = world.world_transform(meta.id);
            (wt.matrix(), wt)
        };
        if let Some(m) = mesh {
            meshes.push((meta.id, model, m.clone()));
        }
        if let Some(sp) = sprite {
            let parallax = if (sp.parallax_factor[0] - 1.0).abs() > 1e-4
                || (sp.parallax_factor[1] - 1.0).abs() > 1e-4
            {
                let dx = cam_center[0] * (1.0 - sp.parallax_factor[0]);
                let dy = cam_center[1] * (1.0 - sp.parallax_factor[1]);
                Mat4::from_translation(Vec3::new(dx, dy, 0.0)) * model
            } else {
                model
            };
            items_2d.push(DrawItem2D::Sprite {
                id: meta.id,
                entity,
                layer: sp.layer,
                y_sort: if sp.y_sort {
                    Some(wt.position[1] + sp.y_sort_offset * wt.scale[1])
                } else {
                    None
                },
                z: wt.position[2],
                model: parallax,
            });
        }
        if let Some(tm) = tilemap {
            items_2d.push(DrawItem2D::TileMap {
                id: meta.id,
                entity,
                layer: tm.layer,
                z: wt.position[2],
                model,
            });
        }
        if let Some(em) = particles {
            items_2d.push(DrawItem2D::Particles {
                id: meta.id,
                entity,
                layer: em.layer,
                z: wt.position[2],
                origin: [wt.position[0], wt.position[1]],
            });
        }
        if let Some(sh) = shape2d {
            items_2d.push(DrawItem2D::Shape2D {
                id: meta.id,
                entity,
                layer: sh.layer,
                z: wt.position[2],
                model,
            });
        }
        if let Some(c) = col {
            colliders.push((wt, *c));
        }
    }

    let mut selected_mesh_models: Vec<Mat4> = Vec::new();
    for (id, model, mesh) in meshes {
        let lit = if mesh.unlit { 0.0 } else { 1.0 };
        match mesh.kind {
            MeshKind::Plane => push_plane(&mut vertices, &mut indices, model, mesh.color, lit),
            MeshKind::Pyramid => push_pyramid(&mut vertices, &mut indices, model, mesh.color, lit),
            _ => push_cube(&mut vertices, &mut indices, model, mesh.color, lit),
        }
        if options.is_selected(id) {
            selected_mesh_models.push(model);
        }
    }

    let base_count = indices.len() as u32 - base_start;
    push_scene_batch(
        &mut batches,
        base_start,
        base_count,
        None,
        true,
        false,
        BlendMode2D::Alpha,
        None,
        None,
    );

    items_2d.sort_by(|a, b| {
        a.sort_key()
            .0
            .cmp(&b.sort_key().0)
            .then_with(|| match (a.y_sort(), b.y_sort()) {
                (Some(ya), Some(yb)) => yb
                    .partial_cmp(&ya)
                    .unwrap_or(std::cmp::Ordering::Equal),
                (None, Some(_)) => std::cmp::Ordering::Less,
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| {
                a.z()
                    .partial_cmp(&b.z())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.sort_key().1.cmp(&b.sort_key().1))
    });

    let mut selected_sprites: Vec<(Mat4, [f32; 2], [f32; 2])> = Vec::new();
    for item in &items_2d {
        match item {
            DrawItem2D::Sprite {
                id, entity, model, ..
            } => {
                let Ok(sprite) = world.ecs.get::<&Sprite2D>(*entity) else {
                    continue;
                };
                let tex_key = sprite.texture.clone().filter(|t| !t.trim().is_empty());
                let tex_size = if sprite.nine_slice.is_some() {
                    tex_key.as_deref().and_then(|tp| {
                        textures.texture_dimensions(
                            world.project_root.as_deref(),
                            world.asset_pack.as_deref(),
                            tp,
                        )
                    })
                } else {
                    None
                };
                let start = indices.len() as u32;
                push_sprite_quad(
                    &mut vertices,
                    &mut indices,
                    *model,
                    &sprite,
                    frustum,
                    tex_size,
                );
                let count = indices.len() as u32 - start;
                let repeat = (sprite.uv_scale[0] - 1.0).abs() > 1e-4
                    || (sprite.uv_scale[1] - 1.0).abs() > 1e-4
                    || sprite.uv_offset[0].abs() > 1e-4
                    || sprite.uv_offset[1].abs() > 1e-4;
                let shader_key = sprite.shader.clone().filter(|s| !s.trim().is_empty());
                push_scene_batch(
                    &mut batches,
                    start,
                    count,
                    tex_key,
                    sprite.pixel_art,
                    repeat,
                    sprite.blend_mode,
                    sprite.clip_rect,
                    shader_key,
                );
                if options.is_selected(*id) {
                    selected_sprites.push((*model, sprite.size, sprite.pivot));
                }
            }
            DrawItem2D::TileMap {
                id, entity, model, ..
            } => {
                let Ok(tilemap) = world.ecs.get::<&TileMap2D>(*entity) else {
                    continue;
                };
                let start = indices.len() as u32;
                tilemap_cache.push_tilemap_visible(
                    *id,
                    &mut vertices,
                    &mut indices,
                    *model,
                    &tilemap,
                    frustum,
                );
                let count = indices.len() as u32 - start;
                let tex_key = tilemap.tileset.clone().filter(|t| !t.trim().is_empty());
                push_scene_batch(
                    &mut batches,
                    start,
                    count,
                    tex_key,
                    tilemap.pixel_art,
                    false,
                    BlendMode2D::Alpha,
                    None,
                    None,
                );
                if options.is_selected(*id) && !tilemap.tiles.is_empty() {
                    let (mut min_c, mut max_c) = (i32::MAX, i32::MIN);
                    let (mut min_r, mut max_r) = (i32::MAX, i32::MIN);
                    for &(c, r) in tilemap.tiles.keys() {
                        min_c = min_c.min(c);
                        max_c = max_c.max(c);
                        min_r = min_r.min(r);
                        max_r = max_r.max(r);
                    }
                    let tw = tilemap.tile_size[0];
                    let th = tilemap.tile_size[1];
                    let cx = (min_c as f32 + max_c as f32 + 1.0) * 0.5 * tw;
                    let cy = (min_r as f32 + max_r as f32 + 1.0) * 0.5 * th;
                    let w_span = (max_c.abs_diff(min_c) as f32 + 1.0) * tw;
                    let h_span = (max_r.abs_diff(min_r) as f32 + 1.0) * th;
                    let sel_m = *model * Mat4::from_translation(Vec3::new(cx, cy, 0.0));
                    selected_sprites.push((sel_m, [w_span, h_span], [0.5, 0.5]));
                }
            }
            DrawItem2D::Particles {
                entity, z, origin, ..
            } => {
                let Ok(emitter) = world.ecs.get::<&ParticleEmitter2D>(*entity) else {
                    continue;
                };
                let start = indices.len() as u32;
                push_particle_quads(&mut vertices, &mut indices, *origin, *z, &emitter, frustum);
                let count = indices.len() as u32 - start;
                let tex_key = emitter.texture.clone().filter(|t| !t.trim().is_empty());
                push_scene_batch(
                    &mut batches,
                    start,
                    count,
                    tex_key,
                    emitter.pixel_art,
                    false,
                    emitter.blend_mode,
                    None,
                    None,
                );
            }
            DrawItem2D::Shape2D { entity, model, .. } => {
                let Ok(shape) = world.ecs.get::<&Shape2D>(*entity) else {
                    continue;
                };
                let start = indices.len() as u32;
                shape2d::push_shape2d_geometry(&mut vertices, &mut indices, *model, &shape);
                let count = indices.len() as u32 - start;
                push_scene_batch(
                    &mut batches,
                    start,
                    count,
                    None,
                    false,
                    false,
                    shape.blend_mode,
                    None,
                    None,
                );
            }
        }
    }

    let overlay_start = indices.len() as u32;
    for model in selected_mesh_models {
        push_wire_box_3d(
            &mut vertices,
            &mut indices,
            model,
            [1.0, 0.90, 0.25, 1.0],
            0.03,
        );
    }
    for (model, size, pivot) in selected_sprites {
        push_selection_rect_2d(
            &mut vertices,
            &mut indices,
            model,
            size,
            pivot,
            [1.0, 0.90, 0.25, 1.0],
        );
    }
    if options.show_colliders && !is_3d {
        for (tr, col) in colliders {
            let rot_rad = tr.rotation_deg[2].to_radians();
            let (sin, cos) = rot_rad.sin_cos();
            let ox = col.offset[0] * tr.scale[0];
            let oy = col.offset[1] * tr.scale[1];
            let cx = tr.position[0] + if rot_rad.abs() > 1e-4 { ox * cos - oy * sin } else { ox };
            let cy = tr.position[1] + if rot_rad.abs() > 1e-4 { ox * sin + oy * cos } else { oy };
            let color = if col.is_trigger {
                [1.0, 0.85, 0.20, 0.9]
            } else if col.is_static {
                [0.25, 0.85, 0.95, 0.85]
            } else {
                [0.35, 0.95, 0.45, 0.9]
            };
            match col.shape {
                ColliderShape2D::Box => {
                    let hw = col.half_extents[0] * tr.scale[0].abs();
                    let hh = col.half_extents[1] * tr.scale[1].abs();
                    if rot_rad.abs() > 1e-4 {
                        push_oriented_rect_outline_2d(
                            &mut vertices,
                            &mut indices,
                            [cx, cy],
                            [hw, hh],
                            cos,
                            sin,
                            1.5,
                            50.0,
                            color,
                        );
                    } else {
                        push_rect_outline_2d(
                            &mut vertices,
                            &mut indices,
                            [cx, cy],
                            [hw, hh],
                            1.5,
                            50.0,
                            color,
                        );
                    }
                }
                ColliderShape2D::Circle { radius } => {
                    let r = (radius * tr.scale[0].abs().max(tr.scale[1].abs())).max(0.5);
                    push_circle_outline_2d(&mut vertices, &mut indices, [cx, cy], r, 1.5, 50.0, color);
                }
            }
        }
    }
    if options.show_camera_bounds
        && !is_3d
        && let Some((tr, cam)) = world.active_camera()
        && let CameraMode::Ortho2D { zoom } = cam.mode
    {
        let vp = world.compute_camera_viewport_rect(width as f32, height as f32);
        let (half_w, half_h) = ortho2d_half_extents(world, &cam, zoom, vp);
        push_rect_outline_2d(
            &mut vertices,
            &mut indices,
            [tr.position[0], tr.position[1]],
            [half_w, half_h],
            2.0,
            60.0,
            [0.95, 0.95, 0.95, 0.55],
        );
    }
    let overlay_count = indices.len() as u32 - overlay_start;
    push_scene_batch(
        &mut batches,
        overlay_start,
        overlay_count,
        None,
        true,
        false,
        BlendMode2D::Alpha,
        None,
        None,
    );

    (vertices, indices, batches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flopr_core::{
        Camera, Collider2D, EntityData, PointLight2D, PostProcessSettings, UiAnchor, UiElement,
        UiKind, UiTextAlign,
    };
    use image::{ImageBuffer, Rgba};

    #[test]
    fn parented_sprite_and_extreme_tile_selection_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        let mut parent = EntityData::new_empty(0, "Pivot");
        parent.transform.position = [20.0, 0.0, 0.0];
        parent.transform.scale = [-2.0, 1.0, 1.0];
        let parent_id = world.spawn_from_data(parent);

        let mut child = EntityData::new_empty(0, "Child");
        child.parent = Some(parent_id);
        child.transform.position = [4.0, 0.0, 0.0];
        child.sprite = Some(Sprite2D {
            size: [4.0; 2],
            color: [1.0, 0.0, 0.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(child);

        let mut map = EntityData::new_empty(0, "Sparse map");
        let mut tiles = TileMap2D::default();
        tiles.tiles.insert((i32::MIN, i32::MIN), 0);
        tiles.tiles.insert((i32::MAX, i32::MAX), 1);
        map.tilemap = Some(tiles);
        let map_id = world.spawn_from_data(map);
        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                64,
                64,
                RenderOptions {
                    selected_entity_id: Some(map_id),
                    ..Default::default()
                },
            )
            .unwrap();
        let image = image::load_from_memory(&png).unwrap().to_rgba8();
        let child_pixel = image.get_pixel(44, 32).0;
        assert!(child_pixel[0] > 200 && child_pixel[1] < 40, "{child_pixel:?}");
        assert!(image.get_pixel(36, 32).0[0] < 100);
    }

    #[test]
    fn renders_textured_spritesheet_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let tex_path = std::env::temp_dir().join("flopr_test_sheet.png");
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(4, 2, |x, _| {
            if x < 2 {
                Rgba([255, 60, 60, 255])
            } else {
                Rgba([60, 255, 120, 255])
            }
        });
        img.save(&tex_path).unwrap();

        let mut world = EngineWorld::new();
        let mut ent = EntityData::new_empty(0, "Sprite");
        ent.sprite = Some(Sprite2D {
            size: [64.0, 64.0],
            texture: Some(tex_path.display().to_string()),
            sheet_grid: [2, 1],
            frame: 1,
            pixel_art: true,
            ..Default::default()
        });
        ent.collider2d = Some(Collider2D::default());
        world.spawn_from_data(ent);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                128,
                128,
                RenderOptions {
                    show_grid: true,
                    show_colliders: true,
                    show_camera_bounds: true,
                    show_ui: false,
                    selected_entity_id: Some(1),
                    ..Default::default()
                },
            )
            .unwrap();
        let _ = std::fs::remove_file(&tex_path);
        assert!(png.len() > 100);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn renders_tilemap_and_hud_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        let mut tm_ent = EntityData::new_empty(0, "Tiles");
        let mut tm = TileMap2D::default();
        tm.tiles.insert((0, 0), 0);
        tm.tiles.insert((1, 0), 1);
        tm_ent.tilemap = Some(tm);
        world.spawn_from_data(tm_ent);

        let mut lbl = EntityData::new_empty(0, "HudText");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [12.0, 12.0],
            size: [140.0, 24.0],
            kind: UiKind::Label {
                text: String::from("SCORE: 42"),
                font_size: 16.0,
                color: [1.0, 0.9, 0.3, 1.0],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let mut bar = EntityData::new_empty(0, "HpBar");
        bar.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [12.0, 40.0],
            size: [120.0, 14.0],
            kind: UiKind::ProgressBar {
                value: 75.0,
                max: 100.0,
                fill_color: [0.3, 0.9, 0.4, 1.0],
                bg_color: [0.2, 0.2, 0.25, 0.9],
                trail_value: None,
                trail_color: [0.95, 0.90, 0.78, 0.85],
                segments: 0,
                slant_deg: 0.0,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(bar);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                256,
                192,
                RenderOptions {
                    show_grid: true,
                    show_colliders: false,
                    show_camera_bounds: false,
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(png.len() > 200);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn renders_cyrillic_label_and_ui_image_offscreen() {
        assert_ne!(font::glyph_uv('П'), font::glyph_uv('?'));
        assert_ne!(font::glyph_uv('ё'), font::glyph_uv('?'));

        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let tex_path = std::env::temp_dir().join("flopr_test_ui_img.png");
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_fn(8, 8, |_, _| Rgba([220, 80, 120, 255]));
        img.save(&tex_path).unwrap();

        let mut world = EngineWorld::new();
        let mut lbl = EntityData::new_empty(0, "RusText");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 16.0],
            size: [200.0, 24.0],
            kind: UiKind::Label {
                text: String::from("СЧЁТ: 100"),
                font_size: 16.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let mut ui_img = EntityData::new_empty(0, "Heart");
        ui_img.ui = Some(UiElement {
            anchor: UiAnchor::TopRight,
            offset: [-16.0, 16.0],
            size: [32.0, 32.0],
            kind: UiKind::Image {
                texture: tex_path.display().to_string(),
                color: [1.0, 1.0, 1.0, 1.0],
                pixel_art: true,
                sheet_grid: [1, 1],
                frame: 0,
                nine_slice: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(ui_img);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                256,
                160,
                RenderOptions {
                    show_grid: false,
                    show_colliders: false,
                    show_camera_bounds: false,
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let _ = std::fs::remove_file(&tex_path);
        assert!(png.len() > 150);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn renders_particles_additive_and_ttf_hbox_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        let mut fx = EntityData::new_empty(0, "Sparks");
        fx.particles = Some(ParticleEmitter2D {
            blend_mode: BlendMode2D::Additive,
            ..Default::default()
        });
        let fx_id = world.spawn_from_data(fx);
        world.emit_particle_burst(fx_id, 10);
        world.step_physics(0.05);

        let mut box_ent = EntityData::new_empty(0, "TopBar");
        box_ent.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [8.0, 8.0],
            size: [240.0, 48.0],
            kind: UiKind::HBox {
                spacing: 8.0,
                padding: [6.0; 4],
                bg_color: [0.1, 0.12, 0.18, 0.85],
                align: flopr_core::UiAlign::Start,
                justify: flopr_core::UiAlign::Start,
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let box_id = world.spawn_from_data(box_ent);

        let mut lbl = EntityData::new_empty(0, "Title");
        lbl.parent = Some(box_id);
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [180.0, 28.0],
            kind: UiKind::Label {
                text: String::from("Привет, Flopr!"),
                font_size: 18.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: Some(String::from("system")),
                align: UiTextAlign::Center,
                wrap: true,
                visible_chars: Some(6),
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let mut bitmap_lbl = EntityData::new_empty(0, "WrappedBitmap");
        bitmap_lbl.ui = Some(UiElement {
            anchor: UiAnchor::BottomLeft,
            offset: [8.0, -48.0],
            size: [96.0, 40.0],
            kind: UiKind::Label {
                text: String::from("Длинный текст с переносом"),
                font_size: 12.0,
                color: [1.0, 1.0, 0.6, 1.0],
                font: None,
                align: UiTextAlign::Right,
                wrap: true,
                visible_chars: Some(10),
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(bitmap_lbl);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                256,
                160,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(png.len() > 150);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn stage4_lighting_postprocess_nineslice_clip_ysort_and_chunked_tilemap() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.light2d_ambient = Some([0.2, 0.2, 0.3, 1.0]);
        world.post_process = PostProcessSettings {
            bloom_intensity: 0.35,
            bloom_threshold: 0.7,
            vignette: 0.2,
            chromatic_aberration: 0.5,
            tint: [1.0, 0.98, 0.95, 1.0],
        };

        let mut cam_ent = EntityData::new_empty(0, "MainCam");
        cam_ent.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_height: Some(240.0),
            active: true,
            clear_color: [0.05, 0.06, 0.1, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(cam_ent);

        let mut tm_ent = EntityData::new_empty(0, "BigTileMap");
        let mut tm = TileMap2D {
            layer: -1,
            ..Default::default()
        };
        for r in 0..32 {
            for c in 0..32 {
                tm.tiles.insert((c, r), ((c + r) % 4) as u32);
            }
        }
        tm_ent.tilemap = Some(tm);
        world.spawn_from_data(tm_ent);

        let mut panel = EntityData::new_empty(0, "NinePanel");
        panel.transform.position = [-40.0, 0.0, 0.0];
        panel.sprite = Some(Sprite2D {
            size: [64.0, 48.0],
            color: [0.9, 0.8, 0.4, 1.0],
            nine_slice: Some([8.0, 8.0, 8.0, 8.0]),
            clip_rect: Some([-80.0, -40.0, 160.0, 80.0]),
            y_sort: true,
            ..Default::default()
        });
        world.spawn_from_data(panel);

        let mut top_actor = EntityData::new_empty(0, "TopActor");
        top_actor.transform.position = [10.0, 20.0, 0.0];
        top_actor.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            color: [0.2, 0.8, 1.0, 1.0],
            y_sort: true,
            ..Default::default()
        });
        world.spawn_from_data(top_actor);

        let mut bot_actor = EntityData::new_empty(0, "BottomActor");
        bot_actor.transform.position = [10.0, -10.0, 0.0];
        bot_actor.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            color: [1.0, 0.3, 0.3, 1.0],
            y_sort: true,
            ..Default::default()
        });
        world.spawn_from_data(bot_actor);

        let mut light = EntityData::new_empty(0, "Torch");
        light.transform.position = [0.0, 0.0, 0.0];
        light.light2d = Some(PointLight2D {
            color: [1.0, 0.85, 0.5],
            radius: 140.0,
            intensity: 1.5,
            enabled: true,
            ..Default::default()
        });
        world.spawn_from_data(light);

        let png1 = renderer
            .render_to_png(&device, &queue, &world, 256, 192, RenderOptions::default())
            .unwrap();
        assert!(png1.len() > 200);
        assert_eq!(&png1[..8], b"\x89PNG\r\n\x1a\n");

        world.elapsed += 0.1;
        let png2 = renderer
            .render_to_png(&device, &queue, &world, 256, 192, RenderOptions::default())
            .unwrap();
        assert!(png2.len() > 200);
        assert_eq!(&png2[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn stage5_ui_v2_widgets_and_rich_text_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        let mut slider = EntityData::new_empty(0, "Slider");
        slider.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 16.0],
            size: [180.0, 26.0],
            kind: flopr_core::UiKind::Slider {
                value: 0.6,
                min: 0.0,
                max: 1.0,
                track_color: [0.2, 0.2, 0.25, 1.0],
                fill_color: [0.3, 0.7, 1.0, 1.0],
                knob_color: [1.0, 1.0, 1.0, 1.0],
                event: String::new(),
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        let sid = world.spawn_from_data(slider);

        let mut toggle = EntityData::new_empty(0, "Toggle");
        toggle.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 52.0],
            size: [160.0, 26.0],
            kind: flopr_core::UiKind::Toggle {
                checked: true,
                label: String::from("Enabled"),
                font_size: 16.0,
                box_color: [0.2, 0.2, 0.25, 1.0],
                check_color: [0.3, 0.9, 0.4, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::new(),
                font: None,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(toggle);

        let mut input = EntityData::new_empty(0, "Input");
        input.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 88.0],
            size: [200.0, 30.0],
            kind: flopr_core::UiKind::TextInput {
                text: String::from("Hero"),
                placeholder: String::from("Name"),
                font_size: 16.0,
                bg_color: [0.12, 0.14, 0.18, 1.0],
                border_color: [0.4, 0.6, 0.9, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::new(),
                font: None,
                max_len: 32,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(input);

        let mut rich = EntityData::new_empty(0, "RichLbl");
        rich.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [16.0, 128.0],
            size: [220.0, 28.0],
            kind: flopr_core::UiKind::Label {
                text: String::from("HP: [color=#ff4040]99[/color] [color=gold]OK[/color]"),
                font_size: 14.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(rich);
        world.focused_ui_id = Some(sid);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                256,
                192,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(png.len() > 150);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn block1_shader_params_ui_scissor_rich_wrap_and_ui_nineslice_offscreen() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let dir = std::env::temp_dir().join("flopr_render_block1_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();

        let wgsl = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
};
@group(0) @binding(0)
var<uniform> camera: CameraUniform;
@group(1) @binding(0)
var diffuse_tex: texture_2d<f32>;
@group(1) @binding(1)
var diffuse_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) lit: f32,
    @location(4) uv: vec2<f32>,
    @location(5) shader_params: vec4<f32>,
};
struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) shader_params: vec4<f32>,
};
@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    out.shader_params = in.shader_params;
    return out;
}
@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(diffuse_tex, diffuse_sampler, in.uv);
    return vec4<f32>(mix(tex.rgb * in.color.rgb, vec3<f32>(1.0, 1.0, 1.0), in.shader_params.x), tex.a * in.color.a);
}
"#;
        std::fs::write(dir.join("assets/flash.wgsl"), wgsl).unwrap();

        let sheet: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(16, 8, |x, _| {
            if x < 8 {
                Rgba([220, 60, 60, 255])
            } else {
                Rgba([60, 180, 240, 255])
            }
        });
        sheet.save(dir.join("assets/ui_sheet.png")).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut sp = EntityData::new_empty(0, "FlashingSprite");
        sp.sprite = Some(Sprite2D {
            size: [64.0, 64.0],
            shader: Some(String::from("assets/flash.wgsl")),
            shader_params: [0.75, 0.0, 0.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(sp);

        let mut scroll = EntityData::new_empty(0, "ScrollBox");
        scroll.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [8.0, 8.0],
            size: [140.0, 48.0],
            kind: UiKind::ScrollContainer {
                scroll_y: 12.0,
                content_height: 160.0,
                spacing: 4.0,
                padding: [4.0; 4],
                bg_color: [0.1, 0.12, 0.18, 0.85],
            },
            layer: 0,
            visible: true,
            ..Default::default()
        });
        let scroll_id = world.spawn_from_data(scroll);

        let mut rich_ttf = EntityData::new_empty(0, "RichTtf");
        rich_ttf.parent = Some(scroll_id);
        rich_ttf.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [120.0, 32.0],
            kind: UiKind::Label {
                text: String::from("Hello [color=gold]World[/color] wrapped line"),
                font_size: 14.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: Some(String::from("system")),
                align: UiTextAlign::Center,
                wrap: true,
                visible_chars: Some(15),
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(rich_ttf);

        let mut rich_bmp = EntityData::new_empty(0, "RichBmp");
        rich_bmp.parent = Some(scroll_id);
        rich_bmp.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [0.0, 0.0],
            size: [120.0, 40.0],
            kind: UiKind::Label {
                text: String::from("[color=#40ff80]HP[/color] [color=red]99[/color] extra"),
                font_size: 10.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: None,
                align: UiTextAlign::Right,
                wrap: true,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(rich_bmp);

        let mut ui_img = EntityData::new_empty(0, "UiSheetImg");
        ui_img.ui = Some(UiElement {
            anchor: UiAnchor::TopRight,
            offset: [-8.0, 8.0],
            size: [48.0, 32.0],
            kind: UiKind::Image {
                texture: String::from("assets/ui_sheet.png"),
                color: [1.0, 1.0, 1.0, 1.0],
                pixel_art: true,
                sheet_grid: [2, 1],
                frame: 1,
                nine_slice: Some([4.0, 4.0, 4.0, 4.0]),
            },
            layer: 2,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(ui_img);

        let mut ui_btn = EntityData::new_empty(0, "TexBtn");
        ui_btn.ui = Some(UiElement {
            anchor: UiAnchor::BottomLeft,
            offset: [8.0, -8.0],
            size: [110.0, 32.0],
            kind: UiKind::Button {
                text: String::from("GO"),
                font_size: 14.0,
                color: [0.8, 0.8, 0.9, 1.0],
                hover_color: [1.0, 1.0, 1.0, 1.0],
                text_color: [1.0, 1.0, 1.0, 1.0],
                event: String::from("go"),
                font: None,
                texture: Some(String::from("assets/ui_sheet.png")),
                pixel_art: true,
                nine_slice: Some([4.0, 4.0, 4.0, 4.0]),
                corner_radius: 0.0,
                border_color: [0.0; 4],
                border_width: 0.0,
                pressed_color: None,
            },
            layer: 2,
            visible: true,
            ..Default::default()
        });
        let btn_id = world.spawn_from_data(ui_btn);
        world.focused_ui_id = Some(btn_id);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                256,
                192,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(png.len() > 200);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn block3_subrect_font_upload_and_scene_generation_cache_clear() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        let mut tm_ent = EntityData::new_empty(0, "Map");
        let mut tm = TileMap2D::default();
        tm.tiles.insert((0, 0), 0);
        tm_ent.tilemap = Some(tm);
        let tm_id = world.spawn_from_data(tm_ent);

        let mut lbl = EntityData::new_empty(0, "DynText");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [10.0, 10.0],
            size: [180.0, 28.0],
            kind: UiKind::Label {
                text: String::from("ABC"),
                font_size: 16.0,
                color: [1.0; 4],
                font: None,
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        let lbl_id = world.spawn_from_data(lbl);

        let png1 = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                160,
                120,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(&png1[..8], b"\x89PNG\r\n\x1a\n");

        if let Some(mut ent) = world.get_entity_data(lbl_id) {
            if let Some(ui) = &mut ent.ui {
                if let UiKind::Label { text, .. } = &mut ui.kind {
                    *text = String::from("XYZ123");
                }
            }
            let _ = world.update_entity_data(ent);
        }
        if let Some(mut ent) = world.get_entity_data(tm_id) {
            if let Some(t) = &mut ent.tilemap {
                t.tiles.insert((2, 1), 2);
            }
            let _ = world.update_entity_data(ent);
        }
        world.scene_generation += 1;

        let png2 = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                160,
                120,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(&png2[..8], b"\x89PNG\r\n\x1a\n");
        renderer.clear_all_caches();
    }

    #[test]
    fn srgb_to_linear_and_fit_letterbox_ui_polish_offscreen() {
        assert_eq!(types::srgb_to_linear(0.0), 0.0);
        assert!((types::srgb_to_linear(1.0) - 1.0).abs() < 1e-5);
        assert!((types::srgb_to_linear(0.5) - 0.21404114).abs() < 1e-4);
        let lin_rgba = types::srgb_rgba_to_linear([0.5, 0.0, 1.0, 0.4]);
        assert!((lin_rgba[0] - 0.21404114).abs() < 1e-4);
        assert_eq!(lin_rgba[3], 0.4);

        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let off = renderer.create_offscreen_target(&device, 64, 64);
        drop(off.unorm_view);

        let mut world = EngineWorld::new();
        let mut cam = EntityData::new_empty(0, "FitCam");
        cam.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_width: Some(160.0),
            virtual_height: Some(90.0),
            aspect_mode: CameraAspectMode::Fit,
            active: true,
            clear_color: [0.25, 0.65, 0.90, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut prop = EntityData::new_empty(0, "PivotProp");
        prop.transform.position = [0.0, -10.0, 0.0];
        prop.sprite = Some(Sprite2D {
            size: [24.0, 32.0],
            pivot: [0.5, 0.0],
            color: [0.9, 0.3, 0.2, 1.0],
            y_sort: true,
            y_sort_offset: -4.0,
            ..Default::default()
        });
        world.spawn_from_data(prop);

        let mut panel = EntityData::new_empty(0, "Card");
        panel.ui = Some(UiElement {
            anchor: UiAnchor::BottomLeft,
            offset: [8.0, -8.0],
            size: [140.0, 36.0],
            kind: UiKind::Panel {
                color: [0.15, 0.18, 0.25, 0.92],
                border_color: [0.8, 0.85, 0.95, 1.0],
                border_width: 2.0,
                corner_radius: 8.0,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                shadow_color: Some([0.0, 0.0, 0.0, 0.5]),
                shadow_offset: [2.0, 3.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            layer: 0,
            visible: true,
            show_focus_ring: false,
            focus_color: None,
            ui_scale: 1.0,
            transition_ms: 0,
            ..Default::default()
        });
        world.spawn_from_data(panel);

        let mut lbl = EntityData::new_empty(0, "Title");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::BottomLeft,
            offset: [14.0, -24.0],
            size: [120.0, 20.0],
            kind: UiKind::Label {
                text: String::from("Menu"),
                font_size: 14.0,
                color: [1.0; 4],
                font: Some(String::from("system")),
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: Some([0.0, 0.0, 0.0, 0.8]),
                shadow_offset: [1.0, 1.0],
                outline_color: None,
                outline_width: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let mut btn = EntityData::new_empty(0, "StartBtn");
        btn.ui = Some(UiElement {
            anchor: UiAnchor::BottomRight,
            offset: [-8.0, -8.0],
            size: [100.0, 28.0],
            kind: UiKind::Button {
                text: String::from("GO"),
                font_size: 14.0,
                color: [0.3, 0.5, 0.8, 1.0],
                hover_color: [0.4, 0.6, 0.9, 1.0],
                text_color: [1.0; 4],
                event: String::from("go"),
                font: None,
                texture: None,
                pixel_art: true,
                nine_slice: None,
                corner_radius: 6.0,
                border_color: [1.0; 4],
                border_width: 1.5,
                pressed_color: Some([0.1, 0.2, 0.4, 1.0]),
            },
            layer: 2,
            visible: true,
            show_focus_ring: false,
            focus_color: None,
            ui_scale: 1.0,
            transition_ms: 0,
            ..Default::default()
        });
        let btn_id = world.spawn_from_data(btn);
        world.focused_ui_id = Some(btn_id);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                320,
                120,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        let left_bar = decoded.get_pixel(4, 60);
        assert_eq!(left_bar.0, [0, 0, 0, 255]);
        let sky_center = decoded.get_pixel(160, 10);
        assert!(sky_center.0[2] > 100);
    }

    #[test]
    fn ui_fade_changes_rendered_pixels_and_hides_after_exit() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.viewport_size = [128, 128];
        world.playing = true;
        let mut panel = EntityData::new_empty(0, "Fade");
        panel.ui = Some(UiElement {
            anchor: UiAnchor::Center,
            offset: [0.0, 0.0],
            size: [120.0, 120.0],
            transition_ms: 200,
            kind: UiKind::VBox {
                spacing: 0.0,
                padding: [0.0; 4],
                bg_color: [1.0; 4],
                align: Default::default(),
                justify: Default::default(),
            },
            ..Default::default()
        });
        let id = world.spawn_from_data(panel);
        let mut sample = |world: &EngineWorld| {
            let png = renderer
                .render_to_png(
                    &device,
                    &queue,
                    world,
                    128,
                    128,
                    RenderOptions {
                        show_ui: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            image::load_from_memory(&png)
                .unwrap()
                .to_rgba8()
                .get_pixel(64, 64)[0]
        };
        let dark = sample(&world);
        world.step_physics(0.1);
        let middle = sample(&world);
        world.step_physics(0.1);
        let bright = sample(&world);
        assert!(dark < middle && middle < bright, "{dark} {middle} {bright}");
        world.set_ui_visible_by_id(id, false);
        world.step_physics(0.1);
        assert_eq!(sample(&world), middle);
        world.step_physics(0.1);
        assert_eq!(sample(&world), dark);
    }

    #[test]
    fn loading_overlay_renders_cleanly_headless() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let world = EngineWorld::new();
        let cfg = flopr_core::StartupConfig::default();
        let state = LoadingOverlayState {
            config: &cfg,
            title: "Flopr",
            stage_label: "Preparing textures...",
            progress: 0.65,
            elapsed: 0.35,
            overlay_alpha: 1.0,
            clear_background: true,
        };
        let png = renderer
            .render_loading_overlay_to_png(&device, &queue, &world, 640, 360, &state)
            .unwrap();
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        let corner = decoded.get_pixel(8, 8).0;
        assert_eq!(corner[3], 255);
        assert!(corner[0] < 35 && corner[1] < 35 && corner[2] < 45);
        let center = decoded.get_pixel(320, 158).0;
        assert!(center[0] > corner[0] || center[1] > corner[1] || center[2] > corner[2]);
    }

    #[test]
    fn loading_overlay_all_animation_styles_render_headless() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let world = EngineWorld::new();
        for style in [
            flopr_core::StartupAnimationStyle::MorphingEmblem,
            flopr_core::StartupAnimationStyle::MinimalSweep,
            flopr_core::StartupAnimationStyle::CinematicFade,
            flopr_core::StartupAnimationStyle::None,
        ] {
            for logo_mode in [
                flopr_core::StartupLogoMode::EngineLogo,
                flopr_core::StartupLogoMode::None,
            ] {
                let mut cfg = flopr_core::StartupConfig::default();
                cfg.animation_style = style;
                cfg.logo_mode = logo_mode;
                cfg.subtitle = Some(String::from("Initializing"));
                let state = LoadingOverlayState {
                    config: &cfg,
                    title: "Flopr",
                    stage_label: "Loading...",
                    progress: 0.42,
                    elapsed: 0.75,
                    overlay_alpha: 1.0,
                    clear_background: true,
                };
                let png = renderer
                    .render_loading_overlay_to_png(&device, &queue, &world, 640, 360, &state)
                    .unwrap();
                let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
                assert_eq!(decoded.dimensions(), (640, 360));
                let first = decoded.get_pixel(0, 0).0;
                let has_variation = decoded.pixels().any(|p| p.0 != first);
                assert!(
                    has_variation,
                    "expected non-blank frame for {style:?} / {logo_mode:?}"
                );
            }
        }
    }

    #[test]
    fn stage_c_spotlight_hdr_bloom_and_transition_overlay() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };

        let mut world = EngineWorld::new();
        world.light2d_ambient = Some([0.05, 0.05, 0.05, 1.0]);
        let mut cam = EntityData::new_empty(0, "Cam");
        cam.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_height: Some(200.0),
            active: true,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut floor = EntityData::new_empty(0, "Floor");
        floor.sprite = Some(Sprite2D {
            size: [200.0, 200.0],
            color: [1.0, 1.0, 1.0, 1.0],
            layer: -1,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut spot = EntityData::new_empty(0, "Spot");
        spot.light2d = Some(PointLight2D {
            color: [1.0, 1.0, 1.0],
            intensity: 1.8,
            radius: 90.0,
            enabled: true,
            cone_angle_deg: 50.0,
            direction_deg: 0.0,
            cone_softness: 0.1,
        });
        world.spawn_from_data(spot);

        let spot_png = renderer
            .render_to_png(&device, &queue, &world, 200, 200, RenderOptions::default())
            .unwrap();
        let spot_img = image::load_from_memory(&spot_png).unwrap().to_rgba8();
        let inside_cone = spot_img.get_pixel(135, 100).0;
        let behind_cone = spot_img.get_pixel(65, 100).0;
        assert!(
            inside_cone[0] > behind_cone[0].saturating_add(40),
            "inside={inside_cone:?} behind={behind_cone:?}"
        );

        let mut bloom_world = EngineWorld::new();
        let mut bcam = EntityData::new_empty(0, "BCam");
        bcam.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_height: Some(200.0),
            active: true,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        });
        bloom_world.spawn_from_data(bcam);

        let mut bright = EntityData::new_empty(0, "Bright");
        bright.sprite = Some(Sprite2D {
            size: [16.0, 16.0],
            color: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        });
        bloom_world.spawn_from_data(bright);

        let no_bloom_png = renderer
            .render_to_png(&device, &queue, &bloom_world, 200, 200, RenderOptions::default())
            .unwrap();
        let no_bloom_img = image::load_from_memory(&no_bloom_png).unwrap().to_rgba8();
        let halo_off = no_bloom_img.get_pixel(114, 100).0;
        assert!(halo_off[0] <= 5, "halo_off={halo_off:?}");

        bloom_world.post_process = PostProcessSettings {
            bloom_intensity: 1.5,
            bloom_threshold: 0.5,
            ..Default::default()
        };
        let bloom_png = renderer
            .render_to_png(&device, &queue, &bloom_world, 200, 200, RenderOptions::default())
            .unwrap();
        let bloom_img = image::load_from_memory(&bloom_png).unwrap().to_rgba8();
        let halo_on = bloom_img.get_pixel(114, 100).0;
        assert!(halo_on[0] > 15, "halo_on={halo_on:?}");

        bloom_world.start_scene_transition(
            String::from("scenes/next.ron"),
            1.0,
            [0.9, 0.1, 0.1, 1.0],
        );
        let _ = bloom_world.step_scene_transition(0.5);
        let fade_png = renderer
            .render_to_png(
                &device,
                &queue,
                &bloom_world,
                200,
                200,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let fade_img = image::load_from_memory(&fade_png).unwrap().to_rgba8();
        let corner = fade_img.get_pixel(4, 4).0;
        assert!(corner[0] > 180 && corner[1] < 50 && corner[2] < 50, "corner={corner:?}");
    }

    #[test]
    fn stage_c_builtin_shaders_and_label_outline() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let tex_path = std::env::temp_dir().join("flopr_stage_c_builtin_shader_tex.png");
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(8, 8, |x, y| {
            if (2..6).contains(&x) && (2..6).contains(&y) {
                Rgba([230, 30, 30, 255])
            } else {
                Rgba([0, 0, 0, 0])
            }
        });
        img.save(&tex_path).unwrap();

        let mut world = EngineWorld::new();
        let mut cam = EntityData::new_empty(0, "Cam");
        cam.camera = Some(Camera {
            mode: CameraMode::Ortho2D { zoom: 1.0 },
            virtual_height: Some(128.0),
            active: true,
            clear_color: [0.08, 0.08, 0.1, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut flash_ent = EntityData::new_empty(0, "Flash");
        flash_ent.transform.position = [-36.0, 0.0, 0.0];
        flash_ent.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            texture: Some(tex_path.display().to_string()),
            pixel_art: true,
            shader: Some(String::from("builtin:flash")),
            shader_params: [1.0, 1.0, 1.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(flash_ent);

        let mut outline_ent = EntityData::new_empty(0, "Outline");
        outline_ent.transform.position = [0.0, 0.0, 0.0];
        outline_ent.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            texture: Some(tex_path.display().to_string()),
            pixel_art: true,
            shader: Some(String::from("builtin:outline")),
            shader_params: [0.0, 1.0, 0.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(outline_ent);

        let mut swap_ent = EntityData::new_empty(0, "Swap");
        swap_ent.transform.position = [36.0, 0.0, 0.0];
        swap_ent.sprite = Some(Sprite2D {
            size: [24.0, 24.0],
            texture: Some(tex_path.display().to_string()),
            pixel_art: true,
            shader: Some(String::from("builtin:palette_swap")),
            shader_params: [0.0, 0.66, 0.15, 0.0],
            ..Default::default()
        });
        world.spawn_from_data(swap_ent);

        let mut lbl = EntityData::new_empty(0, "OutlinedLabel");
        lbl.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [12.0, 8.0],
            size: [100.0, 32.0],
            kind: UiKind::Label {
                text: String::from("HI"),
                font_size: 20.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: Some(String::from("system")),
                align: UiTextAlign::Left,
                wrap: false,
                visible_chars: None,
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: Some([0.0, 0.0, 1.0, 1.0]),
                outline_width: 2.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(lbl);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                128,
                128,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let _ = std::fs::remove_file(&tex_path);
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();

        let flash_px = decoded.get_pixel(28, 64).0;
        assert!(
            flash_px[0] > 220 && flash_px[1] > 220 && flash_px[2] > 220,
            "flash_px={flash_px:?}"
        );

        let outline_edge = decoded.get_pixel(56, 64).0;
        assert!(
            outline_edge[1] > outline_edge[0].saturating_add(80),
            "outline_edge={outline_edge:?}"
        );

        let swap_px = decoded.get_pixel(100, 64).0;
        assert!(
            swap_px[2] > swap_px[0].saturating_add(80),
            "swap_px={swap_px:?}"
        );

        let mut has_blue_outline = false;
        for y in 4..44 {
            for x in 8..60 {
                let p = decoded.get_pixel(x, y).0;
                if p[2] > 180 && p[0] < 60 && p[1] < 60 {
                    has_blue_outline = true;
                }
            }
        }
        assert!(has_blue_outline);
    }

    #[test]
    fn render_3d_pbr_shadows_sky_and_2d_isolation() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut legacy_2d = flopr_core::EntityData::new_empty(0, "Big2DBackground");
        legacy_2d.sprite = Some(Sprite2D {
            size: [1280.0, 720.0],
            color: [1.0, 0.0, 1.0, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(legacy_2d);

        let mut cam = flopr_core::EntityData::new_empty(0, "Cam3D");
        cam.transform.position = [4.0, 3.0, 6.0];
        cam.camera = Some(Camera {
            mode: CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.6, 0.0],
            },
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut floor = flopr_core::EntityData::new_empty(0, "Floor");
        floor.transform.scale = [12.0, 1.0, 12.0];
        floor.mesh = Some(Mesh3D {
            kind: MeshKind::Plane,
            ..Default::default()
        });
        floor.material3d = Some(flopr_core::Material3D {
            base_color: [0.35, 0.38, 0.42, 1.0],
            roughness: 0.7,
            ..Default::default()
        });
        world.spawn_from_data(floor);

        let mut sphere = flopr_core::EntityData::new_empty(0, "HeroSphere");
        sphere.transform.position = [0.0, 1.0, 0.0];
        sphere.mesh = Some(Mesh3D {
            kind: MeshKind::Sphere,
            ..Default::default()
        });
        sphere.material3d = Some(flopr_core::Material3D {
            base_color: [0.92, 0.42, 0.18, 1.0],
            metallic: 0.35,
            roughness: 0.25,
            ..Default::default()
        });
        world.spawn_from_data(sphere);

        let mut pt = flopr_core::EntityData::new_empty(0, "FillLight");
        pt.transform.position = [-2.5, 2.5, 2.5];
        pt.light3d = Some(flopr_core::Light3D {
            kind: flopr_core::LightKind3D::Point { range: 12.0 },
            color: [0.4, 0.7, 1.0],
            intensity: 4.0,
            ..Default::default()
        });
        world.spawn_from_data(pt);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                320,
                240,
                RenderOptions {
                    show_grid: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (320, 240));
        let top_px = img.get_pixel(160, 12).0;
        assert!(top_px[2] > top_px[0] || top_px[1] > 40, "sky pixel={top_px:?}");
        let mut has_orange = false;
        let mut has_magenta = false;
        for px in img.pixels() {
            if px[0] > 140 && px[1] > 50 && px[2] < 120 {
                has_orange = true;
            }
            if px[0] > 220 && px[1] < 20 && px[2] > 220 {
                has_magenta = true;
            }
        }
        assert!(has_orange);
        assert!(!has_magenta);
    }

    #[test]
    fn renders_stylized_toon_rim_3d_chamfered_ui_and_screen_overlay() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode3D;

        let mut cam = flopr_core::EntityData::new_empty(0, "Cam");
        cam.transform.position = [0.0, 1.2, 4.5];
        cam.camera = Some(flopr_core::Camera {
            mode: flopr_core::CameraMode::Perspective3D {
                fov_deg: 55.0,
                target: [0.0, 0.8, 0.0],
            },
            active: true,
            ..Default::default()
        });
        world.spawn_from_data(cam);

        let mut hero = flopr_core::EntityData::new_empty(0, "ToonHero");
        hero.transform.position = [0.0, 0.8, 0.0];
        hero.mesh = Some(flopr_core::Mesh3D {
            kind: flopr_core::MeshKind::Sphere,
            ..Default::default()
        });
        hero.material3d = Some(flopr_core::Material3D {
            base_color: [0.9, 0.45, 0.2, 1.0],
            roughness: 0.4,
            toon_steps: 3,
            rim_strength: 0.9,
            rim_color: [0.25, 0.85, 1.0],
            ..Default::default()
        });
        world.spawn_from_data(hero);

        let mut panel = flopr_core::EntityData::new_empty(0, "ChamferCard");
        panel.ui = Some(UiElement {
            anchor: UiAnchor::Center,
            offset: [0.0, 0.0],
            size: [140.0, 64.0],
            ui_scale: 0.9,
            kind: UiKind::Panel {
                color: [0.2, 0.25, 0.35, 0.92],
                border_color: [0.8, 0.85, 0.95, 1.0],
                border_width: 2.0,
                corner_radius: 0.0,
                texture: None,
                pixel_art: false,
                nine_slice: None,
                shadow_color: Some([0.0, 0.0, 0.0, 0.4]),
                shadow_offset: [2.0, 3.0],
                gradient_bottom_color: Some([0.08, 0.12, 0.2, 0.96]),
                chamfer: 10.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(panel);

        world.screen_overlay.letterbox_to(0.12, 0.0, [0.0, 0.0, 0.0, 1.0]);
        world.screen_overlay.fade_to(0.25, 0.0, [0.05, 0.08, 0.15, 1.0]);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                320,
                200,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (320, 200));
        let top_bar = img.get_pixel(160, 4).0;
        assert!(top_bar[0] < 35 && top_bar[1] < 35 && top_bar[2] < 45, "top_bar={top_bar:?}");
        let center_px = img.get_pixel(160, 100).0;
        assert!(center_px[2] > center_px[0], "panel center={center_px:?}");
    }

    #[test]
    fn nine_slice_preserves_texel_borders_on_large_panels() {
        let Ok((device, queue, mut renderer)) = SceneRenderer::new_headless() else {
            return;
        };
        let dir = std::env::temp_dir().join("flopr_render_nineslice_uv_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();

        let frame: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(24, 24, |px, py| {
            if !(6..18).contains(&px) || !(6..18).contains(&py) {
                Rgba([235, 40, 30, 255])
            } else {
                Rgba([25, 70, 230, 255])
            }
        });
        frame.save(dir.join("assets/frame24.png")).unwrap();

        let mut world = EngineWorld::new();
        world.project_root = Some(dir.clone());

        let mut panel = EntityData::new_empty(0, "BigNinePanel");
        panel.ui = Some(UiElement {
            anchor: UiAnchor::TopLeft,
            offset: [20.0, 20.0],
            size: [280.0, 160.0],
            kind: UiKind::Panel {
                color: [1.0, 1.0, 1.0, 1.0],
                border_color: [0.0; 4],
                border_width: 0.0,
                corner_radius: 0.0,
                texture: Some(String::from("assets/frame24.png")),
                pixel_art: true,
                nine_slice: Some([6.0, 6.0, 6.0, 6.0]),
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                gradient_bottom_color: None,
                chamfer: 0.0,
            },
            layer: 1,
            visible: true,
            ..Default::default()
        });
        world.spawn_from_data(panel);

        let png = renderer
            .render_to_png(
                &device,
                &queue,
                &world,
                320,
                200,
                RenderOptions {
                    show_ui: true,
                    ..Default::default()
                },
            )
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        let border_px = img.get_pixel(22, 22).0;
        let center_px = img.get_pixel(160, 100).0;
        let inner_near_edge_px = img.get_pixel(40, 100).0;
        assert!(
            border_px[0] > 180 && border_px[2] < 80,
            "border should stay red: {border_px:?}"
        );
        assert!(
            center_px[2] > 180 && center_px[0] < 80,
            "center should stay blue without border bleed: {center_px:?}"
        );
        assert!(
            inner_near_edge_px[2] > 180 && inner_near_edge_px[0] < 80,
            "interior 20px from edge should be pure blue (no stretched border): {inner_near_edge_px:?}"
        );
    }
}
