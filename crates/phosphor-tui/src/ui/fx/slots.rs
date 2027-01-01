//! UI rendering: the rack's slot list in the narrow column — a strip's MIDI
//! effects, its inserts, its LFOs and its sends; a circle's chain; a Dream
//! layer's effects and sends — each with the switch a click throws and a
//! small picture of what it is doing.

use super::*;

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
    // A circle's rack is its chain alone, and a Dream layer's its chain and
    // its sends: the MIDI rack and the LFOs are the track's.
    let track = nav.current_track().filter(|_| !nav.chain_borrowed());
    let layer = nav.rack_layer();
    let midi: &[crate::state::MidiFxInstance] = track.map(|t| t.midi_fx.as_slice()).unwrap_or(&[]);
    let lfo_count = track.map_or(0, |t| t.lfos.len());
    let hardware = track.is_some_and(|t| t.external_out().is_some());
    let sends_follow = track.is_some_and(|t| nav.sends_rows(t) > 0) || layer.is_some_and(|_| nav.returns().count() > 0);
    let total = nav.rack_len().max(1);
    let cursor = nav.clip_view.fx_cursor.min(total - 1);

    let mut lines: Vec<Line> = Vec::new();
    if chain.is_empty() && midi.is_empty() && lfo_count == 0 {
        lines.push(Line::from(Span::styled("  (no fx)", theme::dim())));
        lines.push(Line::from(Span::styled("  a \u{2014} add one", theme::muted())));
        // Where the sends block follows, it is the room's to use.
        if !sends_follow {
            lines.push(Line::from(""));
            let (first, second) = if nav.loop_fx().is_some() {
                ("  the loop plays", "  through these")
            } else if layer.is_some() {
                ("  the layer plays", "  through these")
            } else {
                ("  works on tracks,", "  returns, master")
            };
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
                let red = crate::ui::missing_style();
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
        // A layer takes a short chain of its own.
        let room = if layer.is_some() { phosphor_app::dream::fx::LAYER_FX_SLOTS } else { phosphor_core::fx::MAX_FX_SLOTS };
        if chain.len() < room {
            lines.push(Line::from(Span::styled("   a \u{2014} add", theme::dim())));
        }
        // The LFOs on the track's controls, under the effects.
        if let Some(track) = track {
            for (index, place) in track.lfos.iter().enumerate() {
                let here = focused && cursor == midi.len() + chain.len() + index;
                slot_hit(&mut pending, lines.len(), midi.len() + chain.len() + index, false);
                lines.push(crate::ui::lfo::lfo_row(nav, track, place, here, w));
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
    let sender = match (track, layer) {
        (Some(track), _) => Some(sends::Sender::Track(track)),
        (None, Some(layer)) => Some(sends::Sender::Layer(layer)),
        (None, None) => None,
    };
    let sends_cursor = sender.and_then(|sender| sends::block(&mut lines, &mut pending, area, nav, &sender, focused));

    // On a send, its own keys: what turns it, in the law it reads in.
    let on_send = matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(crate::state::RackSlot::Send(_)));
    if focused && on_send && layer.is_some() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("  h/l 1%  H/L 10%", theme::dim())));
        lines.push(Line::from(Span::styled("  d off  esc layers", theme::dim())));
    } else if focused && on_send {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("  h/l 1%  H/L 10%", theme::dim())));
        lines.push(Line::from(Span::styled("  0-9 type  d off", theme::dim())));
        lines.push(Line::from(Span::styled("  y/p copy all sends", theme::dim())));
    } else if focused {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled("  enter open  m/b mute", theme::dim())));
        lines.push(Line::from(Span::styled("  [ ] order  d remove", theme::dim())));
        // A circle's chain is the playground's and copies nowhere; a
        // layer's copies an effect at a time.
        if track.is_some() {
            lines.push(Line::from(Span::styled("  y/p copy  Y/P chain", theme::dim())));
        } else if layer.is_some() {
            lines.push(Line::from(Span::styled("  y/p copy  esc layers", theme::dim())));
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
