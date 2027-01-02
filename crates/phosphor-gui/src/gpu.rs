//! The GPU half: one pipeline that draws [`Quad`]s with the atlas as a
//! texture ([`Painter`]), and the window's surface it draws to ([`Gpu`]).
//! Everything it is handed was built in [`crate::scene`]; this only sends
//! it. The painter draws to any texture, which is how the tests read a
//! frame back without a window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use winit::window::Window;

use crate::atlas;
use crate::bloom::{self, Bloom, Look};
use crate::colour::Rgb;
use crate::scene::Quad;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    screen: [f32; 2],
    linear: u32,
    light: u32,
    ground: [f32; 4],
}

const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Uint32, 4 => Uint32, 5 => Float32x4, 6 => Uint32, 7 => Float32
];

/// Raised when the device is lost or reports an error nobody caught.
/// wgpu's own answer to either is a panic, and a panic inside the window's
/// callback ends the process without the app's saves; this is noted
/// instead, and the renderer starts again or stops drawing.
pub type Failed = Arc<AtomicBool>;

/// Note the device's failures in the flag it returns, and say why in the log.
fn watch(device: &wgpu::Device) -> Failed {
    let failed = Failed::default();
    let on_error = failed.clone();
    device.on_uncaptured_error(Box::new(move |e| {
        phosphor_tui::debug_log::log("WINDOW", &format!("the GPU reported: {e}"));
        on_error.store(true, Ordering::SeqCst);
    }));
    let on_lost = failed.clone();
    device.set_device_lost_callback(move |reason, message| {
        // Dropped on the way out is not lost.
        if reason != wgpu::DeviceLostReason::Destroyed {
            phosphor_tui::debug_log::log("WINDOW", &format!("the GPU was lost: {message}"));
            on_lost.store(true, Ordering::SeqCst);
        }
    });
    failed
}

/// The adapter and device, asked for once, with its failures watched.
pub fn device(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue, Failed)> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        // The integrated GPU where there are two: a screen of text needs
        // no more, and the battery lasts.
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: surface,
        force_fallback_adapter: false,
    }))
    .map_err(|e| anyhow!("no graphics adapter for the window: {e}"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("phosphor"),
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))?;
    let failed = watch(&device);
    Ok((adapter, device, queue, failed))
}

/// The pipeline, the atlas texture and the quads' buffer.
pub struct Painter {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    atlas: wgpu::Texture,
    instances: wgpu::Buffer,
    /// How many quads `instances` has room for.
    room: usize,
    /// The target stores linear colour: the shader converts.
    linear: bool,
    bloom: Bloom,
}

impl Painter {
    /// The painter for targets of `format`, its glow's light kept in
    /// `light` ([`bloom::light_format`]).
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, light: wgpu::TextureFormat) -> Self {
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: atlas::SIZE, height: atlas::SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("quads"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("quads"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("quad.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("quads"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quads"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Quad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRIBUTES,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL }),
                    // The light each pixel gives off, for the glow: what is
                    // drawn over covers the light under it, as it covers
                    // the colour.
                    Some(wgpu::ColorTargetState { format: light, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let room = 4096;
        let instances = instance_buffer(&device, room);
        let bloom = Bloom::new(&device, format, light);
        Self { device, queue, pipeline, globals, bind_group, atlas, instances, room, linear: format.is_srgb(), bloom }
    }

    /// Send the atlas's rows `top..bottom` to its texture.
    pub fn upload_atlas(&self, pixels: &[u8], (top, bottom): (u32, u32)) {
        let bottom = bottom.min(atlas::SIZE);
        if top >= bottom {
            return;
        }
        let (start, end) = ((top * atlas::SIZE) as usize, (bottom * atlas::SIZE) as usize);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: top, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[start..end],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(atlas::SIZE), rows_per_image: None },
            wgpu::Extent3d { width: atlas::SIZE, height: bottom - top, depth_or_array_layers: 1 },
        );
    }

    /// Draw `quads` over `clear` into `view`, `size` device pixels, with
    /// the glow `look` asks for laid over them.
    pub fn paint(&mut self, view: &wgpu::TextureView, size: (u32, u32), quads: &[Quad], clear: Rgb, look: &Look) {
        if quads.len() > self.room {
            self.room = quads.len().next_power_of_two();
            self.instances = instance_buffer(&self.device, self.room);
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(quads));
        let ground = look.ground.map(|c| f32::from(c) / 255.0);
        let globals = Globals {
            screen: [size.0 as f32, size.1 as f32],
            linear: u32::from(self.linear),
            light: u32::from(look.light),
            ground: [ground[0], ground[1], ground[2], 1.0],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let linear = self.linear;
        let channel = |v: u8| {
            let v = v as f64 / 255.0;
            if !linear {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let light = self.bloom.light(&self.device, size, look.cell_w);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r: channel(clear[0]), g: channel(clear[1]), b: channel(clear[2]), a: 1.0 }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: light,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    }),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..quads.len() as u32);
        }
        self.bloom.lay(&self.queue, &mut encoder, view, look);
        self.queue.submit([encoder.finish()]);
    }
}

fn instance_buffer(device: &wgpu::Device, room: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("instances"),
        size: (room * std::mem::size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The painter on the window's surface.
pub struct Gpu {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pub painter: Painter,
    pub failed: Failed,
}

impl Gpu {
    pub fn new(window: Arc<Window>) -> Result<Self> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window)?;
        let (adapter, device, queue, failed) = device(&instance, Some(&surface))?;
        let caps = surface.get_capabilities(&adapter);
        // A surface that stores colours as they are, where there is one:
        // the theme's values reach the screen unchanged, and text blends
        // the way a terminal's does.
        let format = caps.formats.iter().copied().find(|f| *f == wgpu::TextureFormat::Bgra8Unorm || *f == wgpu::TextureFormat::Rgba8Unorm)
            .unwrap_or(caps.formats[0]);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &config);
        let light = bloom::light_format(&adapter);
        Ok(Self { surface, config, painter: Painter::new(device, queue, format, light), failed })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&self.painter.device, &self.config);
    }

    /// Draw `quads` over `clear`, glowing as `look` says, and show them.
    pub fn render(&mut self, quads: &[Quad], clear: Rgb, look: &Look) -> Result<()> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) => {
                self.surface.configure(&self.painter.device, &self.config);
                self.surface.get_current_texture()?
            }
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.painter.paint(&view, (self.config.width, self.config.height), quads, clear, look);
        frame.present();
        Ok(())
    }
}
