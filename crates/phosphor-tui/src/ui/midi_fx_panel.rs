//! A MIDI effect's panel, in the wide pane: the knob list and the split's
//! zone in words. The chordulator and the Tonnetz draw their own (see
//! [`super::chordulator_panel`] and [`super::tonnetz_panel`]), with the
//! knob column both share.

use super::*;

/// One line at row `dy` of `area`, cut to its width.
pub(super) fn put(frame: &mut Frame, area: Rect, dy: u16, line: Line<'_>) {
    if dy < area.height {
        let line = super::fit_line(line, usize::from(area.width));
        frame.render_widget(Paragraph::new(line), Rect { y: area.y + dy, height: 1, ..area });
    }
}

/// The knob column of a device that draws its own panel: name, a fader
/// and the value in words, a row each. A column too short for every knob
/// shows a window of them with the cursor's among them. Returns the rows
/// used.
pub(super) fn knob_column(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    instance: &crate::state::MidiFxInstance,
    tc: Color,
    hits: &mut HitMap,
) -> u16 {
    let fx = instance.fx_type;
    let (cursor, locked) = (nav.clip_view.fx.band, nav.clip_view.fx.locked);
    let knobs = fx.params();
    let value_w = 7u16;
    // The cursor's three cells, the longest name, a space.
    let name_w = 4 + knobs.iter().map(|k| k.name.len() as u16).max().unwrap_or(4);
    let rail = area.width.saturating_sub(name_w + value_w + 2);
    let room = usize::from(area.height);
    let first = super::knobs::window_start(knobs.len(), room, cursor.min(knobs.len().saturating_sub(1)));
    let mut row = 0;
    for (i, info) in knobs.iter().enumerate().skip(first).take(room) {
        let here = i == cursor;
        let value = instance.params.get(i).copied().unwrap_or(info.default);
        let style = match (here, locked) {
            (true, true) => theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            (true, false) => theme::amber_bright().add_modifier(Modifier::BOLD),
            _ if !fx.param_active(&instance.params, i) => theme::dim(),
            _ => theme::normal(),
        };
        let y = area.y + row;
        let line = Rect { y, height: 1, ..area };
        hits.add(line, Target::Control(Control::Fx(i)));
        put(frame, line, 0, Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{:<w$}", info.name, w = usize::from(name_w - 3)), style),
        ]));
        if rail >= 4 {
            let pos = (value - info.min) / (info.max - info.min).max(f32::EPSILON);
            let fg = if here {
                theme::glow().accent
            } else if fx.param_active(&instance.params, i) {
                tc
            } else {
                theme::dim_color(tc, 40)
            };
            super::kit::meter::fader(frame.buffer_mut(), area.x + name_w, y, rail, pos, fg, theme::bg_val());
        }
        let words = fx.value_text(i, value);
        let vx = area.x + area.width.saturating_sub(value_w);
        put(frame, Rect { x: vx, width: value_w.min(area.width), ..line }, 0,
            Line::from(Span::styled(format!("{words:>w$}", w = usize::from(value_w) - 1), style)));
        row += 1;
    }
    row
}

/// A MIDI effect's panel: the knob list, one row per control, the value in
/// its own words where the number names a thing rather than measures one.
pub(super) fn render(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    track: &crate::state::TrackState,
    slot: usize,
    hits: &mut HitMap,
) {
    let Some(instance) = track.midi_fx.get(slot) else { return };
    let fx_type = instance.fx_type;
    match fx_type {
        crate::state::MidiFxType::Chordulator => {
            return super::chordulator_panel::render(frame, area, nav, track, slot, hits);
        }
        crate::state::MidiFxType::Tonnetz => return super::tonnetz_panel::render(frame, area, nav, track, slot, hits),
        crate::state::MidiFxType::Wingman => return super::wingman_panel::render(frame, area, nav, track, slot, hits),
        _ => {}
    }
    let cursor = nav.clip_view.fx.band;
    let locked = nav.clip_view.fx.locked;

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(format!("  {} ", fx_type.label()), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled("\u{00b7} midi \u{00b7} plays live and on playback", theme::dim()),
        Span::styled(if instance.bypass { "  \u{00b7} bypassed" } else { "" }, theme::dim()),
    ]));
    if let Some(param) = fx_type.split_param() {
        // The zone, spelled out — a player whose clip lives above the split
        // deserves to be told where the chords are.
        let split = instance.params.get(param).copied().unwrap_or(60.0);
        lines.push(Line::from(Span::styled(
            format!("  chords below {} \u{00b7} melody passes above", fx_type.value_text(param, split)),
            theme::amber(),
        )));
    }
    lines.push(Line::from(""));

    // A pane too short for every knob shows a window of them with the
    // cursor's among them, as every other panel does: a knob the keys are
    // on and the screen is not is one nobody can see or click.
    let knobs = fx_type.params();
    // Two rows kept for the keys under the knobs, where the pane has more
    // than a handful to give.
    let spare = usize::from(area.height).saturating_sub(lines.len());
    let room = spare.saturating_sub(2).max(spare.min(3)).max(1);
    let first = super::knobs::window_start(knobs.len(), room, cursor.min(knobs.len().saturating_sub(1)));
    for (row, info) in knobs.iter().enumerate().skip(first).take(room) {
        let here = cursor == row;
        let value = instance.params.get(row).copied().unwrap_or(info.default);
        let shown = fx_type.value_text(row, value);
        let style = if here && locked {
            theme::amber_bright().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else if here {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else {
            theme::normal()
        };
        hits.line(area, lines.len(), Target::Control(Control::Fx(row)));
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, style),
            Span::styled(format!("{:<8}", info.name), style),
            Span::styled(shown, style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  j/k knob \u{00b7} h/l adjust \u{00b7} m mute \u{00b7} esc back",
        theme::dim(),
    )));
    if fx_type == crate::state::MidiFxType::Arp {
        lines.push(Line::from(Span::styled(
            "  1-4: rhodes 8ths \u{00b7} dilla 16ths \u{00b7} wide \u{00b7} pulse",
            theme::dim(),
        )));
    }

    lines.truncate(area.height as usize);
    frame.render_widget(Paragraph::new(lines), area);
}
