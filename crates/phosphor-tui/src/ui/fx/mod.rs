//! UI rendering: the effect chain, and the panels and faces behind its slots.
//!
//! # Two views of one chain
//!
//! The narrow `[trk fx]` column on the left is the chain: six slots at most,
//! their types, a small picture of what each is doing, and whether each
//! one's bypass switch is thrown. Enter on a slot opens it in the wide pane
//! on the right — the same room the instrument panel and the step grid use,
//! and for the same reason: an eight-band parametric does not fit in
//! twenty-four columns and should not be asked to.
//!
//! # Panel or face
//!
//! The EQ, the compressor, the reverb and the delay have a face as well as
//! a panel (see `phosphor_app::device`): one picture as big as the pane, and
//! eight knobs. The panel is every control at once beside a smaller picture.
//! Each effect's file draws both; the list panel and the list face they
//! share are here.

use super::*;

use phosphor_app::state::{FxInstance, FxType, FxView};
use ratatui::buffer::Buffer;

use crate::ui::device::face::{self, Face, FaceKnob};

mod comp;
mod delay;
mod eq;
mod filter;
mod gate;
mod limiter;
mod pitch;
mod rack;
mod reverb;
mod saturator;
mod sends;
mod tape;
mod time;
mod utility;
mod vintage;
mod vocoder;

pub(crate) use filter::{
    filter_hints, filter_row_live, filter_row_name, filter_why_not, FILTER_LIST_ORDER, FILTER_ROWS, FILTER_ROW_KEY,
};
pub(crate) use gate::{gate_hints, gate_listening, gate_row_live, gate_row_name, gate_why_not, GATE_ROWS, GATE_ROW_KEY, GATE_ROW_LISTEN};
pub(crate) use pitch::pitch_why_not;
pub(crate) use utility::{utility_row_name, utility_why_not};
pub(crate) use vocoder::{vocoder_hints, voc_row_live, voc_row_name, voc_why_not, VOC_LIST_ORDER, VOC_ROWS, VOC_ROW_KEY};
pub(crate) use time::time_why_not;
pub(crate) use limiter::{listening as limiter_listening, LIMITER_ROWS, LIMITER_ROW_LISTEN};
#[cfg(test)]
pub(crate) use comp::comp_key_label;
pub(crate) use comp::{comp_row_name, COMP_LIST_ORDER, COMP_ROWS, COMP_ROW_KEY, COMP_ROW_KEY_LISTEN};
pub(crate) use delay::delay_why_not;
pub(crate) use eq::{CONTROL_NAMES, FACE_KNOBS as EQ_FACE_KNOBS};
pub(crate) use reverb::reverb_algorithm;

/// The narrowest panel that splits a list of knobs into two columns, in
/// columns of the pane.
pub(crate) const WIDE_PANEL: usize = 95;

/// Whether a pane this wide draws a list of knobs in two columns.
#[must_use]
fn is_wide(pane_width: usize) -> bool {
    pane_width >= WIDE_PANEL
}

// ── The chain ──

/// Where a slot's small picture starts in the chain list's rows.
const THUMB_X: u16 = 15;

/// The columns a slot's name has before its picture: the row's marker and
/// switch take five, and one stays blank.
const NAME_ROOM: usize = THUMB_X as usize - 6;

/// Whether a slot's row carries a picture: an effect in the signal path,
/// one that has a picture, in a column wide enough to show it.
fn pictured(slot: &FxInstance, area: Rect) -> bool {
    slot.is_active() && slot.fx_type.plugin().is_none() && area.width >= THUMB_X + 4
}

/// The slot list in the narrow column.
pub(in crate::ui) fn render_fx_chain(frame: &mut Frame, area: Rect, nav: &NavState, focused: bool, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    // Each line's hits, laid down once the rack knows how far it is
    // scrolled: a row picks its slot, and an effect's switch — the dot
    // after the marker — throws its bypass, as `b` does.
    let mut pending: Vec<(Rect, usize, Target)> = Vec::new();
    let slot_hit = |pending: &mut Vec<(Rect, usize, Target)>, line: usize, slot: usize, switch: bool| {
        pending.push((area, line, Target::Row(List::Rack, slot)));
        if switch {
            pending.push((Rect { x: area.x + 3, width: 1, ..area }.intersection(area), line, Target::RowKey(List::Rack, slot, 'b')));
        }
    };
    let chain = nav.fx_chain_here();
    // A circle's rack is its chain alone: the MIDI rack and the LFOs are
    // its track's, and a loop has neither.
    let track = nav.current_track().filter(|_| nav.loop_fx().is_none());
    let midi: &[crate::state::MidiFxInstance] = track.map(|t| t.midi_fx.as_slice()).unwrap_or(&[]);
    let lfo_count = track.map_or(0, |t| t.lfos.len());
    let hardware = track.is_some_and(|t| t.external_out().is_some());
    let sends_follow = track.is_some_and(|t| nav.sends_rows(t) > 0);
    let total = nav.rack_len().max(1);
    let cursor = nav.clip_view.fx_cursor.min(total - 1);

    let mut lines: Vec<Line> = Vec::new();
    if chain.is_empty() && midi.is_empty() && lfo_count == 0 {
        lines.push(Line::from(Span::styled("  (no fx)", theme::dim())));
        lines.push(Line::from(Span::styled("  a \u{2014} add one", theme::muted())));
        // Where the sends block follows, it is the room's to use.
        if !sends_follow {
            lines.push(Line::from(""));
            let (first, second) = if nav.loop_fx().is_some() { ("  the loop plays", "  through these") } else { ("  works on tracks,", "  returns, master") };
            lines.push(Line::from(Span::styled(first, theme::dim())));
            lines.push(Line::from(Span::styled(second, theme::dim())));
        }
    } else {
        // The MIDI rack leads, drawn the same way with a marker: these run
        // on the notes, before the instrument.
        for (index, slot) in midi.iter().enumerate() {
            let here = focused && cursor == index;
            let open = nav.clip_view.fx.midi_slot == Some(index);
            // Switched on, rather than in the signal path: the wingman is
            // never in it, and its switch still shows or hides its keys.
            let on = !slot.bypass;
            let style = if here {
                theme::amber_bright().add_modifier(Modifier::BOLD)
            } else if on {
                theme::normal()
            } else {
                theme::dim()
            };
            // The wingman plays no notes, so it says what it does show.
            let tag = match (on, slot.fx_type.in_signal_path()) {
                (false, _) => "byp",
                (true, true) => "midi",
                (true, false) => "keys",
            };
            slot_hit(&mut pending, lines.len(), index, true);
            lines.push(Line::from(vec![
                Span::styled(if here { " \u{25B6} " } else { "   " }, style),
                Span::styled(if on { "\u{25CF} " } else { "\u{25CB} " }, if on { style } else { theme::dim() }),
                // A space always follows the name, so a long one never runs
                // into its tag.
                Span::styled(format!("{:<5} ", slot.fx_type.label()), style),
                Span::styled(tag, theme::dim()),
                Span::styled(if open { "\u{25B8}" } else { "" }, theme::amber()),
            ]));
        }
        for (index, slot) in chain.iter().enumerate() {
            let index_all = midi.len() + index;
            // A name that would run under its picture gives way to it:
            // `vintage…` and the curve, rather than the curve over the name.
            let label = slot.fx_type.label();
            let label = if pictured(slot, area) && label.chars().count() > NAME_ROOM {
                let kept: String = label.chars().take(NAME_ROOM - 1).collect();
                format!("{}\u{2026}", kept.trim_end())
            } else {
                label.to_string()
            };
            let here = focused && cursor == index_all;
            let open = nav.clip_view.fx.slot == Some(index);
            // A plugin that cannot be played is red wherever it is listed,
            // the cursor included, so a silent slot is never mistaken for one
            // that is working.
            let missing = slot.fx_type.plugin().is_some() && phosphor_app::plugins::slot_is_silent(slot.plugin.as_ref());
            let style = if missing {
                let red = super::missing_style();
                if here { red.add_modifier(Modifier::BOLD) } else { red }
            } else if here {
                theme::amber_bright().add_modifier(Modifier::BOLD)
            } else if slot.is_active() && !hardware {
                theme::normal()
            } else {
                // Bypassed, or on a hardware synth's track, where no sound
                // comes through it.
                theme::dim()
            };
            slot_hit(&mut pending, lines.len(), index_all, true);
            lines.push(Line::from(vec![
                Span::styled(if here { " \u{25B6} " } else { "   " }, style),
                // The switch, as a switch: a filled dot is an effect in the
                // signal path and a hollow one is an effect standing beside
                // it. The word is there too, because a glyph on its own is a
                // thing a player has to have been told about.
                Span::styled(
                    if slot.is_active() { "\u{25CF} " } else { "\u{25CB} " },
                    if slot.is_active() { style } else { theme::dim() },
                ),
                Span::styled(format!("{label:<6}"), style),
                // A space first: a six-letter name fills its column.
                Span::styled(if slot.is_active() { "" } else { " byp" }, theme::dim()),
                Span::styled(if open { "\u{25B8}" } else { "" }, theme::amber()),
            ]));
        }
        if chain.len() < phosphor_core::fx::MAX_FX_SLOTS {
            lines.push(Line::from(Span::styled("   a \u{2014} add", theme::dim())));
        }
        // The LFOs on the track's controls, under the effects.
        if let Some(track) = track {
            for (index, place) in track.lfos.iter().enumerate() {
                let here = focused && cursor == midi.len() + chain.len() + index;
                slot_hit(&mut pending, lines.len(), midi.len() + chain.len() + index, false);
                lines.push(super::lfo::lfo_row(nav, track, place, here, w));
            }
        }
    }
    // A return nothing feeds is silent whatever is on it: said under its
    // rack for as long as it lasts, so effects put there are not taken
    // for broken.
    if let Some(slot) = track.and_then(|t| t.return_slot()).filter(|&slot| !nav.return_is_fed(slot)) {
        let letter = nav.return_letter(slot).unwrap_or('?');
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!("  nothing sends to {letter}"), theme::normal())));
        lines.push(Line::from(Span::styled(format!("  turn up send {letter}"), theme::dim())));
    }
    // The sends, under it all, as a console's sit under its inserts.
    let sends_cursor = track.and_then(|track| sends::block(&mut lines, &mut pending, area, nav, track, focused));

    // On a send, its own keys: what turns it, in the law it reads in.
    let on_send = matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(crate::state::RackSlot::Send(_)));
    if focused && on_send {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("  h/l 1%  H/L 10%", theme::dim())));
        lines.push(Line::from(Span::styled("  0-9 type  d off", theme::dim())));
        lines.push(Line::from(Span::styled("  y/p copy all sends", theme::dim())));
    } else if focused {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("  enter open  m/b mute", theme::dim())));
        lines.push(Line::from(Span::styled("  [ ] order  d remove", theme::dim())));
        // A circle's chain is the playground's and copies nowhere.
        if track.is_some() {
            lines.push(Line::from(Span::styled("  y/p copy  Y/P chain", theme::dim())));
        }
        if !midi.is_empty() {
            lines.push(Line::from(Span::styled("  c commit midi \u{2192} notes", theme::dim())));
        }
    }
    // Scrolled so the cursor's row is in sight: a rack of effects, LFOs and
    // eight sends is taller than a small screen's column. The chain's rows
    // lead it, so only a cursor down in the sends scrolls.
    let offset = sends_cursor.map_or(0, |line| (line + 1).saturating_sub(h));
    for (rect, line, target) in pending {
        if line >= offset {
            hits.line(rect, line - offset, target);
        }
    }
    let lines: Vec<Line> = lines.into_iter().skip(offset).take(h).collect();
    frame.render_widget(Paragraph::new(lines), area);

    // Each effect's picture, small, at the end of its row: what it is doing
    // to the sound, read without opening it.
    let Some(ink) = crate::ui::device::ink_here(nav) else { return };
    for (index, slot) in chain.iter().enumerate() {
        let Some(row) = (midi.len() + index).checked_sub(offset) else { continue };
        let y = area.y + row as u16;
        if y >= area.bottom() || !pictured(slot, area) {
            continue;
        }
        let r = Rect::new(area.x + THUMB_X, y, area.width - THUMB_X - 1, 1);
        thumb(frame.buffer_mut(), r, nav, index, ink);
    }
}

/// An effect's picture at a tile's or a row's size; nothing for an effect
/// with no picture.
pub(crate) fn thumb(buf: &mut Buffer, area: Rect, nav: &NavState, slot: usize, ink: Color) {
    let Some(fx) = nav.fx_chain_here().get(slot) else { return };
    let params = &fx.params;
    match fx.fx_type {
        FxType::Eq => eq::thumb(buf, area, params, f64::from(nav.sample_rate.max(8_000)), ink),
        FxType::Compressor => comp::thumb(buf, area, fx, ink, phosphor_app::sidechain::panel_keyed(nav)),
        FxType::Delay => delay::picture(buf, area, params, f64::from(nav.tempo_bpm), ink),
        FxType::Reverb => reverb::picture(buf, area, params, ink),
        FxType::Tape => tape::picture(buf, area, params, ink),
        FxType::VintageSampler => vintage::picture(buf, area, params, ink),
        FxType::TimeProcessor => time::picture(buf, area, fx, ink),
        FxType::PitchShifter => pitch::picture(buf, area, fx, ink),
        FxType::Limiter => limiter::picture(buf, area, fx, ink),
        FxType::Vocoder => vocoder::picture(buf, area, fx, ink),
        FxType::Filter => filter::picture(buf, area, fx, nav.sample_rate, ink),
        FxType::Saturator => saturator::picture(buf, area, params, ink),
        FxType::Gate => gate::picture(buf, area, fx, ink),
        FxType::Utility => utility::picture(buf, area, params, ink),
        FxType::Plugin(_) => {}
    }
}

/// A list effect's row `row` with its value set to `value`, read the way
/// its panel reads it — what a typed value is matched against. `None` for
/// an effect that is not a list.
pub(crate) fn row_reading(nav: &NavState, fx: &FxInstance, row: usize, value: f32) -> Option<String> {
    let mut params = fx.params.clone();
    if let Some(at) = params.get_mut(row) {
        *at = value;
    }
    Some(match fx.fx_type {
        FxType::Reverb => reverb::reverb_value(&params, row),
        FxType::Delay => delay::delay_value(&params, row, f64::from(nav.tempo_bpm)),
        FxType::Compressor => comp::comp_value(nav, &params, row),
        FxType::Tape => tape::tape_value(&params, row),
        FxType::VintageSampler => vintage::value(&params, row),
        FxType::TimeProcessor => time::value(&params, row),
        FxType::PitchShifter => pitch::value(&params, row),
        FxType::Limiter => limiter::value(&params, row),
        FxType::Vocoder => vocoder::value(nav, &params, row),
        FxType::Filter => filter::value(nav, &params, row),
        FxType::Saturator => saturator::value(&params, row),
        FxType::Gate => gate::value(nav, fx, &params, row),
        FxType::Utility => utility::value(&params, row),
        FxType::Eq | FxType::Plugin(_) => return None,
    })
}

/// What the open effect's panel calls its row `row` — the name its panel
/// and its face print, from the same tables — for the hint bar's line
/// about a knob under the pointer.
pub(crate) fn open_row_name(nav: &NavState, row: usize) -> Option<String> {
    if let Some(slot) = nav.clip_view.fx.midi_slot {
        let track = nav.current_track()?;
        return Some(track.midi_fx.get(slot)?.fx_type.params().get(row)?.name.to_string());
    }
    let fx = nav.fx_chain_here().get(nav.clip_view.fx.slot?)?;
    let name = match fx.fx_type {
        FxType::Reverb => phosphor_dsp::fx::reverb::natural_param(row)?.name,
        FxType::Delay => phosphor_dsp::fx::delay::natural_param(row)?.name,
        FxType::Tape => phosphor_dsp::fx::tape::natural_param(row)?.name,
        FxType::VintageSampler => phosphor_dsp::fx::vintage_sampler::natural_param(row)?.name,
        FxType::TimeProcessor => phosphor_dsp::fx::time_processor::natural_param(row)?.name,
        FxType::PitchShifter => phosphor_dsp::fx::pitch::natural_param(row)?.name,
        FxType::Limiter => Some(limiter::row_name(row)).filter(|name| !name.is_empty())?,
        FxType::Compressor => comp_row_name(row),
        FxType::Vocoder => Some(voc_row_name(&fx.params, row)).filter(|name| !name.is_empty())?,
        FxType::Filter => Some(filter_row_name(row)).filter(|name| !name.is_empty())?,
        FxType::Saturator => phosphor_dsp::fx::saturator::natural_param(row)?.name,
        FxType::Gate => Some(gate_row_name(row)).filter(|name| !name.is_empty())?,
        FxType::Utility => Some(utility_row_name(row)).filter(|name| !name.is_empty())?,
        FxType::Plugin(id) => return Some(phosphor_app::plugins::layout(id)?.params.get(row)?.name.clone()),
        FxType::Eq => return None,
    };
    Some(name.to_string())
}

// ── The panel ──

/// One effect's panel or face, in the wide pane.
pub(in crate::ui) fn render_fx_panel(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    if nav.loop_fx().is_none() && nav.current_track().is_none() {
        return;
    }
    if let Some(mslot) = nav.clip_view.fx.midi_slot {
        let Some(track) = nav.current_track() else { return };
        super::midi_fx_panel::render(frame, area, nav, track, mslot, hits);
        return;
    }
    let Some(index) = nav.clip_view.fx.slot else {
        frame.render_widget(
            Paragraph::new(Span::styled("  no effect open \u{2014} enter on a slot in [trk fx]", theme::dim())),
            area,
        );
        return;
    };
    let (Some(slot), Some(ink)) = (nav.fx_chain_here().get(index), crate::ui::device::ink_here(nav)) else { return };

    if nav.face_here().is_some() {
        match slot.fx_type {
            FxType::Eq => return eq::render_face(frame, area, nav, slot, ink, hits),
            FxType::Compressor => return comp::render_face(frame, area, nav, slot, ink, hits),
            FxType::Reverb => return reverb::render_face(frame, area, nav, slot, ink, hits),
            FxType::Delay => return delay::render_face(frame, area, nav, slot, ink, hits),
            _ => {}
        }
    }

    // **Exhaustive, and it is the point.** There is no catch-all arm: the
    // day another effect joins the menu this match stops compiling until it
    // has a panel, which is a better guarantee than a fallback that
    // apologises at run time.
    match slot.fx_type {
        FxType::Eq => eq::render(frame, area, nav, slot, index, hits),
        FxType::Compressor => comp::render(frame, area, nav, slot, index, ink, hits),
        FxType::Reverb => reverb::render(frame, area, nav, slot, index, ink, hits),
        FxType::Delay => delay::render(frame, area, nav, slot, index, ink, hits),
        FxType::Tape => tape::render(frame, area, nav, slot, index, hits),
        FxType::VintageSampler => vintage::render(frame, area, nav, slot, index, hits),
        FxType::TimeProcessor => time::render(frame, area, nav, slot, index, ink, hits),
        FxType::PitchShifter => pitch::render(frame, area, nav, slot, index, ink, hits),
        FxType::Limiter => limiter::render(frame, area, nav, slot, index, ink, hits),
        FxType::Vocoder => vocoder::render(frame, area, nav, slot, index, ink, hits),
        FxType::Filter => filter::render(frame, area, nav, slot, index, ink, hits),
        FxType::Saturator => saturator::render(frame, area, nav, slot, index, ink, hits),
        FxType::Gate => gate::render(frame, area, nav, slot, index, ink, hits),
        FxType::Utility => utility::render(frame, area, nav, slot, index, ink, hits),
        // A plugin is a track's: one a hand-edited song put on a loop
        // passes the loop through.
        FxType::Plugin(_) if nav.loop_fx().is_some() => frame.render_widget(
            Paragraph::new(Span::styled(format!("  {}", phosphor_app::playground::fx::PLUGINS_REFUSED), theme::dim())),
            area,
        ),
        FxType::Plugin(id) => super::plugin_panel::render_fx(frame, area, nav, (slot, index), id, hits),
    }
}

/// Whether the keys are on the effect's panel or face. The clip view's
/// place is the playground's fx panel's while it has the keys.
fn panel_focused(nav: &NavState) -> bool {
    nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.clip_view.clip_tab == ClipTab::Fx
}

/// A frequency, the way an EQ says it: `30`, `2.5k`, `18k` — never `2487`.
pub(in crate::ui) fn hz_label(hz: f32) -> String {
    let hz = f64::from(hz);
    if hz >= 10_000.0 {
        format!("{:.0}k", hz / 1000.0)
    } else if hz >= 1000.0 {
        let k = hz / 1000.0;
        if (k - k.round()).abs() < 0.05 {
            format!("{k:.0}k")
        } else {
            format!("{k:.1}k")
        }
    } else {
        format!("{hz:.0}")
    }
}

/// A frequency in five columns, from an LFO's slowest to a filter's top:
/// `36mHz`, `0.4Hz`, `8.4Hz`, `248Hz`, `2.7k`. Never `0.0Hz`: a rate below
/// a tenth of a hertz reads in millihertz.
pub(in crate::ui) fn freq_label(hz: f64) -> String {
    if hz < 0.0995 {
        format!("{:.0}mHz", hz * 1000.0)
    } else if hz < 9.95 {
        format!("{hz:.1}Hz")
    } else if hz < 999.5 {
        format!("{hz:.0}Hz")
    } else {
        hz_label(hz as f32)
    }
}

/// A time the way a person reads it: tenths under ten milliseconds,
/// seconds from one.
pub(in crate::ui) fn milliseconds(ms: f32) -> String {
    if ms >= 1000.0 {
        format!("{:.1} s", ms / 1000.0)
    } else if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

/// The same in the six cells a ring's gap has: `5.0ms`, `150ms`, `1.2s`.
pub(in crate::ui) fn milliseconds_short(ms: f32) -> String {
    if ms >= 1000.0 {
        format!("{:.1}s", ms / 1000.0)
    } else if ms < 10.0 {
        format!("{ms:.1}ms")
    } else {
        format!("{ms:.0}ms")
    }
}

/// The style one cell of a panel takes.
fn cell_style(selected: bool, locked: bool, live: bool, focused: bool) -> Style {
    if selected && locked {
        // Held reads as inverse video in the theme's own colours, exactly as
        // a held knob does everywhere else in the application.
        Style::default().fg(theme::bg_val()).bg(theme::amber_bright_val()).add_modifier(Modifier::BOLD)
    } else if selected && focused {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else if !live {
        // A control this setting does not use. Greyed here and refused by
        // the keys, which is the same fact said twice on purpose.
        theme::dim()
    } else {
        theme::normal()
    }
}

/// The colour a control that is doing something alarming is drawn in: a
/// feedback setting past unity, a synced division the line had to fold in
/// half to hold, the key being monitored. Asked of the theme rather than
/// named here, so it follows the palette like everything else does.
fn alarm_style() -> Style {
    Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())
}

/// A range end, without the trailing zeros a range does not need.
pub(crate) fn trim_number(value: f32) -> String {
    if (value - value.round()).abs() < 0.005 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

// ── The panels that are a column of knobs ──

/// An effect's picture, drawn into the room it is given.
pub(in crate::ui) type Picture<'a> = &'a dyn Fn(&mut Buffer, Rect);

/// What a column-of-knobs panel needs from its effect: the reverb's, the
/// delay's, the tape's, the vintage sampler's and the compressor's are all
/// this shape, and they are drawn by one function so that they cannot drift
/// apart.
pub(in crate::ui) struct KnobList<'a> {
    /// The line that always survives: what the effect is doing overall, and
    /// the knob under the cursor in full.
    pub readout: Line<'static>,
    pub count: usize,
    /// How tall the pane must be, on a wide one, before the list splits into
    /// two columns.
    pub split_rows: usize,
    /// How wide a value cell is.
    pub width: usize,
    pub name: &'a dyn Fn(usize) -> &'static str,
    pub value: &'a dyn Fn(usize) -> String,
    /// Whether the control does anything at these settings; a dead one is
    /// greyed.
    pub live: &'a dyn Fn(usize) -> bool,
    /// Whether the control is doing something alarming, drawn in the
    /// warning colour.
    pub alarm: &'a dyn Fn(usize) -> bool,
    /// The effect's picture, drawn beside the list where the pane is wide
    /// enough for both.
    pub picture: Option<Picture<'a>>,
    /// A meter under the readout, for an effect whose working is a level.
    pub meter: Option<Line<'static>>,
    /// The order the controls are listed in, and a heading over a group of
    /// them.
    pub order: ListOrder<'a>,
}

/// The order a list panel's controls are drawn and walked in, when it is
/// not their own: the compressor gathers its sidechain rows under one
/// heading, its filter after its source.
#[derive(Clone, Copy)]
pub(crate) struct ListOrder<'a> {
    /// The controls in the order drawn; empty is their own order.
    pub rows: &'a [usize],
    /// A heading drawn over the control at this place in the order.
    pub section: Option<(usize, &'static str)>,
}

impl ListOrder<'_> {
    /// Every control in its own order, no heading.
    pub const PLAIN: ListOrder<'static> = ListOrder { rows: &[], section: None };

    /// The control drawn at place `at` of `count`.
    #[must_use]
    pub fn row(&self, at: usize) -> usize {
        self.rows.get(at).copied().unwrap_or(at)
    }

    /// Where control `row` is drawn.
    #[must_use]
    pub fn place(&self, row: usize) -> usize {
        self.rows.iter().position(|&r| r == row).unwrap_or(row)
    }

    /// The control `delta` places on from `row`, held to the `count` there
    /// are: what j and k walk.
    #[must_use]
    pub fn step(&self, row: usize, delta: i32, count: usize) -> usize {
        let at = (self.place(row) as i32 + delta).clamp(0, count as i32 - 1) as usize;
        self.row(at)
    }

    /// The lines drawn, in order: each a control, or the heading.
    fn lines(&self, count: usize) -> Vec<Option<usize>> {
        let mut lines: Vec<Option<usize>> = (0..count).map(|at| Some(self.row(at))).collect();
        if let Some((at, _)) = self.section.filter(|(at, _)| *at <= count) {
            lines.insert(at, None);
        }
        lines
    }
}

/// The narrowest pane that has a picture beside its list.
const PICTURE_PANE_W: u16 = 72;

/// Draw a column-of-knobs panel: the readout, the bypass note when the slot
/// is bypassed, the knobs in one column or two, the keys — and the picture
/// beside them where there is room.
pub(in crate::ui) fn render_knob_list(frame: &mut Frame, area: Rect, nav: &NavState, (slot, index): (&FxInstance, usize), list: KnobList<'_>, hits: &mut HitMap) {
    let picture = list.picture.filter(|_| area.width >= PICTURE_PANE_W && area.height >= 8);
    let (list_area, picture_area) = match picture {
        Some(_) => {
            let pw = (area.width * 2 / 5).min(64);
            (Rect { width: area.width - pw - 1, ..area }, Some(Rect { x: area.right() - pw, y: area.y + 1, width: pw, height: area.height - 1 }))
        }
        None => (area, None),
    };
    let (w, h) = (list_area.width as usize, list_area.height as usize);
    let view = &nav.clip_view.fx;
    let focused = panel_focused(nav);
    let cursor = view.band.min(list.count - 1);

    let mut lines: Vec<Line> = vec![fit_line(list.readout, usize::from(area.width))];
    if let Some(meter) = list.meter {
        lines.push(meter);
    }
    if slot.bypass {
        lines.push(Line::from(Span::styled("  bypassed \u{2014} b puts it back in the signal path", theme::dim())));
    }
    lines.push(Line::from(""));

    // Two columns where there is room, one where there is not. The list is
    // the same entries either way: what changes is how many rows it costs.
    // A heading is a line of the list like a control is.
    let entries = list.order.lines(list.count);
    let columns = if is_wide(w) && h >= list.split_rows { 2 } else { 1 };
    let rows = entries.len().div_ceil(columns);
    let visible = h.saturating_sub(lines.len() + 1).max(1);
    let cursor_line = entries.iter().position(|e| *e == Some(cursor)).unwrap_or(cursor);
    let first_row =
        if columns == 1 { cursor_line.saturating_sub(visible.saturating_sub(1)).min(rows.saturating_sub(1)) } else { 0 };
    let cell_width = 8 + list.width;

    for row in first_row..rows {
        if lines.len() + 1 > h {
            break;
        }
        let mut spans: Vec<Span> = Vec::new();
        for column in 0..columns {
            let Some(&entry) = entries.get(column * rows + row) else { continue };
            let Some(control) = entry else {
                let heading = list.order.section.map_or("", |(_, name)| name);
                spans.push(Span::styled(format!("{:<cell_width$}", format!(" \u{2500}\u{2500} {heading} \u{2500}\u{2500}")), theme::muted()));
                if column + 1 < columns {
                    spans.push(Span::styled("  ", theme::dim()));
                }
                continue;
            };
            let here = cursor == control;
            let x = spans.iter().map(Span::width).sum::<usize>();
            spans.push(Span::styled(
                row_name(nav, index, control, (list.name)(control), here),
                if here && focused { theme::amber_bright() } else { theme::dim() },
            ));
            spans.push(Span::styled(
                format!("{:<width$}", (list.value)(control), width = list.width),
                if (list.alarm)(control) { alarm_style() } else { cell_style(here, view.locked, (list.live)(control), focused) },
            ));
            // The control's name and value, where this row put them.
            let cell = spans.iter().map(Span::width).sum::<usize>() - x;
            let column_area = Rect { x: list_area.x + x as u16, width: if columns == 1 { list_area.width } else { cell as u16 }, ..list_area };
            hits.line(column_area.intersection(list_area), lines.len(), Target::Control(Control::Fx(control)));
            if column + 1 < columns {
                spans.push(Span::styled("  ", theme::dim()));
            }
        }
        lines.push(Line::from(spans));
    }

    if lines.len() < h {
        lines.push(Line::from(Span::styled(
            if view.locked {
                "  held \u{00b7} h/l adjusts \u{00b7} H/L strides \u{00b7} esc lets go"
            } else {
                "  j/k picks \u{00b7} h/l adjusts \u{00b7} H/L strides \u{00b7} enter holds"
            },
            theme::dim(),
        )));
    }

    lines.truncate(h);
    // The readout spans the pane; the rest stays in the list's column.
    let readout = lines.remove(0);
    frame.render_widget(Paragraph::new(readout), Rect { height: 1, ..area });
    frame.render_widget(Paragraph::new(lines), Rect { y: list_area.y + 1, height: list_area.height.saturating_sub(1), ..list_area });
    if let (Some(draw), Some(r)) = (picture, picture_area) {
        draw(frame.buffer_mut(), r);
    }
}

/// A row's name on a list panel — `▸decay  ` — with the `∿` its control
/// carries when an LFO is on it. `slot` is the effect's place in the chain.
fn row_name(nav: &NavState, slot: usize, control: usize, name: &str, here: bool) -> String {
    let mark = nav.current_track().filter(|_| nav.loop_fx().is_none()).map_or_else(Default::default, |track| {
        super::lfo::Mark::of(nav, track, phosphor_app::lfo::Target::Effect { slot, param: control })
    });
    format!("{}{}", if here { "\u{25B8}" } else { " " }, mark.name(name, 7))
}

// ── The faces that are a list of knobs ──

/// What a list effect's face needs: its rows, read the way its panel reads
/// them, and where each knob points.
pub(in crate::ui) struct ListFace<'a> {
    pub title: String,
    /// The page names; each page is the next eight rows.
    pub pages: &'a [&'a str],
    pub count: usize,
    pub name: &'a dyn Fn(usize) -> &'static str,
    pub value: &'a dyn Fn(usize) -> String,
    pub live: &'a dyn Fn(usize) -> bool,
    /// Where the row's knob points, 0..1, and whether it is centred.
    pub position: &'a dyn Fn(usize) -> (f32, bool),
    pub picture: &'a dyn Fn(&mut Buffer, Rect),
    /// The order the knobs come in, as the panel lists them.
    pub order: ListOrder<'a>,
}

/// A row's knob position from its natural range: across it, and centred
/// when the range runs either side of zero. Frequencies and times that span
/// decades turn logarithmically, as their knobs do.
#[must_use]
pub(in crate::ui) fn natural_position(value: f32, min: f32, max: f32) -> (f32, bool) {
    if max <= min {
        return (0.0, false);
    }
    if min > 0.0 && max / min >= 50.0 {
        return (((value.max(min) / min).ln() / (max / min).ln()).clamp(0.0, 1.0), false);
    }
    (((value - min) / (max - min)).clamp(0.0, 1.0), min < 0.0 && max > 0.0)
}

/// Draw a list effect's face: the chain, then the face, its pages the rows
/// eight at a time and the cursor's row its selected knob.
pub(in crate::ui) fn render_list_face(frame: &mut Frame, area: Rect, nav: &NavState, ink: Color, f: ListFace<'_>, hits: &mut HitMap) {
    let cursor = nav.clip_view.fx.band.min(f.count.saturating_sub(1));
    let place = f.order.place(cursor);
    let page = place / phosphor_app::device::sections::PAGE;
    let start = page * phosphor_app::device::sections::PAGE;
    let end = (start + phosphor_app::device::sections::PAGE).min(f.count);
    let knobs = (start..end)
        .map(|at| {
            let row = f.order.row(at);
            let (value, bipolar) = (f.position)(row);
            FaceKnob { name: (f.name)(row).to_string(), value, bipolar, text: (f.value)(row), live: (f.live)(row), swing: None }
        })
        .collect();
    let readout = Line::from(vec![
        Span::styled(format!(" {} ", (f.name)(cursor)), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled((f.value)(cursor), theme::bright()),
    ]);
    let chain = crate::ui::device::chain::render(frame.buffer_mut(), area, nav, hits);
    let rest = Rect { y: area.y + chain, height: area.height.saturating_sub(chain), ..area };
    face::draw(
        frame.buffer_mut(),
        rest,
        &Face {
            title: f.title,
            pages: f.pages.to_vec(),
            page,
            knobs,
            selected: Some(place - start),
            readout,
            ink,
            picture: f.picture,
        },
        panel_focused(nav),
        hits,
        &|knob| Control::Fx(f.order.row(start + knob)),
    );
}

#[cfg(test)]
mod tests {
    use super::freq_label;

    /// From the Juno-106's slowest LFO to a filter's top, never `0.0Hz`, and
    /// never wider than the five columns a narrow panel leaves a reading.
    #[test]
    fn a_frequency_reads_in_five_columns_from_millihertz_up() {
        for (hz, want) in [(0.036, "36mHz"), (0.36, "0.4Hz"), (8.4, "8.4Hz"), (29.5, "30Hz"), (248.0, "248Hz"), (2_700.0, "2.7k"), (50_000.0, "50k")] {
            assert_eq!(freq_label(hz), want);
        }
        for step in 0..2_000 {
            let hz = 0.01 * 1.01f64.powi(step);
            assert!(freq_label(hz).chars().count() <= 5, "{hz} reads {}", freq_label(hz));
        }
    }
}
