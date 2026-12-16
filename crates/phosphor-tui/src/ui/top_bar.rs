//! UI rendering: top bar.

use super::*;
use phosphor_app::state::arrange::section_label;
use phosphor_core::tempo_map::bpm_words;

pub(super) fn render_top_bar(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(12), Constraint::Min(20), Constraint::Length(30)])
        .split(area);

    let buf1_style = if nav.focused_pane == Pane::Transport { theme::amber() } else { theme::dim() };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("\u{00B9}", buf1_style), // superscript 1
            Span::styled("phosphor", theme::branding()),
        ])),
        cols[0],
    );

    let tp = nav.focused_pane == Pane::Transport;
    let te = nav.transport_ui.element;
    let editing = nav.transport_ui.editing;
    let hi = theme::transport_hi_bg();

    // BPM
    let bpm_sel = tp && te == TransportElement::Bpm;
    let bpm_bg = if bpm_sel { hi } else { theme::bg_val() };
    // Bright either way: which one is selected is said by the background
    // cell, not by the ink.
    let bpm_fg = if editing && bpm_sel {
        theme::playhead_fg()
    } else {
        theme::amber_bright_val()
    };
    let bpm_label = if editing && bpm_sel { "\u{2190}bpm\u{2192}" } else { "bpm:" };

    // Record
    let rec_sel = tp && te == TransportElement::Record;
    let rec = if snap.recording {
        Span::styled("\u{25CF} rec", Style::default()
            .fg(theme::rec_active_val())
            .bg(if rec_sel { hi } else { theme::bg_val() }))
    } else {
        Span::styled("\u{25CF} rec", Style::default()
            .fg(if rec_sel { theme::normal_val() } else { theme::rec_dim_val() })
            .bg(if rec_sel { hi } else { theme::bg_val() }))
    };

    // Loop
    let loop_sel = tp && te == TransportElement::Loop;
    let loop_focused = nav.loop_editor.active;
    let loop_enabled = nav.loop_editor.enabled;
    let lp = if loop_focused {
        let label = if loop_enabled { "loop" } else { "loop?" };
        Span::styled(
            format!("{label}[{}]", nav.loop_editor.display(&nav.tempo)),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        )
    } else if loop_enabled {
        Span::styled(
            format!("loop:{}", nav.loop_editor.display(&nav.tempo)),
            Style::default().fg(theme::amber_val()).bg(if loop_sel { hi } else { theme::bg_val() }),
        )
    } else {
        Span::styled("loop:off", Style::default()
            .fg(if loop_sel { theme::normal_val() } else { theme::dim_val() })
            .bg(if loop_sel { hi } else { theme::bg_val() }))
    };

    // Metronome — or the drill click, when the practice room has the
    // metronome on loan. The loaned click free-runs at its own tempo and
    // pattern by design, and by ear that is indistinguishable from "the
    // whole application has the wrong tempo"; naming it here is what keeps
    // that from ever being a mystery again.
    let met_sel = tp && te == TransportElement::Metronome;
    let met = if let Some((bpm, pattern)) = nav.practice.engine_click {
        let word = if pattern == 1 {
            format!("\u{266A}drill@{bpm}\u{00b7}2&4")
        } else {
            format!("\u{266A}drill@{bpm}")
        };
        Span::styled(word, Style::default()
            .fg(theme::rec_active_val())
            .bg(if met_sel { hi } else { theme::bg_val() }))
    } else {
        Span::styled("\u{266A}".to_string(), Style::default()
            .fg(if snap.metronome { theme::amber_val() } else { theme::dim_val() })
            .bg(if met_sel { hi } else { theme::bg_val() }))
    };

    // The audio thread missing its deadlines. Never decoration: when this
    // is on the screen, playback is genuinely running slower than the
    // song, and the debug log says so in sentences.
    let struggling = nav.audio_struggling.then(|| {
        Span::styled(
            " \u{26A0}audio",
            Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()),
        )
    });

    // The safety limiter, when it is working. Silent otherwise: a readout
    // that is always on screen showing 0.0 teaches the eye to ignore it, and
    // this one only matters on the rare block where the mix went over.
    //
    // Drawn through the same widget the compressor's panel uses, in its
    // compact width. The number used to be spelled out here by hand, which
    // meant the master's reduction and a track's were two different pictures
    // of the same quantity — and the one in the top bar had no bar at all.
    let (reduction, lim_peak) = nav.limiter_gr.get();
    let lim: Vec<Span> = if nav.limiter_gr.is_active() {
        let mut spans = vec![Span::styled("  ", theme::bg())];
        spans.extend(super::meters::gr_meter_spans(
            "lim",
            reduction,
            lim_peak,
            super::meters::GR_COMPACT_WIDTH,
        ));
        spans
    } else {
        Vec::new()
    };

    // Seq
    // "seq" predates the step sequencer; with a real sequencer in the rack a
    // top-bar "seq:on" that means "the transport is rolling" reads as a lie.
    let seq = if snap.playing { Span::styled("play:on", theme::normal()) } else { Span::styled("play:off", theme::dim()) };

    // Count-in: the setting when idle, the countdown itself — beats left,
    // loud and bold — while the bars click down.
    let cnt_sel = tp && te == TransportElement::CountIn;
    let map = &nav.tempo;
    let here = snap.position_ticks;
    let cnt = if snap.count_in_remaining > 0 {
        // Beats of the signature the take starts in — eighths into a 7/8.
        let beat = map.signature_at(here).beat_ticks();
        let beats = (snap.count_in_remaining + beat - 1) / beat;
        Span::styled(
            format!("count \u{00B7} {beats}"),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        )
    } else if snap.count_in_bars > 0 {
        Span::styled(
            format!("cnt:{}", snap.count_in_bars),
            Style::default()
                .fg(theme::amber_val())
                .bg(if cnt_sel { hi } else { theme::bg_val() }),
        )
    } else {
        Span::styled("cnt:off", Style::default()
            .fg(if cnt_sel { theme::normal_val() } else { theme::dim_val() })
            .bg(if cnt_sel { hi } else { theme::bg_val() }))
    };

    // Take mode: dub layers passes up, new clears the range first. While
    // recording it shows the running pass count instead — the stack's
    // visible depth. Silent in the default state: a cell that always says
    // "dub" is noise, and the bar's width belongs to the limiter readout.
    let mode_sel = tp && te == TransportElement::RecordMode;
    let take = if snap.recording && nav.take_count > 0 {
        Some(Span::styled(
            format!("take {}", nav.take_count),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        ))
    } else if nav.record_replace || mode_sel {
        Some(Span::styled(
            if nav.record_replace { "take:new" } else { "take:dub" },
            Style::default()
                .fg(if nav.record_replace { theme::amber_val() } else { theme::normal_val() })
                .bg(if mode_sel { hi } else { theme::bg_val() }),
        ))
    } else {
        None
    };

    // The tempo and signature at the playhead, from the song's map: the
    // value of the change in force, or — partway up a ramp — where the
    // ramp has got to, to the nearest BPM.
    let point = map.tempos()[map.tempo_point_at(here)];
    let ramping = point.ramp && map.tempos().len() > map.tempo_point_at(here) + 1;
    let bpm = if ramping { format!("{:.0}", map.bpm_at(here)) } else { bpm_words(point.centibpm) };
    let mut middle = vec![
        seq,
        Span::styled(format!("  {bpm_label}"), theme::normal()),
        Span::styled(bpm, Style::default().fg(bpm_fg).bg(bpm_bg)),
        Span::styled(format!("  {}  ", map.signature_at(here)), theme::normal()),
    ];
    // The section the playhead is in — or, while a jump waits for its bar
    // line, where the song is about to go.
    let part = match snap.jump {
        Some((at, to)) => map.section_at(to).map(|i| {
            let words = format!("\u{2192} {} at bar {}", section_label(map, i), map.bar_at(at) + 1);
            Span::styled(words, theme::amber_bright().add_modifier(Modifier::BOLD))
        }),
        None => map.section_at(here).map(|i| {
            let colour = theme::section_color(&map.sections()[i].name);
            Span::styled(section_label(map, i), Style::default().fg(colour).add_modifier(Modifier::BOLD))
        }),
    };
    if let Some(part) = part {
        middle.extend([part, Span::styled("  ", theme::bg())]);
    }
    // The chord at the playhead, beside the tempo and signature it shares
    // the ruler with — only once the song has a chord track.
    let chord = nav.chords.in_force(here).map(|point| Span::styled(format!("{}  ", point.name()), theme::amber()));
    let chord_at = middle.len();
    if let Some(chord) = chord {
        middle.push(chord);
    }
    middle.extend([
        rec,
        Span::styled("  ", theme::bg()),
        lp,
        Span::styled("  ", theme::bg()),
        met,
        Span::styled("  ", theme::bg()),
        cnt,
    ]);
    if let Some(take) = take {
        middle.push(Span::styled("  ", theme::bg()));
        middle.push(take);
    }
    if let Some(warn) = struggling {
        middle.push(warn);
    }
    middle.extend(lim);
    // A narrow terminal cuts the middle off on the right; the chord is
    // what a player reading along needs most, so there it leads.
    let width: usize = middle.iter().map(|s| s.content.chars().count()).sum();
    if nav.chords.in_force(here).is_some() && width > usize::from(cols[1].width) {
        let chord = middle.remove(chord_at);
        middle.insert(0, chord);
    }
    frame.render_widget(
        Paragraph::new(Line::from(middle)).alignment(Alignment::Center),
        cols[1],
    );

    // Bar, real time through every tempo change, and bar.beat.tick in the
    // song's own bars and beats.
    let at = map.position(here);
    let pos = format!("{}.{}.{:03}", at.bar + 1, at.beat + 1, at.tick_in_beat);
    let secs = map.seconds_at(here).max(0.0);
    let bar = at.bar + 1;
    frame.render_widget(
        Paragraph::new(Span::styled(
            format!("bar {} \u{00B7} {:02}:{:05.2} \u{00B7} {}", bar, (secs/60.0) as u32, secs%60.0, pos),
            theme::muted())).alignment(Alignment::Right), cols[2]);
}

// ── Tracks ──

