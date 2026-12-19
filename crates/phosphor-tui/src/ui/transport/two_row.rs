//! The transport in two rows, for a screen of 24 rows or more.
//!
//! ```text
//! ◆ phosphor  ▶ PLAY  ▄▄ ▄▄ ▄▄ ▄▄  ⢀⡀ ⣀ ⣀    bpm:92  4/4  key:F minor  Chorus  ● rec …   L ━━━━━━━━━━▏ -1.4
//! night_drive         ▀▀ ▀▀ ▀▀ ▀▀  ⠈⠁ ⠉ ⠉    1:42  [the song strip ………………………………………]  R ━━━━━━━━━▏  -3.2 pk
//! ```
//!
//! The left is what a glance needs: the play state, the beat lights and
//! the position, big. The middle is the fields the one-row bar has, with
//! the same cells for the transport cursor, and under them the clock and
//! the whole song as a strip. The right is the master's meter, its held
//! peak and its clip light. A narrower screen gives up the meter (under
//! 140 columns; each track's own stays), then the branding, then the
//! lights, before a field.

use super::beat::{display_width, draw_display, draw_lights, lights_width, position_text, pulse, state_word};
use super::fields::{drop_from, fields, line_of, width_of, Keep};
use super::super::kit::meter::{meter_h, Level, FLOOR_DB};
use super::super::*;

/// The branding's column, when there is room for it.
const BRAND_W: u16 = 12;
/// The play state's column: the widest word and a space.
const STATE_W: u16 = 8;
/// The master meter's block: a label, the bar, the peak.
const METER_W: u16 = 26;

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let w = area.width;
    let (x0, y0) = (area.x, area.y);
    let counting = snap.count_in_remaining > 0;

    // What fits, widest first to go: the branding, the meter, the lights.
    let brand = w >= 110;
    let meter = w >= 140;
    let pulse = pulse(&nav.tempo, snap.position_ticks);
    let light_cell = if w >= 140 { 2 } else { 1 };
    let lights_w = pulse.map_or(0, |p| lights_width(p.lights, light_cell));
    let lights = w >= 80 && lights_w > 0;

    let mut x = x0;
    if brand {
        let focused = nav.focused_pane == Pane::Transport;
        let mark = if focused { theme::amber_bright() } else { Style::default().fg(theme::highlight_val()).bg(theme::bg_val()) };
        frame.render_widget(
            Paragraph::new(Line::from(vec![Span::styled("\u{25C6} ", mark), Span::styled("phosphor", theme::branding())])),
            Rect::new(x, y0, BRAND_W, 1),
        );
        let song = nav.song_name.as_deref().unwrap_or("untitled");
        let song = phosphor_app::state::elide_right(song, usize::from(BRAND_W - 1));
        frame.render_widget(Paragraph::new(Span::styled(song, theme::muted())), Rect::new(x, y0 + 1, BRAND_W, 1));
        x += BRAND_W;
    }

    let (word, style) = state_word(snap.playing, snap.recording, counting, nav.audio_struggling);
    frame.render_widget(Paragraph::new(Span::styled(word, style)), Rect::new(x, y0, STATE_W.min(w.saturating_sub(x - x0)), 1));
    x += STATE_W;

    // The beat lights, or — a bar too long for them — its beat as a number.
    let buf_right = x0 + w;
    if lights && x + lights_w + 2 < buf_right {
        if let Some(p) = pulse {
            draw_lights(frame.buffer_mut(), x, y0, 2, light_cell, p, snap.playing);
        }
        x += lights_w + 2;
    }

    // The big display: the position, or the count-in counting down.
    let shown = if counting {
        format!("-{}", super::fields::count_in_beats(nav, snap))
    } else {
        position_text(&nav.tempo, snap.position_ticks)
    };
    let led_w = display_width(&shown);
    if x + led_w + 2 < buf_right {
        draw_display(frame.buffer_mut(), x, y0, &shown, counting);
        x += led_w + 2;
    }

    // The master meter at the right, the fields and the strip between.
    let right = if meter { buf_right.saturating_sub(METER_W) } else { buf_right };
    if meter {
        master_meter(frame, Rect::new(right + 1, y0, METER_W - 1, 2), nav);
    }
    let middle_w = right.saturating_sub(x + 1);
    if middle_w == 0 {
        return;
    }

    // Row one: the fields, least first to go until they fit.
    let mut row = fields(nav, snap, true);
    for keep in [Keep::Spare, Keep::Rest, Keep::Meter, Keep::Here, Keep::Song, Keep::Live] {
        if width_of(&row) <= usize::from(middle_w) {
            break;
        }
        drop_from(&mut row, keep);
    }
    frame.render_widget(Paragraph::new(line_of(row)), Rect::new(x, y0, middle_w, 1));

    // Row two: the clock, then the song.
    let clock = super::clock(nav, snap);
    let clock_w = clock.chars().count() as u16 + 2;
    frame.render_widget(Paragraph::new(Span::styled(clock, theme::muted())), Rect::new(x, y0 + 1, clock_w.min(middle_w), 1));
    if middle_w > clock_w {
        super::minimap::render(frame.buffer_mut(), Rect::new(x + clock_w, y0 + 1, middle_w - clock_w, 1), nav, snap);
    }
}

/// The master's meter: left and right over two rows, the held peak since
/// playback started in dBFS (red from full scale up), the clip light at
/// the bar's end. A peak, not a loudness: no LUFS is measured live, and a
/// loudness number that is not one is worse than none.
fn master_meter(frame: &mut Frame, area: Rect, nav: &NavState) {
    let Some(index) = nav.tracks.iter().rposition(|t| t.kind == TrackKind::Master) else { return };
    let track = &nav.tracks[index];
    let (l, r) = track.vu_levels();
    let held = nav.meters.at(index);
    let db = |v: f32| if v > 0.0 && v.is_finite() { 20.0 * v.log10() } else { FLOOR_DB - 1.0 };
    // The label and a space before the bar; a space and `-10.2 pk` after.
    let bar_w = area.width.saturating_sub(11);
    let buf = frame.buffer_mut();
    for (row, (label, level)) in [("L", l), ("R", r)].into_iter().enumerate() {
        let y = area.y + row as u16;
        let label_s = theme::muted();
        super::super::kit::put_str(buf, area.x, y, label, label_s);
        let peak = if held.tick() > 0.0 { db(held.tick()) } else { FLOOR_DB - 1.0 };
        meter_h(buf, area.x + 2, y, bar_w, Level { db: db(level), peak_db: peak, clipped: held.clipped }, theme::bg_val());
    }
    // The held peak, on the right row: the number a gain is set by.
    let peak = db(held.max);
    let (text, style) = if held.max <= 0.0 {
        ("  -\u{221E} pk".to_string(), theme::dim())
    } else if peak >= 0.0 {
        (format!("{peak:>+4.1} pk"), Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD))
    } else {
        (format!("{peak:>4.1} pk"), theme::normal())
    };
    super::super::kit::put_str(buf, area.x + 3 + bar_w, area.y + 1, &text, style);
}
