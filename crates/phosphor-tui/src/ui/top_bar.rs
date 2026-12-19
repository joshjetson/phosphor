//! UI rendering: top bar.

use super::*;
use phosphor_app::state::arrange::section_label;
use phosphor_core::tempo_map::bpm_words;

/// How much a top-bar field matters when the bar is too narrow for all
/// of them: the bar drops whole fields, least first, and never cuts one in
/// half — a tempo cut to `bpm:1` is a wrong number, not a short one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Keep {
    /// The tempo, a count-in counting down, the transport cell the cursor
    /// is on: never dropped.
    Always,
    /// Something happening now that the player has to know about.
    Live,
    /// Where the song is: playing or not, the signature.
    Song,
    /// What the song is doing here: its section and chord.
    Here,
    /// The limiter, working.
    Meter,
    /// Settings at rest: the record switch, the click, the count-in, the
    /// take mode, a loop that is off.
    Rest,
    /// The keep cell: Space+K says it all from anywhere, so it is the
    /// first to go.
    Spare,
}

/// The width the branding takes, when there is room for it.
const BRAND_WIDTH: u16 = 12;

pub(super) fn render_top_bar(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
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

    // The song's key: "key:D dorian", or "key:off" among the settings at
    // rest. Locked, its label grows the arrows the tempo's does.
    let key_sel = tp && te == TransportElement::Key;
    let song_key = nav.chords.key();
    let key_cell = vec![
        Span::styled(if editing && key_sel { "\u{2190}key\u{2192}" } else { "key:" }, theme::normal()),
        Span::styled(
            song_key.map_or_else(|| "off".to_string(), |k| k.name()),
            Style::default()
                .fg(match song_key {
                    _ if editing && key_sel => theme::playhead_fg(),
                    Some(_) => theme::amber_val(),
                    None if key_sel => theme::normal_val(),
                    None => theme::quiet_val(),
                })
                .bg(if key_sel { hi } else { theme::bg_val() }),
        ),
    ];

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

    // Keep: lit in the colour of the track something is waiting to be
    // kept for — an instrument track, the only kind Space+K keeps onto.
    // Finding that track walks the list, once a frame and only while
    // something waits — a few dozen rows at most.
    let keep_sel = tp && te == TransportElement::Keep;
    let waiting = nav
        .capture
        .waiting(phosphor_midi::clock::now_micros(), |id| nav.undo_stack.holds(id))
        .and_then(|p| nav.tracks.iter().find(|t| t.mixer_id.is_some() && t.mixer_id == p.track))
        .filter(|t| t.kind == phosphor_core::project::TrackKind::Instrument && t.is_live());
    let keep = Span::styled("keep", Style::default()
        .fg(match waiting {
            Some(track) => theme::track_color(track.color_index),
            None if keep_sel => theme::normal_val(),
            None => theme::quiet_val(),
        })
        .bg(if keep_sel { hi } else { theme::bg_val() }));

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
            .fg(if loop_sel { theme::normal_val() } else { theme::quiet_val() })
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
            .fg(if snap.metronome { theme::amber_val() } else { theme::quiet_val() })
            .bg(if met_sel { hi } else { theme::bg_val() }))
    };

    // The audio thread missing its deadlines. Never decoration: when this
    // is on the screen, playback is genuinely running slower than the
    // song, and the debug log says so in sentences.
    let struggling = nav.audio_struggling.then(|| {
        Span::styled(
            "\u{26A0}audio",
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
    let lim = nav.limiter_gr.is_active().then(|| {
        super::meters::gr_meter_spans("lim", reduction, lim_peak, super::meters::GR_COMPACT_WIDTH)
    });

    // Seq
    // "seq" predates the step sequencer; with a real sequencer in the rack a
    // top-bar "seq:on" that means "the transport is rolling" reads as a lie.
    let seq = if snap.playing { Span::styled("play:on", theme::normal()) } else { Span::styled("play:off", theme::quiet()) };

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
            .fg(if cnt_sel { theme::normal_val() } else { theme::quiet_val() })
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
    // The fields, each with how much it matters; see `Keep`. The cell the
    // transport cursor is on is never dropped, or the cursor would vanish.
    let sel = |on: bool, keep: Keep| if on { Keep::Always } else { keep };
    let mut fields: Vec<(Keep, Vec<Span>)> = vec![
        (Keep::Song, vec![seq]),
        (Keep::Always, vec![
            Span::styled(bpm_label, theme::normal()),
            Span::styled(bpm, Style::default().fg(bpm_fg).bg(bpm_bg)),
        ]),
        (Keep::Song, vec![Span::styled(map.signature_at(here).to_string(), theme::normal())]),
        (sel(key_sel, if song_key.is_some() { Keep::Here } else { Keep::Rest }), key_cell),
    ];
    // The section the playhead is in — or, while a jump waits for its bar
    // line, where the song is about to go.
    match snap.jump {
        Some((at, to)) => if let Some(i) = map.section_at(to) {
            let words = format!("\u{2192} {} at bar {}", section_label(map, i), map.bar_at(at) + 1);
            fields.push((Keep::Live, vec![Span::styled(words, theme::amber_bright().add_modifier(Modifier::BOLD))]));
        },
        None => if let Some(i) = map.section_at(here) {
            let colour = theme::section_color(&map.sections()[i].name);
            let label = Span::styled(section_label(map, i), Style::default().fg(colour).add_modifier(Modifier::BOLD));
            fields.push((Keep::Here, vec![label]));
        },
    }
    // The chord at the playhead, beside the tempo and signature it shares
    // the ruler with — only once the song has a chord track.
    if let Some(point) = nav.chords.in_force(here) {
        fields.push((Keep::Here, vec![Span::styled(point.name(), theme::amber())]));
    }
    fields.push((sel(rec_sel, if snap.recording { Keep::Live } else { Keep::Rest }), vec![rec]));
    fields.push((sel(keep_sel, Keep::Spare), vec![keep]));
    let loop_keep = if loop_focused { Keep::Live } else if loop_enabled { Keep::Here } else { Keep::Rest };
    fields.push((sel(loop_sel, loop_keep), vec![lp]));
    let met_keep = if nav.practice.engine_click.is_some() { Keep::Here } else { Keep::Rest };
    fields.push((sel(met_sel, met_keep), vec![met]));
    let cnt_keep = if snap.count_in_remaining > 0 { Keep::Always } else { Keep::Rest };
    fields.push((sel(cnt_sel, cnt_keep), vec![cnt]));
    if let Some(take) = take {
        let keep = if snap.recording { Keep::Live } else { Keep::Rest };
        fields.push((sel(mode_sel, keep), vec![take]));
    }
    if let Some(warn) = struggling {
        fields.push((Keep::Live, vec![warn]));
    }
    if let Some(lim) = lim {
        fields.push((Keep::Meter, lim));
    }

    // Bar, real time through every tempo change, and bar.beat.tick in the
    // song's own bars and beats — the long form, then shorter ones for a
    // narrow terminal, the bar.beat.tick last of all.
    let at = map.position(here);
    let pos = format!("{}.{}.{:03}", at.bar + 1, at.beat + 1, at.tick_in_beat);
    let secs = map.seconds_at(here).max(0.0);
    let clock = format!("{:02}:{:05.2}", (secs / 60.0) as u32, secs % 60.0);
    let positions = [
        format!("bar {} \u{00B7} {clock} \u{00B7} {pos}", at.bar + 1),
        format!("{clock} \u{00B7} {pos}"),
        pos,
    ];

    // What to give up, in order, until the bar fits: the settings at rest,
    // the branding, the long position, the meter and the song's place, the
    // clock, and last whatever is merely live.
    let gap = 2;
    let width_of = |fields: &[(Keep, Vec<Span>)]| -> usize {
        let text: usize = fields.iter().flat_map(|(_, spans)| spans).map(|s| s.content.chars().count()).sum();
        text + gap * fields.len().saturating_sub(1)
    };
    let mut brand = true;
    let mut position = 0;
    let fits = |fields: &[(Keep, Vec<Span>)], brand: bool, position: usize| {
        let used = if brand { BRAND_WIDTH as usize } else { 0 } + width_of(fields) + positions[position].chars().count() + 2;
        used <= usize::from(area.width)
    };
    #[derive(Clone, Copy)]
    enum Give { Fields(Keep), Brand, Position(usize) }
    for give in [
        Give::Fields(Keep::Spare),
        Give::Fields(Keep::Rest),
        Give::Brand,
        Give::Position(1),
        Give::Fields(Keep::Meter),
        Give::Fields(Keep::Here),
        Give::Position(2),
        Give::Fields(Keep::Song),
        Give::Fields(Keep::Live),
    ] {
        if fits(&fields, brand, position) {
            break;
        }
        match give {
            Give::Fields(keep) => fields.retain(|(k, _)| *k < keep),
            Give::Brand => brand = false,
            Give::Position(p) => position = p,
        }
    }

    let brand_width = if brand { BRAND_WIDTH.min(area.width) } else { 0 };
    let right_width = (positions[position].chars().count() as u16).min(area.width.saturating_sub(brand_width));
    let middle_area = Rect::new(
        area.x + brand_width,
        area.y,
        area.width.saturating_sub(brand_width + right_width),
        1,
    );
    if brand {
        let buf1_style = if nav.focused_pane == Pane::Transport { theme::amber() } else { theme::dim() };
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("\u{00B9}", buf1_style), // superscript 1
                Span::styled("phosphor", theme::branding()),
            ])),
            Rect::new(area.x, area.y, brand_width, 1),
        );
    }
    let mut middle = Vec::new();
    for (i, (_, spans)) in fields.into_iter().enumerate() {
        if i > 0 {
            middle.push(Span::styled(" ".repeat(gap), theme::bg()));
        }
        middle.extend(spans);
    }
    frame.render_widget(Paragraph::new(Line::from(middle)).alignment(Alignment::Center), middle_area);
    frame.render_widget(
        Paragraph::new(Span::styled(positions[position].clone(), theme::muted())).alignment(Alignment::Right),
        Rect::new(area.right().saturating_sub(right_width), area.y, right_width, 1),
    );
}

// ── Tracks ──

