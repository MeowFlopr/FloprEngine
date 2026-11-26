use crate::types::Vertex;
use flopr_core::{BlendMode2D, EngineWorld};
use std::collections::HashMap;

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    target_format: wgpu::TextureFormat,
    depth_write_enabled: Option<bool>,
    depth_compare: Option<wgpu::CompareFunction>,
    blend: wgpu::BlendState,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(Vertex::layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled,
            depth_compare,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn additive_blend_state() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

#[derive(Default)]
pub(crate) struct ShaderCache {
    entries: HashMap<(String, bool), Option<wgpu::RenderPipeline>>,
}

impl ShaderCache {
    pub fn ensure_loaded(
        &mut self,
        device: &wgpu::Device,
        pipeline_layout: &wgpu::PipelineLayout,
        target_format: wgpu::TextureFormat,
        world: &EngineWorld,
        shader_path: &str,
        blend_mode: BlendMode2D,
    ) {
        let trimmed = shader_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let is_add = blend_mode == BlendMode2D::Additive;
        let key = (trimmed.to_string(), is_add);
        if self.entries.contains_key(&key) {
            return;
        }
        let Ok(src) = world.read_project_string(trimmed) else {
            self.entries.insert(key, None);
            return;
        };
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(trimmed),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        let blend = if is_add {
            additive_blend_state()
        } else {
            wgpu::BlendState::ALPHA_BLENDING
        };
        let pipeline = create_render_pipeline(
            device,
            &module,
            pipeline_layout,
            target_format,
            Some(false),
            Some(wgpu::CompareFunction::Always),
            blend,
            trimmed,
        );
        let err = pollster::block_on(scope.pop());
        if err.is_some() {
            self.entries.insert(key, None);
        } else {
            self.entries.insert(key, Some(pipeline));
        }
    }

    pub fn get(&self, shader_path: &str, blend_mode: BlendMode2D) -> Option<&wgpu::RenderPipeline> {
        let trimmed = shader_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let is_add = blend_mode == BlendMode2D::Additive;
        self.entries
            .get(&(trimmed.to_string(), is_add))
            .and_then(|o| o.as_ref())
    }

    pub fn invalidate(&mut self, path: &str) {
        let trimmed = path.trim();
        self.entries.retain(|(k, _), _| k != trimmed);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
