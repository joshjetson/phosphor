//! Frames drawn by the real pipeline into a texture and read back: the
//! GPU half checked without a window. Where there is no GPU at all (a CI
//! runner) these say so and pass, since the layout they draw is already
//! proven in `scene`'s own tests.

use phosphor_tui::pixels::{self, Area, Ink, Overlay, Overlays, Owned, Shape};
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::glow::{self, Glow};
use crate::glyphs::Fonts;
use crate::gpu::{self, Painter};
use crate::grid;
use crate::renderer::Frame;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub(crate) fn painter() -> Option<Painter> {
    painter_with(None)
}

/// A painter whose glow keeps its light in `light`, or in what the adapter
/// offers ([`crate::bloom::light_format`]).
pub(crate) fn painter_with(light: Option<wgpu::TextureFormat>) -> Option<Painter> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let (adapter, device, queue, _) = gpu::device(&instance, None).ok()?;
    let light = light.unwrap_or_else(|| crate::bloom::light_format(&adapter));
    Some(Painter::new(device, queue, FORMAT, light))
}

/// An error the GPU reports is noted for the renderer to act on — start
/// the device again, or stop drawing — never the panic that wgpu's own
/// default makes of it, which inside the window's callback would end the
/// process past the app's saves.
#[test]
fn a_gpu_error_is_noted_not_a_panic() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let Ok((_, device, _, failed)) = gpu::device(&instance, None) else {
        eprintln!("no GPU here: the error handler is not checked");
        return;
    };
    assert!(!failed.load(std::sync::atomic::Ordering::SeqCst));
    // A buffer that can be both mapped for reading and used for vertices
    // is not allowed: a validation error.
    let _ = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("not allowed"),
        size: 64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::VERTEX,
        mapped_at_creation: false,
    });
    let _ = device.poll(wgpu::PollType::Wait);
    assert!(failed.load(std::sync::atomic::Ordering::SeqCst), "the error went unnoticed");
}

/// `cells` and the `overlays`' pictures drawn at `points` on a display of
/// `scale`, read back as RGBA rows, with the frame's width and height. The
/// glow is laid as the window lays it, on the ground the overlays name: a
/// frame that names none (most of these tests') has none.
fn render(painter: &mut Painter, cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, points: f32, scale: f64) -> (Vec<u8>, u32, u32) {
    render_glowing(painter, cells, cols, rows, overlays, (points, scale), Glow::Full)
}

pub(crate) fn render_glowing(painter: &mut Painter, cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, (points, scale): (f32, f64), glow: Glow) -> (Vec<u8>, u32, u32) {
    let mut frame = Frame::new(Fonts::bundled(), grid::pixels(points, scale));
    let (w, h) = (cols as u32 * frame.cell.w, rows as u32 * frame.cell.h);
    frame.build(cells, cols, rows, overlays, (w, h), painter);
    let device = &painter.device;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let quads = std::mem::take(&mut frame.quads);
    let look = glow::look(glow, overlays.ground, frame.cell);
    painter.paint(&view, (w, h), &quads, crate::colour::DEFAULT_BG, &look);
    let stride = (w * 4).div_ceil(256) * 256;
    let buffer = painter.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (stride * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = painter.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    painter.queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = painter.device.poll(wgpu::PollType::Wait);
    let data = buffer.slice(..).get_mapped_range();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = (y * stride) as usize;
        out.extend_from_slice(&data[row..row + (w * 4) as usize]);
    }
    (out, w, h)
}

pub(crate) fn pixel(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

/// A known screen through the real pipeline: each background lands in its
/// own cell exactly, a full block covers its cell edge to edge, and text
/// is drawn in its colour.
#[test]
fn a_known_buffer_reaches_the_screen_exactly() {
    let Some(mut painter) = painter() else {
        eprintln!("no GPU here: the pipeline's pixels are not checked");
        return;
    };
    let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 2));
    let navy = Color::Rgb(11, 29, 40);
    buffer.set_style(buffer.area, Style::default().bg(navy));
    buffer.set_string(0, 0, "██", Style::default().fg(Color::Rgb(250, 200, 10)).bg(navy));
    buffer.set_string(2, 0, "M", Style::default().fg(Color::Rgb(255, 255, 255)).bg(Color::Rgb(200, 0, 0)));
    buffer.set_string(0, 1, "⣿⣿", Style::default().fg(Color::Rgb(0, 255, 0)).bg(navy));
    let (px, w, _) = render(&mut painter, &buffer.content, 6, 2, &Overlays::new(), 13.0, 2.0);
    let cell = grid::CellSize::from_metrics(Fonts::bundled().metrics(grid::pixels(13.0, 2.0)));
    // Two full blocks: every pixel of both cells, no seam between them.
    for y in 0..cell.h {
        for x in 0..2 * cell.w {
            assert_eq!(pixel(&px, w, x, y), [250, 200, 10], "block pixel {x},{y}");
        }
    }
    // The red cell's corner is its background; an M has ink somewhere.
    assert_eq!(pixel(&px, w, 2 * cell.w, 0), [200, 0, 0]);
    let inked = (0..cell.h).any(|y| (0..cell.w).any(|x| pixel(&px, w, 2 * cell.w + x, y)[1] > 200));
    assert!(inked, "the M is drawn in white");
    // The navy is exact where nothing is drawn.
    assert_eq!(pixel(&px, w, 5 * cell.w + 1, 1), [11, 29, 40]);
    // Braille: dots, and navy between them.
    let row = cell.h..2 * cell.h;
    let green = row.clone().flat_map(|y| (0..2 * cell.w).map(move |x| (x, y))).filter(|&(x, y)| pixel(&px, w, x, y) == [0, 255, 0]).count();
    assert!(green > 16, "eight dots a cell");
    assert!(row.clone().any(|y| pixel(&px, w, 1, y) == [11, 29, 40]), "gaps between dots");
}

/// A picture through the real pipeline: a knob's box of cells whose dots
/// it takes, a box and an arc drawn over them. The box is solid inside
/// and soft at its rounded corner, the arc's ring is drawn and its gap is
/// not, and the taken dots are nowhere.
#[test]
fn a_picture_reaches_the_screen_smoothly() {
    let Some(mut painter) = painter() else {
        eprintln!("no GPU here: the pictures' pixels are not checked");
        return;
    };
    let navy = Color::Rgb(11, 29, 40);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 6, 3));
    buffer.set_style(buffer.area, Style::default().bg(navy));
    buffer.set_string(0, 0, "\u{28FF}", Style::default().fg(Color::Rgb(0, 255, 0)).bg(navy));
    let mut overlays = Overlays::new();
    for c in &buffer.content {
        overlays.cells.push(Owned { print: pixels::print(c), takes: true, ground: None });
    }
    let red = Ink::solid(Color::Rgb(250, 10, 10));
    overlays.shapes.push(Shape::Box { at: [0.0, 0.0, 2.0, 1.0], inset: 0.0, round: 4.0, hollow: 0.0, ink: red });
    let amber = Ink::solid(Color::Rgb(250, 180, 0));
    let (from, to) = (225f32.to_radians(), (-45f32).to_radians());
    overlays.shapes.push(Shape::Arc { at: [0.0, 0.0, 6.0, 3.0], from, to, inset: 0.0, width: 3.0, ink: amber });
    overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 6, h: 3 }, cells: [0, 18], shapes: [0, 2], under: false });
    let (px, w, _) = render(&mut painter, &buffer.content, 6, 3, &overlays, 13.0, 2.0);
    let cell = grid::CellSize::from_metrics(Fonts::bundled().metrics(grid::pixels(13.0, 2.0)));
    // Inside the box, clear of the ring that crosses it.
    assert_eq!(pixel(&px, w, cell.w + 4, 4), [250, 10, 10], "the box is solid inside");
    let corner = pixel(&px, w, 0, 0);
    assert!(corner != [250, 10, 10] && corner != [0, 255, 0], "its corner is round, and no dot is left: {corner:?}");
    let soft = (0..8).map(|i| pixel(&px, w, i, i)).any(|p| p[0] > 11 && p[0] < 250);
    assert!(soft, "the corner's edge is soft");
    // The ring's top, a hair or so in from the box's edge, and the gap at
    // its bottom.
    let (cx, top) = (3 * cell.w, (3 * cell.h - 3 * cell.w * 2) / 2);
    let lit = (top..top + 8).any(|y| pixel(&px, w, cx, y) == [250, 180, 0]);
    assert!(lit, "the arc is drawn at the top");
    let bottom = 3 * cell.h - top - 2;
    assert_eq!(pixel(&px, w, cx, bottom), [11, 29, 40], "the gap at the bottom is empty");
}

/// The gradients and lights through the real pipeline: a shade is its top
/// colour at the top and its bottom one at the bottom, a sweep the same
/// across, and a glow is full at its middle and gone at its softness.
#[test]
fn shades_and_lights_reach_the_screen() {
    let Some(mut painter) = painter() else {
        eprintln!("no GPU here: the gradients are not checked");
        return;
    };
    let black = Color::Rgb(0, 0, 0);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 2));
    buffer.set_style(buffer.area, Style::default().bg(black));
    let mut overlays = Overlays::new();
    for c in &buffer.content {
        overlays.cells.push(Owned { print: pixels::print(c), takes: true, ground: None });
    }
    let (red, blue) = (Ink::solid(Color::Rgb(255, 0, 0)), Ink::solid(Color::Rgb(0, 0, 255)));
    overlays.shapes.push(Shape::Shade { at: [0.0, 0.0, 4.0, 2.0], round: 0.0, top: red, bottom: blue });
    overlays.shapes.push(Shape::Sweep { at: [4.0, 0.0, 8.0, 2.0], left: red, right: blue });
    overlays.shapes.push(Shape::Glow { at: [10.0, 1.0, 10.0, 1.0], soft: 6.0, ink: Ink::solid(Color::Rgb(255, 255, 255)) });
    overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 12, h: 2 }, cells: [0, 24], shapes: [0, 3], under: false });
    let (px, w, h) = render(&mut painter, &buffer.content, 12, 2, &overlays, 13.0, 2.0);
    let cell = grid::CellSize::from_metrics(Fonts::bundled().metrics(grid::pixels(13.0, 2.0)));
    let (top, bottom) = (pixel(&px, w, cell.w, 1), pixel(&px, w, cell.w, h - 2));
    assert!(top[0] > 240 && top[2] < 15, "the shade's top is red: {top:?}");
    assert!(bottom[2] > 240 && bottom[0] < 15, "its bottom is blue: {bottom:?}");
    let (left, right) = (pixel(&px, w, 4 * cell.w + 1, cell.h), pixel(&px, w, 8 * cell.w - 2, cell.h));
    assert!(left[0] > 240 && right[2] > 240, "the sweep runs red to blue: {left:?} {right:?}");
    let middle = pixel(&px, w, 10 * cell.w, cell.h);
    let far = pixel(&px, w, 10 * cell.w + 3 * cell.w / 2 + 1, cell.h);
    assert!(middle[1] > 240, "the glow is full at its middle: {middle:?}");
    assert_eq!(far, [0, 0, 0], "and gone past its softness");
}

/// A slanted shape through the real pipeline: filled inside its slanting
/// sides and empty outside them, shaded top to bottom; a rod is its middle
/// colour down its middle and its side colour at its edges.
#[test]
fn slants_and_rods_reach_the_screen() {
    let Some(mut painter) = painter() else {
        eprintln!("no GPU here: the slants are not checked");
        return;
    };
    let black = Color::Rgb(0, 0, 0);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 12, 4));
    buffer.set_style(buffer.area, Style::default().bg(black));
    let mut overlays = Overlays::new();
    for c in &buffer.content {
        overlays.cells.push(Owned { print: pixels::print(c), takes: true, ground: None });
    }
    let (red, blue) = (Ink::solid(Color::Rgb(255, 0, 0)), Ink::solid(Color::Rgb(0, 0, 255)));
    // Narrow at the top, wide at the bottom: a lane seen in perspective.
    overlays.shapes.push(Shape::Slant { y: [0.0, 4.0], top: [2.0, 4.0], bottom: [0.0, 6.0], shade: [red, blue], round: false });
    overlays.shapes.push(Shape::Slant { y: [0.0, 4.0], top: [7.0, 11.0], bottom: [7.0, 11.0], shade: [red, blue], round: true });
    overlays.overlays.push(Overlay { area: Area { x: 0, y: 0, w: 12, h: 4 }, cells: [0, 48], shapes: [0, 2], under: false });
    let (px, w, h) = render(&mut painter, &buffer.content, 12, 4, &overlays, 13.0, 2.0);
    let cell = grid::CellSize::from_metrics(Fonts::bundled().metrics(grid::pixels(13.0, 2.0)));
    let (top, bottom) = (pixel(&px, w, 3 * cell.w, 2), pixel(&px, w, 3 * cell.w, h - 3));
    assert!(top[0] > 230 && top[2] < 25, "the slant's top is red: {top:?}");
    assert!(bottom[2] > 230 && bottom[0] < 25, "its bottom is blue: {bottom:?}");
    assert_eq!(pixel(&px, w, cell.w / 2, 2), [0, 0, 0], "outside its slanting side, nothing");
    assert!(pixel(&px, w, cell.w / 2, h - 3)[2] > 200, "inside it at the bottom, where it is wide");
    let (middle, side) = (pixel(&px, w, 9 * cell.w, 2 * cell.h), pixel(&px, w, 7 * cell.w + 2, 2 * cell.h));
    assert!(middle[0] > 230 && middle[2] < 25, "the rod is red down its middle: {middle:?}");
    assert!(side[2] > 150 && side[0] < 110, "and blue at its sides: {side:?}");
}

/// The shader and the pipeline are what the device accepts. A mistake in
/// either draws nothing at all rather than failing loudly, so it is asked
/// for outright.
#[test]
fn the_pipeline_is_valid() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let Ok((adapter, device, queue, _)) = gpu::device(&instance, None) else {
        eprintln!("no GPU here: the pipeline is not checked");
        return;
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let _painter = Painter::new(device.clone(), queue, FORMAT, crate::bloom::light_format(&adapter));
    let error = pollster::block_on(device.pop_error_scope());
    assert!(error.is_none(), "{error:?}");
}

/// What a terminal's screen reader (pyte) saw, drawn through the window's
/// pipeline to a picture: `PHOS_GUI_CELLS` a JSON dump, `PHOS_GUI_OUT` the
/// `.ppm` to write, `PHOS_GUI_SCALE` 1 or 2. A dump the app's own test
/// wrote (`test_pixels.rs`) carries each cell's modifiers whole and the
/// frame's pictures, drawn over it. For the side-by-side check against the
/// terminal; run by hand with `--ignored`.
#[test]
#[ignore]
fn draw_a_terminal_dump() {
    let (Ok(cells), Ok(out)) = (std::env::var("PHOS_GUI_CELLS"), std::env::var("PHOS_GUI_OUT")) else { return };
    let scale: f64 = std::env::var("PHOS_GUI_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let Some(mut painter) = painter() else { return };
    // A folder of dumps draws each into the folder `out`, one picture a
    // dump, with one device for them all.
    if std::path::Path::new(&cells).is_dir() {
        let mut dumps: Vec<_> = std::fs::read_dir(&cells).unwrap().flatten().map(|e| e.path()).collect();
        dumps.retain(|p| p.extension().is_some_and(|e| e == "json"));
        dumps.sort();
        for dump in dumps {
            let name = dump.file_stem().unwrap().to_string_lossy().to_string();
            draw_dump(&mut painter, &dump.to_string_lossy(), &format!("{out}/{name}.ppm"), scale);
        }
        return;
    }
    draw_dump(&mut painter, &cells, &out, scale);
}

fn draw_dump(painter: &mut Painter, cells: &str, out: &str, scale: f64) {
    let (cells, cols, rows, overlays) = load_dump(cells);
    // `PHOS_GUI_GLOW` off, soft or full (the window's first setting).
    let glow = Glow::from_word(std::env::var("PHOS_GUI_GLOW").ok().as_deref());
    let (px, w, h) = render_glowing(painter, &cells, cols, rows, &overlays, (13.0, scale), glow);
    let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px.chunks(4) {
        ppm.extend_from_slice(&p[..3]);
    }
    std::fs::write(out, ppm).unwrap();
}

/// A saved frame (`test_pixels.rs`'s dump): its cells, size and pictures.
pub(crate) fn load_dump(cells: &str) -> (Vec<Cell>, u16, u16, Overlays) {
    let dump: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cells).unwrap()).unwrap();
    let (cols, rows) = (dump["cols"].as_u64().unwrap() as u16, dump["rows"].as_u64().unwrap() as u16);
    let colour = |v: &serde_json::Value| match v.as_str().unwrap_or("default") {
        "default" => Color::Reset,
        hex if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
            let n = u32::from_str_radix(hex, 16).unwrap();
            Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
        }
        name => name.parse().unwrap_or(Color::Reset),
    };
    let cells: Vec<Cell> = dump["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let mut cell = Cell::default();
            cell.set_symbol(c[0].as_str().unwrap_or(" "));
            let mut style = Style::default().fg(colour(&c[1])).bg(colour(&c[2]));
            for (i, m) in [(3, Modifier::BOLD), (4, Modifier::ITALIC), (5, Modifier::UNDERLINED), (6, Modifier::REVERSED)] {
                if c[i].as_bool().unwrap_or(false) {
                    style = style.add_modifier(m);
                }
            }
            cell.set_style(style);
            if let Some(bits) = c.get(7).and_then(serde_json::Value::as_u64) {
                cell.modifier = Modifier::from_bits_truncate(bits as u16);
            }
            cell
        })
        .collect();
    let overlays: Overlays = dump.get("overlays").map_or_else(Overlays::new, |o| serde_json::from_value(o.clone()).unwrap());
    (cells, cols, rows, overlays)
}
