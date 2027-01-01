//! The side channel on its own: nothing at all in a terminal — no call
//! into the picture, no allocation, nothing kept — and in a window, the
//! cells a picture takes, the ones it leaves, and a frame that changed
//! nothing changing nothing.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::*;
// The test binary's one counting allocator, counted per thread.
use crate::test_fx_eq::tests::alloc_count::allocations_during as allocations;

/// Pictures on for the rest of the test, and off again after it, whatever
/// thread the next test runs on.
pub(crate) struct Window;

impl Window {
    pub(crate) fn open() -> Self {
        switch_on();
        set_cell_width(16);
        begin();
        Self
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        ON.with(|on| on.set(false));
        SINK.with(|s| *s.borrow_mut() = Overlays::new());
    }
}

/// Whether this thread's sink has ever held anything.
pub(crate) fn sink_untouched() -> bool {
    SINK.with(|s| {
        let s = s.borrow();
        s.overlays.capacity() == 0 && s.cells.capacity() == 0 && s.shapes.capacity() == 0 && s.values.capacity() == 0
    })
}

fn knob_cells() -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
    buf.set_string(0, 0, "\u{2801}7\u{2588} ", Style::default().fg(Color::Rgb(9, 9, 9)));
    buf
}

fn dot() -> Shape {
    Shape::Arc { at: [0.0, 0.0, 4.0, 1.0], from: 1.0, to: 1.0, inset: 0.0, width: 2.0, ink: Ink::solid(Color::White) }
}

/// In a terminal a widget's picture is never worked out: the closure is
/// not called, nothing is allocated, nothing is kept.
#[test]
fn a_terminal_works_out_no_picture_and_allocates_nothing() {
    assert!(!on());
    let buf = knob_cells();
    let mut called = false;
    let asked = allocations(|| {
        begin();
        add(&buf, buf.area, Takes::Ink, |_| called = true);
        add_under(&buf, buf.area, Takes::Plot, |_| called = true);
    });
    assert!(!called, "the picture was worked out in a terminal");
    assert_eq!(asked, 0, "the terminal's path allocated");
    assert!(sink_untouched());
    // The count itself counts: a vector is an allocation.
    assert_eq!(allocations(|| drop(vec![1u8])), 1);
}

/// In a window: every cell of the area is printed as drawn, the ones the
/// picture draws marked taken and the rest — a word, a block the braille
/// rule leaves — not; a ground lands on its cell; a picture with no shapes
/// is not kept.
#[test]
fn a_window_keeps_the_cells_a_picture_takes() {
    let _window = Window::open();
    let buf = knob_cells();
    add(&buf, buf.area, Takes::Braille, |pen| {
        pen.ground(2, 0, Color::Rgb(1, 2, 3));
        pen.shape(dot());
    });
    add(&buf, buf.area, Takes::Ink, |_| {});
    let mut shown = Overlays::new();
    assert!(take(&mut shown), "a first picture is news");
    assert_eq!(shown.overlays.len(), 1, "the empty picture was kept");
    let cells = shown.cells_of(&shown.overlays[0]);
    assert_eq!(cells.iter().map(|c| c.takes).collect::<Vec<_>>(), vec![true, false, false, true]);
    assert_eq!(cells[2].ground, Some(Color::Rgb(1, 2, 3)));
    assert!(cells.iter().zip(&buf.content).all(|(c, b)| c.print == print(b)));
    // The ink rule takes blocks too.
    add(&buf, buf.area, Takes::Ink, |pen| pen.shape(dot()));
    let mut ink = Overlays::new();
    take(&mut ink);
    assert!(ink.cells_of(&ink.overlays[0])[2].takes);
}

/// The same frame twice is no news; a shape that moved with no cell
/// changing is; and `take` empties the sink for the next frame.
#[test]
fn change_is_news_and_sameness_is_not() {
    let _window = Window::open();
    let buf = knob_cells();
    let frame = |at: f32| {
        begin();
        add(&buf, buf.area, Takes::Braille, |pen| {
            pen.shape(Shape::Line { at: [at, 0.0, at, 1.0], width: 2.0, ink: Ink::solid(Color::White) });
        });
    };
    let mut shown = Overlays::new();
    frame(1.25);
    assert!(take(&mut shown));
    frame(1.25);
    assert!(!take(&mut shown), "the same pictures were news");
    frame(1.5);
    assert!(take(&mut shown), "a line moved between cells and nothing said so");
    // Taken, the sink is empty: a frame with no pictures after one with
    // some is news, and shows none.
    let mut after = shown.clone();
    assert!(take(&mut after));
    assert!(after.is_empty());
}

/// A curve's points are its function sampled a point every two device
/// pixels, as heights from the top, clamped, a `None` a gap; a panel is
/// marked to go under the rest; the plot rule takes the curve's marks and
/// leaves words.
#[test]
fn a_curve_samples_its_function_and_a_panel_goes_under() {
    let _window = Window::open();
    let buf = knob_cells();
    add_under(&buf, buf.area, Takes::Plot, |pen| {
        let points = pen.sample([0.0, 0.0, 4.0, 1.0], &|x| (x < 0.9).then_some(x * 2.0 - 0.5));
        pen.shape(Shape::Curve { at: [0.0, 0.0, 4.0, 1.0], points, width: 2.0, ink: Ink::solid(Color::White) });
    });
    let mut shown = Overlays::new();
    take(&mut shown);
    assert!(shown.overlays[0].under);
    let Shape::Curve { points, .. } = shown.shapes[0] else { panic!("no curve") };
    let p = shown.points(points);
    // Four cells sixteen pixels wide: a point every two, 32.
    assert_eq!(p.len(), 32);
    assert_eq!(p[0], 1.0, "clamped at the floor");
    assert_eq!(p[31], GAP, "a gap where the function has none");
    let mid = p[12];
    assert!((mid - (1.0 - (12.0 / 31.0 * 2.0 - 0.5))).abs() < 1e-6, "{mid}");
    assert!(Takes::Plot.takes("\u{25CF}") && Takes::Plot.takes("\u{2508}") && !Takes::Plot.takes("k"));
}

/// A cell drawn over after the picture was made no longer prints the same;
/// an underline — the pointer's hover mark — does not count.
#[test]
fn a_print_sees_what_was_drawn_over_but_not_the_hover() {
    let mut buf = knob_cells();
    let before = print(&buf.content[0]);
    buf.content[0].modifier.insert(Modifier::UNDERLINED);
    assert_eq!(print(&buf.content[0]), before);
    buf.content[0].set_char('m');
    assert_ne!(print(&buf.content[0]), before);
}
