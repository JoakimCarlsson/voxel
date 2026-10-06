//! The passes a frame draws besides the world: clearing a target the world
//! does not cover, and the interface overlay drawn over it.

use crate::device::Gpu;
use crate::ui_pass::UiPass;

/// Clears `view` to `color`.
pub fn clear_view(gpu: &Gpu, view: &wgpu::TextureView, color: wgpu::Color) {
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("clear"),
        });
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    gpu.queue.submit([encoder.finish()]);
}

/// Draws the prepared interface over `view` in one pass, keeping what it
/// holds. With no interface, nothing is recorded.
pub fn draw_overlays(gpu: &Gpu, view: &wgpu::TextureView, ui: Option<&UiPass>) {
    let Some(ui) = ui else {
        return;
    };
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("overlay"),
        });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        ui.render(&mut pass);
    }
    gpu.queue.submit([encoder.finish()]);
}
