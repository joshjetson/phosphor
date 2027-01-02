//! The phosphor glow on the GPU: the light the quads' pass gave off
//! ([`Bloom::light`], its second target) halved a few times, softened, and
//! brought back up with every size added in, then laid over the frame
//! ([`bloom.wgsl`](bloom.wgsl)). Its textures follow the frame's size and
//! are made only when that changes, so a frame allocates nothing here.

use bytemuck::{Pod, Zeroable};

/// How the light is stored: soft enough steps that a faint wide glow shows
/// no bands, and room above full for a lit control's extra light.
pub const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Where a graphics driver cannot draw into, blend or soften that (an old
/// OpenGL ES without half floats, a software renderer): plain bytes, which
/// every adapter can — the glow a little flatter, never an error.
pub const LIGHT_PLAIN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The light's format on `adapter`: [`LIGHT`] where it can be drawn into,
/// blended, read and softened, else [`LIGHT_PLAIN`], said once in the log.
pub fn light_format(adapter: &wgpu::Adapter) -> wgpu::TextureFormat {
    let features = adapter.get_texture_format_features(LIGHT);
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    let flags = wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE;
    if features.allowed_usages.contains(usage) && features.flags.contains(flags) {
        LIGHT
    } else {
        phosphor_tui::debug_log::log("WINDOW", "no half-float textures here: the glow is drawn in plain bytes");
        LIGHT_PLAIN
    }
}

/// How the window's glow is laid over a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// 0 for none; 1 the full glow.
    pub strength: f32,
    /// The screen's ground, which gives off nothing.
    pub ground: [u8; 3],
    /// A light ground: the glow darkens, as ink soaking into paper, rather
    /// than lightening.
    pub light: bool,
    /// A cell's width in device pixels: the glow reaches as far round a
    /// letter at any density.
    pub cell_w: u32,
}

impl Look {
    /// No glow at all: the frame exactly as drawn.
    pub const OFF: Self = Self { strength: 0.0, ground: [0; 3], light: false, cell_w: 8 };
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    texel: [f32; 2],
    spread: f32,
    weight: f32,
    mask: f32,
    pad: [f32; 3],
}

/// How many times the light is halved for a cell `cell_w` pixels wide: an
/// aura a few cells across whatever the density.
pub fn levels(cell_w: u32) -> usize {
    (f64::from(cell_w.max(1)).log2().round() as usize + 1).clamp(3, 6)
}

/// Each size's texture, the pass that draws into it, and what it reads.
struct Level {
    view: wgpu::TextureView,
    size: (u32, u32),
}

pub struct Bloom {
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    /// Laid over a dark ground and a light one.
    screen: wgpu::RenderPipeline,
    ink: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// How the light is stored on this adapter.
    light_format: wgpu::TextureFormat,
    /// The frame's size the textures are made for, and how many sizes.
    made: Option<((u32, u32), usize)>,
    /// The full-size light the quads give off.
    light: Option<wgpu::TextureView>,
    /// Going down, then coming up, a texture a size; the passes' reads.
    downs: Vec<Level>,
    ups: Vec<Level>,
    passes: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
}

impl Bloom {
    /// The glow for frames drawn in `format`, its light kept in `light`
    /// ([`light_format`]).
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, light: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glow"),
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, texture),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, texture),
            ],
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("bloom.wgsl"));
        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("glow"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = |entry: &str, format, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::COLOR })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let over = |src_factor, dst_factor| {
            let add = wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
            Some(wgpu::BlendState { color: add, alpha: wgpu::BlendComponent::OVER })
        };
        // A screen's lightening: the glow, less where the frame is already
        // bright. Ink's darkening: the paper, less the glow.
        let screen = pipeline("lay", format, over(wgpu::BlendFactor::OneMinusDst, wgpu::BlendFactor::One));
        let ink = pipeline("lay", format, over(wgpu::BlendFactor::Zero, wgpu::BlendFactor::OneMinusSrc));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            down: pipeline("down", light, None),
            up: pipeline("up", light, None),
            light_format: light,
            screen,
            ink,
            layout,
            sampler,
            made: None,
            light: None,
            downs: Vec::new(),
            ups: Vec::new(),
            passes: Vec::new(),
        }
    }

    /// The full-size light texture for a frame of `size`, made again only
    /// when the size or the density changed.
    pub fn light(&mut self, device: &wgpu::Device, size: (u32, u32), cell_w: u32) -> &wgpu::TextureView {
        let want = (size, levels(cell_w));
        if self.made != Some(want) {
            self.make(device, want);
        }
        self.light.as_ref().expect("made above")
    }

    fn make(&mut self, device: &wgpu::Device, (size, levels): ((u32, u32), usize)) {
        let format = self.light_format;
        let texture = |(w, h): (u32, u32)| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("glow"),
                    size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let half = |(w, h): (u32, u32), n: usize| ((w >> (n + 1)).max(1), (h >> (n + 1)).max(1));
        let light = texture(size);
        self.downs = (0..levels).map(|n| Level { view: texture(half(size, n)), size: half(size, n) }).collect();
        // Coming up stops at the first size: the glow is laid from there.
        self.ups = (0..levels - 1).map(|n| Level { view: texture(half(size, n)), size: half(size, n) }).collect();
        let pass = |src: &wgpu::TextureView, own: &wgpu::TextureView| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glow"),
                size: std::mem::size_of::<Params>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glow"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(own) },
                ],
            });
            (buffer, group)
        };
        // Down: the light into the first size, each size into the next.
        let mut passes = vec![pass(&light, &light)];
        for n in 1..levels {
            passes.push(pass(&self.downs[n - 1].view, &light));
        }
        // Up: the smallest into the size above it, with that size's own.
        for n in (0..levels - 1).rev() {
            let lower = if n + 1 == levels - 1 { &self.downs[n + 1].view } else { &self.ups[n + 1].view };
            passes.push(pass(lower, &self.downs[n].view));
        }
        // Laid over the frame, from the first size come up.
        passes.push(pass(&self.ups[0].view, &light));
        self.passes = passes;
        self.light = Some(light);
        self.made = Some((size, levels));
    }

    /// Soften the light the quads just gave off and lay it over `target`
    /// as `look` says. Nothing is done for no glow.
    pub fn lay(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, look: &Look) {
        let Some(((w, h), levels)) = self.made else { return };
        if look.strength <= 0.0 {
            return;
        }
        // The taps a little wider on a dense screen, so the softening is
        // the same shape against the letters at any density.
        let spread = (look.cell_w as f32 / 16.0).clamp(0.75, 1.5);
        let texel = |(w, h): (u32, u32)| [1.0 / w as f32, 1.0 / h as f32];
        let write = |i: usize, params: Params| queue.write_buffer(&self.passes[i].0, 0, bytemuck::bytes_of(&params));
        let params = |texel, weight, mask| Params { texel, spread, weight, mask, pad: [0.0; 3] };
        let mut i = 0;
        let run = |encoder: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>, i: usize| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glow"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.passes[i].1, &[]);
            pass.draw(0..3, 0..1);
        };
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        for n in 0..levels {
            let from = if n == 0 { (w, h) } else { self.downs[n - 1].size };
            write(i, params(texel(from), 0.0, 0.0));
            run(encoder, &self.down, &self.downs[n].view, clear, i);
            i += 1;
        }
        for n in (0..levels - 1).rev() {
            let from = if n + 1 == levels - 1 { self.downs[n + 1].size } else { self.ups[n + 1].size };
            write(i, params(texel(from), 1.0, HALO));
            run(encoder, &self.up, &self.ups[n].view, clear, i);
            i += 1;
        }
        // Every size's light was added in, each wider one by less: shared
        // out over them, so more sizes on a dense screen is a wider glow,
        // not a brighter one.
        let kept: f32 = (0..levels).map(|n| HALO.powi(n as i32)).sum();
        let weight = look.strength * GAIN / kept;
        write(i, params(texel(self.ups[0].size), weight, MASK));
        let pipeline = if look.light { &self.ink } else { &self.screen };
        run(encoder, pipeline, target, wgpu::LoadOp::Load, i);
    }
}

/// How bright the full glow is, against the light given off.
const GAIN: f32 = 6.0;
/// How much of each wider size's glow is kept on the way up: most of it,
/// so a bright line has a wide soft aura round its tight core, as a neon
/// tube has.
const HALO: f32 = 0.85;
/// How much less glow lands on a lit pixel itself than round it: half, so
/// a line's core burns brighter than its aura, as a tube's does, while
/// letters — which give off little (`scene::TEXT_LIGHT`) — stay sharp.
const MASK: f32 = 0.5;
