//! UI rendering: tracks.

use super::*;

/// Width of the VU bar, in cells. Three is what the track header has room
/// for, and it is the number the scale below is chosen around.
const VU_CELLS: usize = 3;

/// Bottom of the VU's range, −30 dBFS.
///
/// Picked for the number of cells there are rather than by convention. Three
/// cells over 30 dB is 10 dB each, which puts the boundaries where the useful
/// distinctions are: three cells means the track is within 10 dB of full
/// scale, two means it is in the −20..−10 window that ordinary playing
/// occupies, one means there is signal but it is quiet. The −60 dBFS a drawn
/// meter usually spans would spend two of its three cells on levels below
/// anything the instruments produce, and read fully lit the whole time
/// someone is playing.
const VU_FLOOR_DB: f32 = -30.0;

/// How many cells of the VU a peak fills.
///
/// The meter reads the track buffer before the fader, so it shows what the
/// instrument produced. It used to be linear — `(cells as f32 * level)` —
/// which was survivable when the instruments ran into a hard clip at full
/// scale, and is not now that they are trimmed for headroom: an ordinary
/// 0.25 peak filled `3 * 0.25 = 0` cells and the meter was dark exactly when
/// it had something to say. Hearing is logarithmic and so is this.
///
/// Rounded up rather than down so any audible signal lights at least one
/// cell; the alternative wastes a third of a three-cell meter on the gap
/// between "silent" and "the first cell is worth drawing".
fn vu_cells(level: f32) -> usize {
    // NaN takes the same path as silence. This value is written by the audio
    // thread and read here without synchronisation beyond the atomic itself,
    // so it is handled rather than assumed away; the float-to-integer cast
    // below saturates rather than trapping, so nothing here can panic.
    if level.is_nan() || level <= 0.0 {
        return 0;
    }
    let fraction = 1.0 - (20.0 * level.log10()) / VU_FLOOR_DB;
    if fraction <= 0.0 {
        return 0;
    }
    ((fraction * VU_CELLS as f32).ceil() as usize).min(VU_CELLS)
}

/// The fader as dB relative to unity, in exactly three characters.
///
/// A fader is a dB control, so it reads as one: `  0` at unity, ` +6` at the
/// top of the travel, ` -2` where a new track starts, `-oo` at the bottom.
/// The `v` label the field used to carry is spent on the sign, which is the
/// better use of the character — every value is signed, so the leading
/// column says "relative level" on its own.
///
/// What it replaced was `volume * 99` in two characters. That was only ever
/// meaningful for a 0..1 fader, and once the travel went to +6 dB it would
/// have rendered 198 into a two-character field.
fn fader_label(volume: f32) -> String {
    if volume <= 0.0 {
        return "-oo".to_string();
    }
    let text = match (20.0 * volume.log10()).round() as i32 {
        0 => "0".to_string(),
        db if db <= -100 => "-oo".to_string(),
        db => format!("{db:+}"),
    };
    format!("{text:>3}")
}

pub(super) fn render_tracks(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let shown = nav.shown_rows();
    let solo_on = nav.tracks.iter().any(|t| t.soloed);
    let links = phosphor_app::state::LinkCensus::of(&nav.tracks);
    let held_link = match nav.track_element {
        TrackElement::Clip(i) if nav.focused_pane == Pane::Tracks && nav.track_selected => {
            nav.tracks.get(nav.track_cursor).and_then(|t| t.clips.get(i)).and_then(|c| links.live(c))
        }
        _ => None,
    };

    for (vi, &ai) in shown.iter().enumerate() {
        let track = &nav.tracks[ai];
        let y = area.y + vi as u16 * TRACK_H;
        if y + TRACK_H > area.y + area.height { break; }

        let cur = nav.focused_pane == Pane::Tracks && nav.track_cursor == ai;
        let sel = cur && nav.track_selected;
        let dim = track.muted || (solo_on && !nav.heard_under_solo(ai));
        let (vu_l, _) = track.vu_levels();

        let ctx = TrackCtx {
            track, index: ai, is_cursor: cur, is_selected: sel,
            is_dimmed: dim, vu_level: if dim { 0.0 } else { vu_l }, nav,
            links: &links, held_link,
        };

        let r = Rect::new(area.x, y, area.width, TRACK_H);
        render_track_row(frame, r, &ctx, snap);
    }

    // Rows above and below the pane are said in the gutter between the
    // headers and the lanes, where an arrow covers nothing a row needs —
    // drawn over the header, it hid the last row's pan and sends.
    if area.width > HEADER_W && area.height > 0 {
        let gutter = area.x + HEADER_W;
        if nav.can_scroll_up() {
            frame.render_widget(Span::styled("\u{25B2}", theme::amber()), Rect::new(gutter, area.y, 1, 1));
        }
        if nav.more_rows_below() {
            frame.render_widget(Span::styled("\u{25BC}", theme::amber()), Rect::new(gutter, area.bottom() - 1, 1, 1));
        }
    }
}

pub(super) fn render_track_row(frame: &mut Frame, area: Rect, ctx: &TrackCtx, snap: &TransportSnapshot) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(HEADER_W), Constraint::Length(1), Constraint::Min(4)])
        .split(area);

    render_header(frame, cols[0], ctx);

    let sep: Vec<Line> = (0..area.height)
        .map(|_| Line::from(Span::styled("\u{2502}", theme::border_style())))
        .collect();
    frame.render_widget(Paragraph::new(sep), cols[1]);

    render_clips(frame, cols[2], ctx, snap);
}

/// An audio track's second header row: mute and solo, its input — the cell
/// the cursor stops on, crossed out while monitoring is off — and a meter.
///
/// Armed, the meter reads the input, which is what a player setting up a
/// recording is watching, and goes red for a moment after a clip; at rest
/// it reads the track's output like every other track's.
fn audio_row<'a>(
    track: &TrackState,
    ac: &'a str,
    ac_s: Style,
    mute_s: Style,
    solo_s: Style,
    vu_s: Style,
    ctx: &TrackCtx,
) -> Vec<Span<'a>> {
    let nav = ctx.nav;
    let tc = theme::track_color(track.color_index);
    let in_f = ctx.is_selected && nav.track_element == TrackElement::Input;
    let mut in_s = theme::btn_style(false, in_f, tc);
    if !track.monitor {
        in_s = in_s.add_modifier(Modifier::CROSSED_OUT | Modifier::DIM);
    }
    // An input this interface does not have, in red: it records silence.
    if nav.audio_setup.missing_input(track.input).is_some() {
        in_s = in_s.fg(theme::rec_active_val());
    }
    let id = track.mixer_id.unwrap_or(usize::MAX);
    let (level, meter_s) = if track.armed {
        let level = track.handle.as_ref().map_or(0.0, |h| h.input_vu.get().0);
        let style = if nav.audio_setup.clipped(id) {
            Style::default().fg(theme::rec_active_val()).bg(theme::piano_black_bg())
        } else {
            vu_s
        };
        (level, style)
    } else {
        (ctx.vu_level, vu_s)
    };
    let filled = vu_cells(level);
    vec![
        Span::styled(ac, ac_s),
        Span::styled(" ", theme::bg()),
        Span::styled("m", mute_s),
        Span::styled(" ", theme::bg()),
        Span::styled("s", solo_s),
        Span::styled(" ", theme::bg()),
        Span::styled(phosphor_app::audio_track::setup::input_label(track.input), in_s),
        Span::styled("\u{2588}".repeat(filled) + &"\u{2591}".repeat(VU_CELLS - filled), meter_s),
    ]
}

// ── Track Header ──

pub(super) fn render_header(frame: &mut Frame, area: Rect, ctx: &TrackCtx) {
    let TrackCtx { track, index, is_cursor: cur, is_selected: sel, is_dimmed: dim, vu_level, nav, .. } = *ctx;
    let tc = theme::track_color(track.color_index);
    let id = (b'A' + index as u8) as char;
    let is_special = matches!(track.kind, TrackKind::SendA | TrackKind::SendB | TrackKind::Master);

    // Accent bar style. A track in a group wears its group's colour in a
    // thin bar, so the folder reads down the pane; a row in the Shift+J/K
    // selection is drawn solid, the way a selected row is.
    let in_sel = nav.in_track_selection(index);
    let group_tc = nav.group_row(index).filter(|&g| g != index).map(|g| theme::track_color(nav.tracks[g].color_index));
    let ac = match (sel || in_sel, group_tc) {
        (true, _) => "\u{2588}",
        (false, Some(_)) => "\u{258C}",
        (false, None) => "\u{2590}",
    };
    let ac_tc = group_tc.unwrap_or(tc);
    let ac_s = if cur || sel || in_sel { Style::default().fg(ac_tc).bg(theme::bg_val()) }
        else { Style::default().fg(theme::dim_color(ac_tc, if dim { 15 } else { 30 })).bg(theme::bg_val()) };
    // The strip's letter names the row; at 40% of a bus's darker colour it
    // could not be read.
    let id_s = Style::default().fg(theme::dim_color(tc, if dim { 35 } else { 75 })).bg(theme::bg_val());

    // VU — horizontal bar on row 1
    let vu_filled = vu_cells(vu_level);

    // Record arm dot. Honest about routing: MIDI goes to one track at a
    // time, so an armed track that is not the MIDI target will not record
    // until it is selected — its dot draws dim, meaning "will record when
    // selected", instead of a full red that promises something the mixer
    // will not do.
    // Every armed audio track records, whichever track the keys are on.
    let records = track.is_midi_target() || track.is_audio();
    let arm_s = if track.armed && records {
        Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())
    } else if track.armed {
        Style::default().fg(theme::rec_dim_val()).bg(theme::bg_val())
    } else {
        theme::dim()
    };

    // Row 0: [accent][ID] [fx][v] [r]
    let mut r0: Vec<Span> = vec![
        Span::styled(ac, ac_s),
        Span::styled(format!("{id}"), id_s),
        Span::styled(" ", theme::bg()),
    ];
    if !is_special {
        let fx_f = sel && nav.track_element == TrackElement::Fx;
        let v_f = sel && nav.track_element == TrackElement::Volume;
        // A frozen track's inserts are in its frozen audio, so the cell
        // says `frz` instead — red when the audio is missing or out of date
        // and the track is playing live.
        match &track.frozen {
            Some(frozen) if frozen.audio_for(&nav.tempo, &nav.chord_map).is_ok() => {
                r0.push(Span::styled("frz", theme::btn_style(true, fx_f, tc)));
            }
            Some(_) => r0.push(Span::styled("frz", Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()))),
            None => {
                r0.push(Span::styled("fx", theme::btn_style(!track.fx_chain.is_empty(), fx_f, tc)));
                r0.push(Span::styled(" ", theme::bg()));
            }
        }
        let volume = super::lfo::Mark::strip_value(track, phosphor_app::lfo::Target::Volume, track.volume, v_f);
        r0.push(Span::styled(fader_label(volume), theme::btn_style(nav.element_locked && v_f, v_f, tc)));
        if track.is_group() {
            // A group records nothing; where its arm would be, its fold.
            r0.push(Span::styled(if track.folded { " \u{25B8}" } else { " \u{25BE}" }, Style::default().fg(tc).bg(theme::bg_val())));
        } else {
            r0.push(Span::styled(if track.armed { " \u{25CF}" } else { "  " }, arm_s));
        }
    }

    // Row 1: [accent]  [m][s] [VU]
    let m_f = sel && nav.track_element == TrackElement::Mute;
    let s_f = sel && nav.track_element == TrackElement::Solo;
    let solo_s = if track.soloed {
        Style::default().fg(theme::solo_active_fg())
            .bg(if s_f { theme::solo_focused_bg() } else { theme::solo_active_bg() })
            .add_modifier(Modifier::BOLD)
    } else {
        theme::btn_style(false, s_f, tc)
    };

    let vu_bar: String =
        "\u{2588}".repeat(vu_filled) + &"\u{2591}".repeat(VU_CELLS - vu_filled);
    let vu_s = Style::default()
        .fg(theme::dim_color(tc, if dim { 20 } else { 55 }))
        .bg(theme::piano_black_bg());

    // An instrument row's chord follow, in the place an audio row keeps
    // its input: shown when it is on and when the cursor is on it, and
    // nothing at all otherwise, so a track that does not follow pays no
    // columns for the possibility.
    let follow_f = sel && nav.track_element == TrackElement::Follow;
    let following = track.engine_follow() != phosphor_core::midi_fx::Follow::Off;
    // A follow mode a live chordulator stands in front of: drawn, struck
    // through, so the override is in sight rather than the mode vanishing.
    let overridden = track.follow != phosphor_core::midi_fx::Follow::Off && track.chordulator_leads();
    let mut r1: Vec<Span> = if track.is_audio() {
        audio_row(track, ac, ac_s, theme::btn_style(track.muted, m_f, tc), solo_s, vu_s, ctx)
    } else if !is_special && (following || follow_f || overridden) {
        let mut follow_s = theme::btn_style(following, follow_f, tc);
        if track.follow_refusal().is_some() || overridden {
            follow_s = follow_s.add_modifier(Modifier::CROSSED_OUT | Modifier::DIM);
        }
        let shown = if overridden { track.follow } else { track.engine_follow() };
        let tag = match shown.tag() {
            "" => "fol",
            tag => tag,
        };
        vec![
            Span::styled(ac, ac_s),
            Span::styled(" ", theme::bg()),
            Span::styled("m", theme::btn_style(track.muted, m_f, tc)),
            Span::styled(" ", theme::bg()),
            Span::styled("s", solo_s),
            Span::styled(" ", theme::bg()),
            Span::styled(tag, follow_s),
            Span::styled(vu_bar, vu_s),
        ]
    } else {
        vec![
            Span::styled(ac, ac_s),
            Span::styled("  ", theme::bg()),
            Span::styled("m", theme::btn_style(track.muted, m_f, tc)),
            Span::styled(" ", theme::bg()),
            Span::styled("s", solo_s),
            Span::styled(" ", theme::bg()),
            Span::styled(vu_bar, vu_s),
        ]
    };

    // A pattern running on this track, and — the one that matters — a pattern
    // running on a track that also has clips on it. Those are two copies of
    // the same part playing, which sounds like a badly tuned instrument
    // rather than like a mistake anyone made, so it is said out loud on the
    // row itself.
    // **The track that is playing its key says so on its own row.**
    //
    // The mode tag in the bottom bar says a key listen is on; this says
    // *which* strip, which is the half a player needs when the panel has
    // scrolled away or the cursor has moved on. Blinking, on the same clock,
    // and in the record light's colour: it is the same kind of fact.
    if nav.is_key_listening(index) {
        r1.push(Span::styled(
            " K",
            if super::meters::blink_on() {
                Style::default()
                    .fg(theme::rec_active_val())
                    .bg(theme::bg_val())
                    .add_modifier(Modifier::BOLD)
            } else {
                theme::dim()
            },
        ));
    }

    if let Some(sequencer) = track.sequencer.as_deref() {
        if sequencer.is_playing() {
            let doubled = !track.clips.is_empty();
            r1.push(Span::styled(
                if doubled { " \u{203C}" } else { " \u{25B6}" },
                if doubled {
                    theme::amber_bright().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::dim_color(tc, 60)).bg(theme::bg_val())
                },
            ));
        }
    }

    // Row 2: where the track is going. Pan, send A, send B — three cells
    // that used to be eleven characters of divider.
    //
    // They are here rather than on a page of their own because a send nobody
    // can see is a send nobody opens: the whole point of shipping the buses
    // pre-loaded is that the routing is one keystroke away, and a keystroke
    // away is not far enough if the number it moves is invisible until it
    // moves.
    let r2 = if is_special {
        Line::from(vec![
            Span::styled(ac, ac_s),
            Span::styled("\u{2500}".repeat(HEADER_W as usize - 1), theme::border_style()),
        ])
    } else {
        let pan_f = sel && nav.track_element == TrackElement::Pan;
        let a_f = sel && nav.track_element == TrackElement::SendA;
        let b_f = sel && nav.track_element == TrackElement::SendB;
        // A pan or a send an LFO is moving reads where it is now, as the
        // fader does above; the cursor on it reads the setting it turns.
        use phosphor_app::lfo::Target;
        use phosphor_core::fx::SendSlot;
        let now = |target, base, focused| super::lfo::Mark::strip_value(track, target, base, focused);
        let send_cell = |send: SendSlot, focused: bool| match phosphor_dsp::meter::db_of(now(Target::Send(send), track.send(send), focused)) {
            Some(db) => format!("{:>3}", db.round() as i32),
            None => "  \u{00b7}".to_string(),
        };
        Line::from(vec![
            Span::styled(ac, ac_s),
            Span::styled(
                format!("{:>3}", phosphor_app::format::pan_label(now(Target::Pan, track.pan, pan_f))),
                theme::btn_style(track.pan.abs() > 0.001, pan_f, tc),
            ),
            Span::styled(" ", theme::bg()),
            Span::styled(send_cell(SendSlot::A, a_f), theme::btn_style(track.send(SendSlot::A) > 0.0, a_f, tc)),
            Span::styled(" ", theme::bg()),
            Span::styled(send_cell(SendSlot::B, b_f), theme::btn_style(track.send(SendSlot::B) > 0.0, b_f, tc)),
        ])
    };

    let lines = vec![
        Line::from(r0),
        Line::from(r1),
        r2,
    ];

    frame.render_widget(Paragraph::new(lines), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defect this replaced: a linear three-cell meter reads zero for
    /// every level the instruments actually produce. With ordinary playing
    /// peaking near 0.25, `(3.0 * 0.25) as usize` is 0 — a meter that is dark
    /// whenever there is something to show.
    #[test]
    fn vu_is_lit_at_the_levels_the_instruments_produce() {
        // Ordinary playing, -12 dBFS.
        assert!(vu_cells(0.25) >= 2, "ordinary playing read {} cells", vu_cells(0.25));
        // A quiet single note, around -24 dBFS.
        assert!(vu_cells(0.063) >= 1, "a quiet note read no cells");
        // The loudest thing in the project, -1 dBFS.
        assert_eq!(vu_cells(0.88), VU_CELLS);
    }

    /// Three cells, three bands, ten dB each. The point of the scale is that
    /// the cells mean different things; a meter that is always full or always
    /// dark carries no information.
    #[test]
    fn vu_bands_are_ten_db_apart() {
        // Just inside each band, so rounding at the boundary cannot flip it.
        assert_eq!(vu_cells(0.4), 3); // -8 dBFS
        assert_eq!(vu_cells(0.126), 2); // -18 dBFS
        assert_eq!(vu_cells(0.04), 1); // -28 dBFS
        assert_eq!(vu_cells(0.02), 0); // -34 dBFS, under the floor
    }

    #[test]
    fn vu_is_monotonic_and_never_overflows_the_bar() {
        let mut previous = 0;
        let mut level = 0.0001f32;
        while level < 4.0 {
            let cells = vu_cells(level);
            assert!(cells >= previous, "meter went down at {level}");
            assert!(cells <= VU_CELLS, "meter drew {cells} cells into {VU_CELLS}");
            previous = cells;
            level *= 1.01;
        }
    }

    /// The meter reads a value written by the audio thread, so it has to
    /// survive anything that thread can put there without panicking. The
    /// subtraction in the bar below it would underflow if this returned more
    /// cells than there are.
    #[test]
    fn vu_handles_silence_and_nonsense() {
        assert_eq!(vu_cells(0.0), 0);
        assert_eq!(vu_cells(-1.0), 0);
        assert_eq!(vu_cells(f32::NAN), 0);
        assert_eq!(vu_cells(f32::INFINITY), VU_CELLS);
        assert_eq!(vu_cells(f32::NEG_INFINITY), 0);
        assert_eq!(vu_cells(f32::MIN_POSITIVE), 0);
    }

    /// Exactly three characters at every fader position, because the header
    /// row has no slack: one character more and the record-arm dot is pushed
    /// off the end of the track header.
    #[test]
    fn fader_label_is_always_three_characters() {
        let mut volume = 0.0f32;
        while volume <= 2.0 {
            let label = fader_label(volume);
            assert_eq!(label.chars().count(), 3, "{volume} rendered as {label:?}");
            volume += 0.001;
        }
    }

    #[test]
    fn fader_label_reads_as_db() {
        assert_eq!(fader_label(2.0), " +6");
        assert_eq!(fader_label(1.413), " +3");
        assert_eq!(fader_label(1.0), "  0");
        assert_eq!(fader_label(0.708), " -3");
        assert_eq!(fader_label(0.251), "-12");
        assert_eq!(fader_label(0.0), "-oo");
    }
}

// ── Clip View (FX Panel left + Piano Roll right) ──

