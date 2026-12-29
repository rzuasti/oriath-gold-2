//! The wgpu device the panels share, and an egui renderer per Wayland surface.
// The wgpu surface is made from raw Wayland pointers; nothing else here is unsafe.
#![allow(unsafe_code)]

use std::ptr::NonNull;

use egui_wgpu::wgpu;
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _};

use crate::PlatformError;

/// The GPU the panels share: made for the first panel, kept for the daemon's life.
#[derive(Clone)]
pub struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn error(what: &str, detail: String) -> PlatformError {
    PlatformError::Backend(format!("{what}: {detail}"))
}

impl Gpu {
    fn instance() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        })
    }

    /// Picks the low-power adapter that can draw to `surface`: the integrated GPU on a hybrid laptop, the only one
    /// elsewhere.
    fn new(instance: wgpu::Instance, surface: &wgpu::Surface) -> Result<Self, PlatformError> {
        let adapter = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(surface),
            ..Default::default()
        }))
        .map_err(|e| error("GPU adapter", e.to_string()))?;
        tracing::info!(adapter = %adapter.get_info().name, "GPU");
        let (device, queue) = pollster_block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| error("GPU device", e.to_string()))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }
}

/// Draws egui into one Wayland surface.
pub struct Renderer {
    // Dropped before `_conn`: it holds the display's raw pointer.
    surface: wgpu::Surface<'static>,
    gpu: Gpu,
    config: wgpu::SurfaceConfiguration,
    egui: egui_wgpu::Renderer,
    /// Keeps the display alive for `surface`.
    _conn: Connection,
}

impl Renderer {
    /// Sets up drawing to `wl_surface` on the shared GPU, which the first panel makes.
    pub fn new(
        gpu: &mut Option<Gpu>,
        conn: &Connection,
        wl_surface: &WlSurface,
    ) -> Result<Self, PlatformError> {
        let instance = gpu
            .as_ref()
            .map_or_else(Gpu::instance, |gpu| gpu.instance.clone());
        let display = NonNull::new(conn.backend().display_ptr().cast())
            .ok_or_else(|| error("Wayland display", "null pointer".into()))?;
        let window = NonNull::new(wl_surface.id().as_ptr().cast())
            .ok_or_else(|| error("Wayland surface", "null pointer".into()))?;
        // SAFETY: both pointers come from live Wayland objects, and both outlive the GPU surface: this renderer
        // keeps the connection (dropped after the surface), and its panel drops it before the layer surface.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
                    display,
                ))),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(window)),
            })
        }
        .map_err(|e| error("GPU surface", e.to_string()))?;
        let gpu = match gpu {
            Some(gpu) => gpu.clone(),
            None => gpu.insert(Gpu::new(instance, &surface)?).clone(),
        };

        let caps = surface.get_capabilities(&gpu.adapter);
        // egui blends in gamma space and expects a non-sRGB target.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| !format.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| error("GPU surface", "no formats".into()))?;
        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
            ..surface
                .get_default_config(&gpu.adapter, 1, 1)
                .ok_or_else(|| error("GPU surface", "the adapter cannot present to it".into()))?
        };
        let egui =
            egui_wgpu::Renderer::new(&gpu.device, format, egui_wgpu::RendererOptions::default());
        Ok(Self {
            surface,
            gpu,
            config,
            egui,
            _conn: conn.clone(),
        })
    }

    /// Draws one egui frame at `size` physical pixels.
    pub fn render(&mut self, ctx: &egui::Context, mut output: egui::FullOutput, size: [u32; 2]) {
        // Texture changes are applied even when no frame can be drawn: egui sends each one once.
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.egui
                    .update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
            }
        }
        self.draw(ctx, output.shapes, output.pixels_per_point, size);
        for id in &output.textures_delta.free {
            self.egui.free_texture(id);
        }
        // egui asserts on drop that the changes were handled.
        output.textures_delta.clear();
    }

    fn draw(
        &mut self,
        ctx: &egui::Context,
        shapes: Vec<egui::epaint::ClippedShape>,
        pixels_per_point: f32,
        size: [u32; 2],
    ) {
        let size = [size[0].max(1), size[1].max(1)];
        if [self.config.width, self.config.height] != size {
            self.config.width = size[0];
            self.config.height = size[1];
            self.surface.configure(&self.gpu.device, &self.config);
        }
        let Some(frame) = self.acquire() else {
            return;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point,
        };
        let triangles = ctx.tessellate(shapes, pixels_per_point);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.egui.update_buffers(
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            &triangles,
            &screen,
        );
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.egui
                .render(&mut pass.forget_lifetime(), &triangles, &screen);
        }
        self.gpu.queue.submit([encoder.finish()]);
        self.gpu.queue.present(frame);
    }

    fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture::{Outdated, Suboptimal, Success};
        match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => return Some(frame),
            Outdated => {}
            other => {
                tracing::warn!(?other, "no frame to draw into; reconfiguring");
            }
        }
        self.surface.configure(&self.gpu.device, &self.config);
        match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => Some(frame),
            other => {
                tracing::warn!(?other, "no frame to draw into");
                None
            }
        }
    }
}

/// Runs a wgpu setup future to completion; they resolve at once on native backends.
fn pollster_block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        std::thread::yield_now();
    }
}
