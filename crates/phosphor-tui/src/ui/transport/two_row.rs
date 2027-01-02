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
use super::fields::{fields, fit, line_of, register, width_of, Give, Keep};
use super::super::kit::meter::{dbfs, meter_h, peak_words, Level};
use super::super::motion::readout;
use super::super::*;

/// The branding's column, when there is room for it.
const BRAND_W: u16 = 12;
/// The play state's column: the widest word and a space.
const STATE_W: u16 = 8;
/// The master meter's block: a label, the bar, the peak.
const METER_W: u16 = 26;

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let w = area.width;
    let (x0, y0) = (area.x, area.y);
    let counting = snap.count_in_remaining > 0;

    // What fits, widest first to go: the branding, the meter, the lights —
    // judged on the screen's width, which the bar runs to the edge of
    // whatever the buttons at its left take.
    let screen_w = area.right();
    let brand = screen_w >= 110;
    let meter = screen_w >= 140;
    let pulse = pulse(&nav.tempo, snap.position_ticks);
    let light_cell = if screen_w >= 140 { 2 } else { 1 };
    let lights_w = pulse.map_or(0, |p| lights_width(p.lights, light_cell));
    let lights = screen_w >= 80 && lights_w > 0;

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

    let outside = nav.punch_range().is_some_and(|(from, to)| !(from..to).contains(&snap.position_ticks));
    let (word, style) = state_word(snap.playing, snap.recording, counting, nav.audio_struggling, outside);
    let state = Rect::new(x, y0, STATE_W.min(w.saturating_sub(x - x0)), 1);
    frame.render_widget(Paragraph::new(Span::styled(word, style)), state);
    let word_at = Rect { width: (word.chars().count() as u16).min(state.width), ..state };
    hits.add(word_at, Target::PlayStop);
    // In a window the state burns brightest while something is happening;
    // a recording throbs with the beat, brightest as each one lands.
    if snap.playing || snap.recording || counting {
        let throb = if snap.recording || counting { pulse.map_or(1.0, |p| 0.55 + 0.45 * (1.0 - p.frac)) } else { 1.0 };
        crate::pixels::light(word_at, crate::pixels::HOT * throb);
        // Words take little of a light (so they stay sharp), so the state
        // gets an aura of its own colour behind its letters.
        if let Some(colour) = style.fg {
            crate::pixels::add(frame.buffer_mut(), word_at, crate::pixels::Takes::Nothing, |pen| {
                let (x0, y) = (f32::from(word_at.x) + 0.3, f32::from(word_at.y) + 0.5);
                let at = [x0, y, f32::from(word_at.right()) - 0.3, y];
                pen.shape(crate::pixels::Shape::Glow { at, soft: 8.0, ink: crate::pixels::Ink::faded(colour, (55.0 * throb) as u8) });
            });
        }
    }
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
        // Right-aligned to the whole count's digits; a missing digit is
        // three cells of space, a digit's width in the display.
        let (beats, w) = super::fields::count_in_beats(nav, snap);
        let digits = beats.to_string();
        format!("{}-{digits}", " ".repeat(3 * w.saturating_sub(digits.len())))
    } else {
        position_text(&nav.tempo, snap.position_ticks)
    };
    let led_w = display_width(&shown);
    if x + led_w + 2 < buf_right {
        draw_display(frame.buffer_mut(), x, y0, &shown, counting);
        if snap.playing || counting {
            // Brighter than at rest, short of the state's heat: lamps this
            // close together run into one blur if lit any harder.
            crate::pixels::light(Rect::new(x, y0, led_w, 2), crate::pixels::PANEL * 1.35);
        }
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
    // Row one: the fields, least first to go until they fit — the short
    // labels before any switch goes, and the section, chord and signature,
    // which the ruler and the strip also show, before the limiter's
    // readout, which nothing else on this row does. Motion's activity
    // bars stand at its right, kept whole, and give way together once
    // the short labels and the section and chord — which the ruler shows
    // too — have not made room for them.
    let mut row = fields(nav, snap, true);
    let gives: [Give<()>; 9] = [
        Give::Fields(Keep::Spare),
        Give::Fields(Keep::Rest),
        Give::Short,
        Give::Fields(Keep::Here),
        Give::Layout(()),
        Give::Fields(Keep::Song),
        Give::Fields(Keep::Meter),
        Give::Fields(Keep::Switch),
        Give::Fields(Keep::Live),
    ];
    let mut bars_w = readout::bars_width(nav, screen_w);
    let bars_room = |bars_w: u16| if bars_w > 0 { bars_w + readout::BARS_GAP } else { 0 };
    fit(
        &mut row,
        &mut bars_w,
        &gives,
        |row, &bars_w| width_of(row) + usize::from(bars_room(bars_w)) <= usize::from(middle_w),
        |bars_w, ()| *bars_w = 0,
    );
    let fields_w = middle_w.saturating_sub(bars_room(bars_w));
    if bars_w > 0 {
        readout::draw_bars(frame.buffer_mut(), Rect::new(x + middle_w - bars_w, y0, bars_w, 1), nav);
    }
    register(&row, x, y0, fields_w, hits);
    frame.render_widget(Paragraph::new(line_of(row)), Rect::new(x, y0, fields_w, 1));

    // Row two: the clock, what the track under the cursor is sounding,
    // then the song — the readout given up first when the strip would be
    // left too narrow to read.
    let clock = super::clock(nav, snap);
    let mut at = clock.chars().count() as u16 + 2;
    frame.render_widget(Paragraph::new(Span::styled(clock, theme::muted())), Rect::new(x, y0 + 1, at.min(middle_w), 1));
    let sounding_w = readout::sounding_width(nav, middle_w.saturating_sub(at + STRIP_LEAST + 1));
    if sounding_w > 0 {
        readout::draw_sounding(frame.buffer_mut(), Rect::new(x + at, y0 + 1, sounding_w, 1), nav);
        at += sounding_w + 1;
    }
    if middle_w > at {
        super::minimap::render_clickable(frame.buffer_mut(), Rect::new(x + at, y0 + 1, middle_w - at, 1), nav, snap, hits);
    }
}

/// The narrowest the song strip is left beside the sounding notes.
const STRIP_LEAST: u16 = 20;

/// The master's meter: left and right over two rows, the held peak since
/// playback started in dBFS (red from full scale up), the clip light at
/// the bar's end. A peak, not a loudness: LUFS is measured only while the
/// master's page is up (see `master_panel`), and a loudness number here
/// that was not one would be worse than none.
fn master_meter(frame: &mut Frame, area: Rect, nav: &NavState) {
    let Some(index) = nav.tracks.iter().rposition(|t| t.kind == TrackKind::Master) else { return };
    let track = &nav.tracks[index];
    let (l, r) = track.vu_levels();
    let held = nav.meters.at(index);
    // The label and a space before the bar; a space and `-10.2 pk` after.
    let bar_w = area.width.saturating_sub(11);
    let buf = frame.buffer_mut();
    for (row, (label, level)) in [("L", l), ("R", r)].into_iter().enumerate() {
        let y = area.y + row as u16;
        super::super::kit::put_str(buf, area.x, y, label, theme::muted());
        let level = Level { db: dbfs(level), peak_db: dbfs(held.tick()), clipped: held.clipped };
        meter_h(buf, area.x + 2, y, bar_w, level, theme::bg_val());
    }
    // The held peak, on the right row: the number a gain is set by, red
    // from full scale up.
    let style = if held.max <= 0.0 {
        theme::dim()
    } else if dbfs(held.max) >= 0.0 {
        Style::default().fg(theme::glow().clip).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
    } else {
        theme::normal()
    };
    super::super::kit::put_str(buf, area.x + 3 + bar_w, area.y + 1, &format!("{} pk", peak_words(held.max)), style);
}
