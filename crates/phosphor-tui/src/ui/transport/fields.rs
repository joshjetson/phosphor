//! The transport's fields: the tempo, the signature and key, where the song
//! is, and the switches the transport cursor walks — record, keep, loop,
//! the click, the count-in, the take mode. Worked out once a frame and laid
//! out by the one-row bar and the two-row one alike, so the two can never
//! say a cell differently.

use super::super::*;
use phosphor_app::state::arrange::section_label;
use phosphor_core::tempo_map::bpm_words;

/// How much a field matters when the bar is too narrow for all of them:
/// the bar drops whole fields, least first, and never cuts one in half — a
/// tempo cut to `bpm:1` is a wrong number, not a short one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Keep {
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

/// One field: how much it matters, what it says, and what a click on it
/// does — a cell the transport cursor walks, or none.
pub(super) type Field = (Keep, Vec<Span<'static>>, Option<Target>);

/// The gap between fields.
pub(super) const GAP: usize = 2;

/// How wide one field is.
fn field_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.chars().count()).sum()
}

/// How wide `fields` are laid out with their gaps.
pub(super) fn width_of(fields: &[Field]) -> usize {
    let text: usize = fields.iter().map(|(_, spans, _)| field_width(spans)).sum();
    text + GAP * fields.len().saturating_sub(1)
}

/// Drop every field that matters no more than `keep`.
pub(super) fn drop_from(fields: &mut Vec<Field>, keep: Keep) {
    fields.retain(|(k, _, _)| *k < keep);
}

/// Say where the clickable fields land when the line starts at `x`, `y`
/// and is `room` cells wide.
pub(super) fn register(fields: &[Field], x: u16, y: u16, room: u16, hits: &mut HitMap) {
    let end = x.saturating_add(room);
    let mut at = x;
    for (_, spans, target) in fields {
        let w = field_width(spans) as u16;
        if let Some(target) = *target {
            hits.add(Rect::new(at, y, w.min(end.saturating_sub(at)), 1), target);
        }
        at = at.saturating_add(w + GAP as u16);
    }
}

/// The fields as one line, gaps between them.
pub(super) fn line_of(fields: Vec<Field>) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (_, field, _)) in fields.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" ".repeat(GAP), theme::bg()));
        }
        spans.extend(field);
    }
    Line::from(spans)
}

/// Every field, in the order the bar shows them. `glow` is the two-row
/// bar's set: it draws play and stop, and the audio warning, as its big
/// state word, so neither is a field there.
pub(super) fn fields(nav: &NavState, snap: &TransportSnapshot, glow: bool) -> Vec<Field> {
    let tp = nav.focused_pane == Pane::Transport;
    let te = nav.transport_ui.element;
    let editing = nav.transport_ui.editing;
    let hi = theme::transport_hi_bg();
    let bg = |on: bool| if on { hi } else { theme::bg_val() };

    // BPM
    let bpm_sel = tp && te == TransportElement::Bpm;
    // Bright either way: which one is selected is said by the background
    // cell, not by the ink.
    let bpm_fg = if editing && bpm_sel { theme::playhead_fg() } else { theme::amber_bright_val() };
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
                .bg(bg(key_sel)),
        ),
    ];

    // Record
    let rec_sel = tp && te == TransportElement::Record;
    let rec = Span::styled(
        "\u{25CF} rec",
        Style::default()
            .fg(match (snap.recording, rec_sel) {
                (true, _) => theme::rec_active_val(),
                (false, true) => theme::normal_val(),
                (false, false) => theme::rec_dim_val(),
            })
            .bg(bg(rec_sel)),
    );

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
    let keep = Span::styled(
        "keep",
        Style::default()
            .fg(match waiting {
                Some(track) => theme::track_color(track.color_index),
                None if keep_sel => theme::normal_val(),
                None => theme::quiet_val(),
            })
            .bg(bg(keep_sel)),
    );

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
            Style::default().fg(theme::amber_val()).bg(bg(loop_sel)),
        )
    } else {
        Span::styled(
            "loop:off",
            Style::default().fg(if loop_sel { theme::normal_val() } else { theme::quiet_val() }).bg(bg(loop_sel)),
        )
    };

    // The click — or the drill click, when the practice room has the
    // metronome on loan. The loaned click free-runs at its own tempo and
    // pattern by design, and by ear that is indistinguishable from "the
    // whole application has the wrong tempo"; naming it here is what keeps
    // that from ever being a mystery again. A word rather than a note
    // glyph: the glyph's width is the terminal font's guess.
    let met_sel = tp && te == TransportElement::Metronome;
    let met = if let Some((bpm, pattern)) = nav.practice.engine_click {
        let word = if pattern == 1 { format!("drill@{bpm}\u{00b7}2&4") } else { format!("drill@{bpm}") };
        Span::styled(word, Style::default().fg(theme::rec_active_val()).bg(bg(met_sel)))
    } else {
        Span::styled(
            "click",
            Style::default()
                .fg(match (snap.metronome, met_sel) {
                    (true, _) => theme::amber_val(),
                    (false, true) => theme::normal_val(),
                    (false, false) => theme::quiet_val(),
                })
                .bg(bg(met_sel)),
        )
    };

    // Count-in: the setting when idle, the countdown itself — beats left,
    // loud and bold — while the bars click down.
    let cnt_sel = tp && te == TransportElement::CountIn;
    let map = &nav.tempo;
    let here = snap.position_ticks;
    let cnt = if snap.count_in_remaining > 0 {
        Span::styled(format!("count \u{00B7} {}", count_in_beats(nav, snap)), theme::amber_bright().add_modifier(Modifier::BOLD))
    } else if snap.count_in_bars > 0 {
        Span::styled(format!("cnt:{}", snap.count_in_bars), Style::default().fg(theme::amber_val()).bg(bg(cnt_sel)))
    } else {
        Span::styled(
            "cnt:off",
            Style::default().fg(if cnt_sel { theme::normal_val() } else { theme::quiet_val() }).bg(bg(cnt_sel)),
        )
    };

    // Take mode: dub layers passes up, new clears the range first. While
    // recording it shows the running pass count instead — the stack's
    // visible depth. Silent in the default state: a cell that always says
    // "dub" is noise.
    let mode_sel = tp && te == TransportElement::RecordMode;
    let take = if snap.recording && nav.take_count > 0 {
        Some(Span::styled(format!("take {}", nav.take_count), theme::amber_bright().add_modifier(Modifier::BOLD)))
    } else if nav.record_replace || mode_sel {
        Some(Span::styled(
            if nav.record_replace { "take:new" } else { "take:dub" },
            Style::default()
                .fg(if nav.record_replace { theme::amber_val() } else { theme::normal_val() })
                .bg(bg(mode_sel)),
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
    // The fields, each with how much it matters. The cell the transport
    // cursor is on is never dropped, or the cursor would vanish.
    let sel = |on: bool, keep: Keep| if on { Keep::Always } else { keep };
    let mut fields: Vec<Field> = Vec::new();
    if !glow {
        // "seq" predates the step sequencer; with a real sequencer in the
        // rack a top-bar "seq:on" that means "the transport is rolling"
        // reads as a lie.
        let play = if snap.playing { Span::styled("play:on", theme::bright()) } else { Span::styled("play:off", theme::quiet()) };
        fields.push((Keep::Song, vec![play], Some(Target::PlayStop)));
    }
    let cell = |el| Some(Target::Transport(el));
    fields.push((Keep::Always, vec![
        Span::styled(bpm_label, theme::normal()),
        Span::styled(bpm, Style::default().fg(bpm_fg).bg(bg(bpm_sel))),
    ], cell(TransportElement::Bpm)));
    fields.push((Keep::Song, vec![Span::styled(map.signature_at(here).to_string(), theme::normal())], None));
    fields.push((sel(key_sel, if song_key.is_some() { Keep::Here } else { Keep::Rest }), key_cell, cell(TransportElement::Key)));
    // The section the playhead is in — or, while a jump waits for its bar
    // line, where the song is about to go.
    match snap.jump {
        Some((at, to)) => {
            if let Some(i) = map.section_at(to) {
                let words = format!("\u{2192} {} at bar {}", section_label(map, i), map.bar_at(at) + 1);
                fields.push((Keep::Live, vec![Span::styled(words, theme::amber_bright().add_modifier(Modifier::BOLD))], None));
            }
        }
        None => {
            if let Some(i) = map.section_at(here) {
                let colour = theme::section_color(&map.sections()[i].name);
                let label = Span::styled(section_label(map, i), Style::default().fg(colour).add_modifier(Modifier::BOLD));
                fields.push((Keep::Here, vec![label], None));
            }
        }
    }
    // The chord at the playhead, beside the tempo and signature it shares
    // the ruler with — only once the song has a chord track.
    if let Some(point) = nav.chords.in_force(here) {
        fields.push((Keep::Here, vec![Span::styled(point.name(), theme::amber())], None));
    }
    fields.push((sel(rec_sel, if snap.recording { Keep::Live } else { Keep::Rest }), vec![rec], cell(TransportElement::Record)));
    fields.push((sel(keep_sel, Keep::Spare), vec![keep], cell(TransportElement::Keep)));
    let loop_keep = if loop_focused { Keep::Live } else if loop_enabled { Keep::Here } else { Keep::Rest };
    fields.push((sel(loop_sel, loop_keep), vec![lp], cell(TransportElement::Loop)));
    let met_keep = if nav.practice.engine_click.is_some() { Keep::Here } else { Keep::Rest };
    fields.push((sel(met_sel, met_keep), vec![met], cell(TransportElement::Metronome)));
    let cnt_keep = if snap.count_in_remaining > 0 { Keep::Always } else { Keep::Rest };
    fields.push((sel(cnt_sel, cnt_keep), vec![cnt], cell(TransportElement::CountIn)));
    if let Some(take) = take {
        let keep = if snap.recording { Keep::Live } else { Keep::Rest };
        fields.push((sel(mode_sel, keep), vec![take], cell(TransportElement::RecordMode)));
    }
    // The audio thread missing its deadlines. Never decoration: when this
    // is on the screen, playback is genuinely running slower than the
    // song, and the debug log says so in sentences.
    // The same slot says when nothing can be heard at all: the silent clock
    // is keeping time. Drawn in both layouts — the two-row bar's state word
    // still has to say play or stop.
    let warning = Style::default().fg(theme::rec_active_val()).bg(theme::bg_val());
    if nav.audio_silent {
        fields.push((Keep::Live, vec![Span::styled("\u{26A0}SILENT", warning.add_modifier(Modifier::BOLD))], None));
    } else if nav.audio_struggling && !glow {
        fields.push((Keep::Live, vec![Span::styled("\u{26A0}audio", warning)], None));
    }
    // The safety limiter, when it is working. Silent otherwise: a readout
    // that is always on screen showing 0.0 teaches the eye to ignore it.
    // Drawn through the same widget the compressor's panel uses, in its
    // compact width, so the master's reduction and a track's are one
    // picture of one quantity.
    let (reduction, lim_peak) = nav.limiter_gr.get();
    if nav.limiter_gr.is_active() {
        fields.push((Keep::Meter, super::super::meters::gr_meter_spans("lim", reduction, lim_peak, super::super::meters::GR_COMPACT_WIDTH), None));
    }
    fields
}

/// Beats left in the count-in, in the signature the take starts in —
/// eighths into a 7/8.
pub(super) fn count_in_beats(nav: &NavState, snap: &TransportSnapshot) -> i64 {
    let beat = nav.tempo.signature_at(snap.position_ticks).beat_ticks();
    (snap.count_in_remaining + beat - 1) / beat
}
