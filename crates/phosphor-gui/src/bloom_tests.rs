//! The glow through the real pipeline, read back: light round what is
//! drawn, none far off it or with the glow off, what is drawn itself left
//! as it was, ink on a light theme, brighter on what the player is working
//! on, and the passes valid at any size. Where there is no GPU these say so
//! and pass.

use phosphor_tui::pixels::{Area, Ground, Lit, Overlays};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::glow::Glow;
use crate::glyphs::Fonts;
use crate::grid;
use crate::offscreen_tests::{painter, pixel, render_glowing};

const NAVY: [u8; 3] = [11, 29, 40];
const PAPER: [u8; 3] = [240, 236, 228];

/// A screen of `ground` with a bar of full blocks in `ink` across cells
/// 8..12 of row 3, and the overlays naming the ground.
fn bar(ground: [u8; 3], ink: [u8; 3], light: bool) -> (Buffer, Overlays) {
    let rgb = |c: [u8; 3]| Color::Rgb(c[0], c[1], c[2]);
    let mut buffer = Buffer::empty(Rect::new(0, 0, 24, 8));
    buffer.set_style(buffer.area, Style::default().bg(rgb(ground)));
    buffer.set_string(8, 3, "\u{2588}\u{2588}\u{2588}\u{2588}", Style::default().fg(rgb(ink)).bg(rgb(ground)));
    let mut overlays = Overlays::new();
    overlays.ground = Some(Ground { colour: rgb(ground), light });
    (buffer, overlays)
}

fn cell() -> grid::CellSize {
    grid::CellSize::from_metrics(Fonts::bundled().metrics(grid::pixels(13.0, 2.0)))
}

/// Light gathers round a bright bar, fading out, and the ground far from
/// it is untouched; the bar itself keeps its hue; off is the frame as
/// drawn.
#[test]
fn a_bright_bar_glows_and_the_ground_stays_dark() {
    let Some(mut painter) = painter() else {
        eprintln!("no GPU here: the glow is not checked");
        return;
    };
    let teal = [100, 230, 210];
    let (buffer, overlays) = bar(NAVY, teal, false);
    let c = cell();
    let draw = |painter: &mut _, glow| render_glowing(painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), glow);
    let (lit, w, _) = draw(&mut painter, Glow::Full);
    let (off, _, _) = draw(&mut painter, Glow::Off);
    let (soft, _, _) = draw(&mut painter, Glow::Soft);
    let middle_y = 3 * c.h + c.h / 2;
    let beside = |px: &[u8], d: u32| pixel(px, w, 12 * c.w + d, middle_y);
    assert_eq!(beside(&off, 4), NAVY, "off: the frame exactly as drawn");
    let near = beside(&lit, 4);
    assert!(near[1] > NAVY[1] + 20, "light gathers beside the bar: {near:?}");
    assert!(beside(&soft, 4)[1] > NAVY[1] && beside(&soft, 4)[1] < near[1], "soft is less");
    let farther = beside(&lit, 2 * c.w);
    assert!(farther[1] < near[1] && farther[1] > NAVY[1], "and fades with distance: {farther:?}");
    let corner = pixel(&lit, w, 1, 1);
    assert!(corner.iter().zip(NAVY).all(|(a, b)| a.abs_diff(b) <= 2), "the far ground stays dark: {corner:?}");
    // The bar itself is lit from within, as a tube's core is: its own
    // colour or brighter, never darker, and still the same teal.
    let inside = pixel(&lit, w, 10 * c.w, middle_y);
    assert!(inside.iter().zip(teal).all(|(a, b)| *a >= b), "the bar is never dimmed: {inside:?}");
    assert!(inside[1] > inside[0] + 60 && inside[2] > inside[0] + 50, "and keeps its hue: {inside:?}");
}

/// A dim grey a step off the ground gives off next to nothing: the quiet
/// words and panels do not fog the screen.
#[test]
fn a_quiet_grey_barely_glows() {
    let Some(mut painter) = painter() else { return };
    let (buffer, overlays) = bar(NAVY, [40, 58, 68], false);
    let c = cell();
    let (px, w, _) = render_glowing(&mut painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), Glow::Full);
    let near = pixel(&px, w, 12 * c.w + 4, 3 * c.h + c.h / 2);
    assert!(near.iter().zip(NAVY).all(|(a, b)| a.abs_diff(b) <= 3), "{near:?}");
}

/// On a light theme the glow is the ink soaking in: darker beside dark
/// ink, and faint; the paper far off untouched.
#[test]
fn ink_on_paper_darkens_a_little() {
    let Some(mut painter) = painter() else { return };
    let (buffer, overlays) = bar(PAPER, [30, 30, 30], true);
    let c = cell();
    let (px, w, _) = render_glowing(&mut painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), Glow::Full);
    let near = pixel(&px, w, 12 * c.w + 4, 3 * c.h + c.h / 2);
    assert!(near[0] < PAPER[0] && near[0] > PAPER[0] - 60, "a faint darkening: {near:?}");
    assert_eq!(pixel(&px, w, 1, 1), PAPER);
}

/// What the player is working on glows brighter than the same thing not
/// worked on.
#[test]
fn the_focus_glows_brighter() {
    let Some(mut painter) = painter() else { return };
    let (buffer, mut overlays) = bar(NAVY, [230, 180, 40], false);
    let c = cell();
    let probe = (12 * c.w + c.w / 2, 3 * c.h + c.h / 2);
    let (plain, w, _) = render_glowing(&mut painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), Glow::Full);
    overlays.lit.push(Lit { area: Area { x: 8, y: 3, w: 4, h: 1 }, strength: 2.2 });
    let (focused, _, _) = render_glowing(&mut painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), Glow::Full);
    let (a, b) = (pixel(&plain, w, probe.0, probe.1), pixel(&focused, w, probe.0, probe.1));
    assert!(b[1] > a[1] + 8, "focused {b:?} against {a:?}");
}

/// A driver without half-float textures gets the glow in plain bytes: the
/// whole pipeline valid that way too, and still glowing round a bright bar
/// — never a validation error.
#[test]
fn the_plain_byte_glow_works_where_half_floats_do_not() {
    let Some(mut painter) = crate::offscreen_tests::painter_with(Some(crate::bloom::LIGHT_PLAIN)) else { return };
    let device = painter.device.clone();
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let (buffer, overlays) = bar(NAVY, [100, 230, 210], false);
    let c = cell();
    let (lit, w, _) = render_glowing(&mut painter, &buffer.content, 24, 8, &overlays, (13.0, 2.0), Glow::Full);
    let error = pollster::block_on(device.pop_error_scope());
    assert!(error.is_none(), "{error:?}");
    let near = pixel(&lit, w, 12 * c.w + 4, 3 * c.h + c.h / 2);
    assert!(near[1] > NAVY[1] + 20, "it still glows: {near:?}");
    assert_eq!(pixel(&lit, w, 1, 1), NAVY, "and the ground stays dark");
}

/// How long the GPU takes over a frame of a saved screen (`PHOS_GUI_CELLS`,
/// a dump the app's tests wrote) at 2x, with the glow full and off: each
/// frame sent and waited for, the average of a hundred printed. Run by
/// hand with `--ignored --nocapture`.
#[test]
#[ignore]
fn time_a_glowing_frame() {
    let Ok(path) = std::env::var("PHOS_GUI_CELLS") else { return };
    let Some(mut painter) = painter() else { return };
    let (cells, cols, rows, overlays) = crate::offscreen_tests::load_dump(&path);
    let mut frame = crate::renderer::Frame::new(Fonts::bundled(), grid::pixels(13.0, 2.0));
    let size = (u32::from(cols) * frame.cell.w, u32::from(rows) * frame.cell.h);
    frame.build(&cells, cols, rows, &overlays, size, &painter);
    let texture = painter.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("timed"),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let quads = std::mem::take(&mut frame.quads);
    for glow in [Glow::Full, Glow::Off] {
        let look = crate::glow::look(glow, overlays.ground, frame.cell);
        painter.paint(&view, size, &quads, crate::colour::DEFAULT_BG, &look);
        let _ = painter.device.poll(wgpu::PollType::Wait);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            painter.paint(&view, size, &quads, crate::colour::DEFAULT_BG, &look);
            let _ = painter.device.poll(wgpu::PollType::Wait);
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0 / 100.0;
        println!("{} quads at {}x{}, glow {}: {ms:.2} ms a frame", quads.len(), size.0, size.1, glow.word());
    }
}

/// The glow's passes are what the device accepts, at a size and then at
/// another (its textures made again), and at a density with other sizes.
#[test]
fn the_glow_passes_are_valid_at_any_size() {
    let Some(mut painter) = painter() else { return };
    let device = painter.device.clone();
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let (_, overlays) = bar(NAVY, [255, 255, 255], false);
    for (cols, rows, scale) in [(24u16, 8u16, 2.0), (60, 16, 1.0), (7, 3, 2.0), (1, 1, 1.0)] {
        let mut buffer = Buffer::empty(Rect::new(0, 0, cols, rows));
        buffer.set_string(0, 0, "\u{2588}", Style::default().fg(Color::Rgb(255, 255, 255)));
        let _ = render_glowing(&mut painter, &buffer.content, cols, rows, &overlays, (13.0, scale), Glow::Full);
    }
    let error = pollster::block_on(device.pop_error_scope());
    assert!(error.is_none(), "{error:?}");
}
