//! Pixel-aligned presentation for the comparison images and play mode.
use wgpu::*;
pub(crate) fn pipeline(device: &Device, format: TextureFormat, fragment: &str) -> RenderPipeline {
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: Some("fullscreen"),
        source: ShaderSource::Wgsl(format!("{}\n{}", include_str!("screen.wgsl"), fragment).into()),
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("fullscreen"),
        layout: None,
        vertex: VertexState {
            module: &module,
            entry_point: Some("screen"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module: &module,
            entry_point: Some("show"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        depth_stencil: None,
        primitive: Default::default(),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn draw(device: &Device, queue: &Queue, pipeline: &RenderPipeline, group: &BindGroup, target: &TextureView) {
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("fullscreen"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
    queue.submit([encoder.finish()]);
}
