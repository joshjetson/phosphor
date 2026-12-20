//! A MIDI effect's panel, in the wide pane: the knob list and the split's
//! zone in words. The chordulator draws its own (see
//! [`super::chordulator_panel`]).

use super::*;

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
    if fx_type == crate::state::MidiFxType::Chordulator {
        super::chordulator_panel::render(frame, area, nav, track, instance, hits);
        return;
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
