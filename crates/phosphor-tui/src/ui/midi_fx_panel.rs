//! A MIDI effect's panel, in the wide pane: the knob list, the split's
//! zone in words, and — on the chordulator — the chord the left hand is
//! holding.

use super::*;

/// A MIDI effect's panel: the knob list, one row per control, the value in
/// its own words where the number names a thing rather than measures one.
pub(super) fn render(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    track: &crate::state::TrackState,
    slot: usize,
) {
    let Some(instance) = track.midi_fx.get(slot) else { return };
    let fx_type = instance.fx_type;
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
        let above = if fx_type == crate::state::MidiFxType::Chordulator { "fits" } else { "passes" };
        lines.push(Line::from(Span::styled(
            format!("  chords below {} \u{00b7} melody {above} above", fx_type.value_text(param, split)),
            theme::amber(),
        )));
    }
    if fx_type == crate::state::MidiFxType::Chordulator {
        lines.push(left_hand_line(track));
    }
    lines.push(Line::from(""));

    for (row, info) in fx_type.params().iter().enumerate() {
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

/// The chord the chordulator hears the left hand holding, as the engine
/// last said: the player's one look at what the right hand is fitted to.
fn left_hand_line(track: &crate::state::TrackState) -> Line<'static> {
    let bits = track.handle.as_ref().map_or(0, |h| h.left_hand.load(std::sync::atomic::Ordering::Relaxed));
    let Some((heard, lifted)) = phosphor_core::midi_fx::Heard::from_bits(bits) else {
        return Line::from(vec![
            Span::styled("  left hand  \u{2014}", theme::amber()),
            Span::styled("  melody plays as is", theme::dim()),
        ]);
    };
    Line::from(vec![
        Span::styled("  left hand  ", theme::amber()),
        Span::styled(phosphor_app::chords::heard_name(&heard), theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(if lifted { "  held" } else { "" }, theme::dim()),
    ])
}
