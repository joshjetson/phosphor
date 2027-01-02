//! The transport's fields: the tempo, the signature and key, where the song
//! is, and the switches the transport cursor walks — record, keep, loop,
//! the click, the count-in, the take mode. Worked out once a frame and laid
//! out by the one-row bar and the two-row one alike, so the two can never
//! say a cell differently.

use super::super::*;
use phosphor_app::state::arrange::section_label;
use phosphor_core::tempo_map::bpm_words;

/// How much a field matters when the bar is too narrow for all of them:
/// the bar drops fields one at a time, least first, and never cuts one in
/// half — a tempo cut to `bpm:1` is a wrong number, not a short one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Keep {
    /// The tempo, a count-in counting down, the transport cell the cursor
    /// is on: never dropped.
    Always,
    /// Something happening now that the player has to know about.
    Live,
    /// The switches a take is set up with: record, the loop, the click and
    /// the count-in beside it. They take their short labels once the spare
    /// cell and the settings at rest have gone, and go only after the
    /// song's own place: a count-in that is on and cannot be seen is a
    /// surprise on the next take.
    Switch,
    /// The limiter, working: no other readout on the bar says it.
    Meter,
    /// Where the song is: playing or not, the signature.
    Song,
    /// What the song is doing here: its section and chord.
    Here,
    /// Settings at rest that the switches outrank: the key when there is
    /// none, the take mode.
    Rest,
    /// The keep cell: Space+K says it all from anywhere, so it is the
    /// first to go.
    Spare,
}

/// One field: how much it matters, what it says — at length, and in fewer
/// cells for a narrow bar — and what a click on it does: a cell the
/// transport cursor walks, or none.
pub(super) struct Field {
    keep: Keep,
    spans: Vec<Span<'static>>,
    /// The same reading in fewer cells, never a different one.
    short: Option<Vec<Span<'static>>>,
    target: Option<Target>,
}

fn field(keep: Keep, spans: Vec<Span<'static>>, target: Option<Target>) -> Field {
    Field { keep, spans, short: None, target }
}

impl Field {
    /// The field with `short` as its narrow form, if it has one.
    fn or_short(self, short: Option<Span<'static>>) -> Self {
        Field { short: short.map(|s| vec![s]), ..self }
    }
}

/// One way a layout makes room, in the order it gives them up: a field
/// of a kind, the short labels, or something of the layout's own.
#[derive(Clone, Copy)]
pub(super) enum Give<G> {
    Fields(Keep),
    Short,
    Layout(G),
}

/// Give up room in `gives`' order until `fits` says the bar fits — one
/// field at a time, so a bar four cells short loses one field and not a
/// whole kind of them. `apply` makes the layout's own gives on `state`.
pub(super) fn fit<S, G: Copy>(
    fields: &mut Vec<Field>,
    state: &mut S,
    gives: &[Give<G>],
    fits: impl Fn(&[Field], &S) -> bool,
    apply: impl Fn(&mut S, G),
) {
    for &give in gives {
        while !fits(fields, state) {
            let gave = match give {
                // The rightmost of the kind, or of any kind below it a
                // caller skipped.
                Give::Fields(keep) => match fields.iter().rposition(|f| f.keep >= keep) {
                    Some(i) => {
                        fields.remove(i);
                        true
                    }
                    None => false,
                },
                Give::Short => {
                    let mut any = false;
                    for f in fields.iter_mut() {
                        if let Some(short) = f.short.take() {
                            f.spans = short;
                            any = true;
                        }
                    }
                    any
                }
                Give::Layout(g) => {
                    apply(state, g);
                    false
                }
            };
            if !gave {
                break;
            }
        }
    }
}

/// The gap between fields.
pub(super) const GAP: usize = 2;

/// The room the section and the chord each keep, whatever they say: a
/// song moving from `C` to `Am7` or from `Verse` to `Chorus` would
/// otherwise shift every field after them, and on a bar at the edge of
/// fitting take one away and give it back with the music.
const HERE_W: usize = 7;

/// `span` and blank cells after it to `width`: a field that keeps its room
/// while its words change. Longer words are left whole.
fn padded(span: Span<'static>, width: usize) -> Vec<Span<'static>> {
    let pad = width.saturating_sub(span.content.chars().count());
    vec![span, Span::styled(" ".repeat(pad), theme::bg())]
}

/// How wide one field is.
fn field_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.chars().count()).sum()
}

/// How wide `fields` are laid out with their gaps.
pub(super) fn width_of(fields: &[Field]) -> usize {
    let text: usize = fields.iter().map(|f| field_width(&f.spans)).sum();
    text + GAP * fields.len().saturating_sub(1)
}

/// Say where the clickable fields land when the line starts at `x`, `y`
/// and is `room` cells wide.
pub(super) fn register(fields: &[Field], x: u16, y: u16, room: u16, hits: &mut HitMap) {
    let end = x.saturating_add(room);
    let mut at = x;
    for f in fields {
        let w = field_width(&f.spans) as u16;
        if let Some(target) = f.target {
            hits.add(Rect::new(at, y, w.min(end.saturating_sub(at)), 1), target);
        }
        at = at.saturating_add(w + GAP as u16);
    }
}

/// The fields as one line, gaps between them.
pub(super) fn line_of(fields: Vec<Field>) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, f) in fields.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" ".repeat(GAP), theme::bg()));
        }
        spans.extend(f.spans);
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

    // The punch, beside the record it narrows: on, it says its pre-roll in
    // record's red; off it is silent unless the cursor is on it, as write
    // is. On a bar too narrow for the word, a red P and the bars.
    let punch_sel = tp && te == TransportElement::Punch;
    let punch = (nav.punch.is_on() || punch_sel).then(|| {
        let fg = if nav.punch.is_on() { theme::rec_active_val() } else { theme::normal_val() };
        let style = Style::default().fg(fg).bg(bg(punch_sel));
        let short = nav.punch.pre_roll().map_or_else(|| "P".to_string(), |bars| format!("P{bars}"));
        (Span::styled(nav.punch.cell(), style), Span::styled(short, style))
    });

    // Write: knob moves into the automation lanes while the song plays.
    // Armed it says the mode, in record's red — and is never the field a
    // narrow bar drops, so it can never be writing out of sight. Off it is
    // silent unless the cursor is on it, as the take mode is: a cell that
    // always says "write" is noise. On a bar too narrow for the word, a red
    // W: armed is never out of sight, and play/stop keeps its place.
    let write_sel = tp && te == TransportElement::Write;
    let record = &nav.automation.record;
    let write_style = Style::default()
        .fg(if record.armed { theme::rec_active_val() } else { theme::normal_val() })
        .bg(bg(write_sel));
    let write = (record.armed || write_sel).then(|| {
        let word = if record.armed { record.mode.word() } else { "write" };
        (Span::styled(word, write_style), Span::styled("W", write_style))
    });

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
    // At rest it has a short form, `lp:` for `loop:`, the same reading.
    let (lp, lp_short) = if loop_focused {
        let label = if loop_enabled { "loop" } else { "loop?" };
        let span = Span::styled(
            format!("{label}[{}]", nav.loop_editor.display(&nav.tempo)),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        );
        (span, None)
    } else {
        let (value, style) = if loop_enabled {
            (nav.loop_editor.display(&nav.tempo), Style::default().fg(theme::amber_val()).bg(bg(loop_sel)))
        } else {
            let fg = if loop_sel { theme::normal_val() } else { theme::quiet_val() };
            ("off".to_string(), Style::default().fg(fg).bg(bg(loop_sel)))
        };
        (Span::styled(format!("loop:{value}"), style), Some(Span::styled(format!("lp:{value}"), style)))
    };

    // The click — or the drill click, when the practice room has the
    // metronome on loan. The loaned click free-runs at its own tempo and
    // pattern by design, and by ear that is indistinguishable from "the
    // whole application has the wrong tempo"; naming it here is what keeps
    // that from ever being a mystery again. A word rather than a note
    // glyph: the glyph's width is the terminal font's guess.
    let met_sel = tp && te == TransportElement::Metronome;
    let (met, met_short) = if let Some((bpm, pattern)) = nav.practice.engine_click {
        let word = if pattern == 1 { format!("drill@{bpm}\u{00b7}2&4") } else { format!("drill@{bpm}") };
        (Span::styled(word, Style::default().fg(theme::rec_active_val()).bg(bg(met_sel))), None)
    } else {
        let style = Style::default()
            .fg(match (snap.metronome, met_sel) {
                (true, _) => theme::amber_val(),
                (false, true) => theme::normal_val(),
                (false, false) => theme::quiet_val(),
            })
            .bg(bg(met_sel));
        (Span::styled("click", style), Some(Span::styled("clk", style)))
    };

    // Count-in, beside the click it counts with: the setting when idle,
    // the countdown itself — beats left, loud and bold — while the bars
    // click down. Short, `cnt:2` is `c2` and off is `c-`.
    let cnt_sel = tp && te == TransportElement::CountIn;
    let map = &nav.tempo;
    let here = snap.position_ticks;
    let (cnt, cnt_short, cnt_style) = if snap.count_in_remaining > 0 {
        let style = theme::amber_bright().add_modifier(Modifier::BOLD);
        let (beats, w) = count_in_beats(nav, snap);
        (format!("count \u{00B7} {beats:>w$}"), format!("c\u{00B7}{beats:>w$}"), style)
    } else if snap.count_in_bars > 0 {
        let bars = snap.count_in_bars;
        (format!("cnt:{bars}"), format!("c{bars}"), Style::default().fg(theme::amber_val()).bg(bg(cnt_sel)))
    } else {
        let fg = if cnt_sel { theme::normal_val() } else { theme::quiet_val() };
        ("cnt:off".to_string(), "c-".to_string(), Style::default().fg(fg).bg(bg(cnt_sel)))
    };
    // At least as wide as `cnt:off` whatever it says, so stepping it never moves
    // the bar under the pointer: a field let into the room `cnt:1` frees
    // would put the next click on the click.
    let (cnt, cnt_short) = (padded(Span::styled(cnt, cnt_style), 7), Span::styled(cnt_short, cnt_style));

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
    // Following a MIDI clock, the cell is the master's tempo, "ext:121.4":
    // dim before any clock has said it, red once it stops coming.
    let (bpm_label, bpm, bpm_fg) = match nav.midi_sync.tempo_cell() {
        Some((words, tone)) => {
            use phosphor_app::midi_sync::Tone;
            let ink = match tone {
                Tone::Steady => theme::amber_bright_val(),
                Tone::Waiting => theme::quiet_val(),
                Tone::Lost => theme::rec_active_val(),
            };
            ("ext:", words, ink)
        }
        None => (bpm_label, bpm, bpm_fg),
    };
    // The fields, each with how much it matters. The cell the transport
    // cursor is on is never dropped, or the cursor would vanish.
    let sel = |on: bool, keep: Keep| if on { Keep::Always } else { keep };
    let mut fields: Vec<Field> = Vec::new();
    if !glow {
        // "seq" predates the step sequencer; with a real sequencer in the
        // rack a top-bar "seq:on" that means "the transport is rolling"
        // reads as a lie.
        let play = if snap.playing { Span::styled("play:on", theme::bright()) } else { Span::styled("play:off", theme::quiet()) };
        fields.push(field(Keep::Song, vec![play], Some(Target::PlayStop)));
    }
    let cell = |el| Some(Target::Transport(el));
    fields.push(field(Keep::Always, vec![
        Span::styled(bpm_label, theme::normal()),
        Span::styled(bpm, Style::default().fg(bpm_fg).bg(bg(bpm_sel))),
    ], cell(TransportElement::Bpm)));
    // The signature, the section and the chord each open the ruler on
    // their row, as Space T does.
    let ruler = |row| Some(Target::RulerField(row));
    use phosphor_app::state::ruler::RulerRow;
    fields.push(field(Keep::Song, vec![Span::styled(map.signature_at(here).to_string(), theme::normal())], ruler(RulerRow::Signature)));
    fields.push(field(sel(key_sel, if song_key.is_some() { Keep::Here } else { Keep::Rest }), key_cell, cell(TransportElement::Key)));
    // The section the playhead is in — or, while a jump waits for its bar
    // line, where the song is about to go.
    match snap.jump {
        Some((at, to)) => {
            if let Some(i) = map.section_at(to) {
                let words = format!("\u{2192} {} at bar {}", section_label(map, i), map.bar_at(at) + 1);
                fields.push(field(Keep::Live, vec![Span::styled(words, theme::amber_bright().add_modifier(Modifier::BOLD))], None));
            }
        }
        None => {
            if let Some(i) = map.section_at(here) {
                let colour = theme::section_color(&map.sections()[i].name);
                let label = Span::styled(section_label(map, i), Style::default().fg(colour).add_modifier(Modifier::BOLD));
                fields.push(field(Keep::Here, padded(label, HERE_W), ruler(RulerRow::Section)));
            }
        }
    }
    // The chord at the playhead, beside the tempo and signature it shares
    // the ruler with — only once the song has a chord track.
    if let Some(point) = nav.chords.in_force(here) {
        fields.push(field(Keep::Here, padded(Span::styled(point.name(), theme::amber()), HERE_W), ruler(RulerRow::Chords)));
    }
    fields.push(field(sel(rec_sel, if snap.recording { Keep::Live } else { Keep::Switch }), vec![rec], cell(TransportElement::Record)));
    if let Some((punch, short)) = punch {
        let keep = if nav.punch.is_on() { Keep::Switch } else { Keep::Rest };
        fields.push(field(sel(punch_sel, keep), vec![punch], cell(TransportElement::Punch)).or_short(Some(short)));
    }
    if let Some((write, short)) = write {
        fields.push(field(Keep::Always, vec![write], cell(TransportElement::Write)).or_short(Some(short)));
    }
    fields.push(field(sel(keep_sel, Keep::Spare), vec![keep], cell(TransportElement::Keep)));
    let loop_keep = if loop_focused { Keep::Live } else { Keep::Switch };
    fields.push(field(sel(loop_sel, loop_keep), vec![lp], cell(TransportElement::Loop)).or_short(lp_short));
    fields.push(field(sel(met_sel, Keep::Switch), vec![met], cell(TransportElement::Metronome)).or_short(met_short));
    let cnt_keep = if snap.count_in_remaining > 0 { Keep::Always } else { Keep::Switch };
    fields.push(field(sel(cnt_sel, cnt_keep), cnt, cell(TransportElement::CountIn)).or_short(Some(cnt_short)));
    if let Some(take) = take {
        let keep = if snap.recording { Keep::Live } else { Keep::Rest };
        fields.push(field(sel(mode_sel, keep), vec![take], cell(TransportElement::RecordMode)));
    }
    // Ableton's orange back-to-arrangement button: up only while a turned
    // knob has overridden its automation; a click plays every lane again.
    if nav.any_lane_overridden() {
        let auto = Span::styled("auto", theme::amber_bright().add_modifier(Modifier::BOLD));
        fields.push(field(Keep::Live, vec![auto], Some(Target::Action(SpaceAction::ReenableAutomation))));
    }
    // The audio thread missing its deadlines. Never decoration: when this
    // is on the screen, playback is genuinely running slower than the
    // song, and the debug log says so in sentences.
    // The same slot says when nothing can be heard at all: the silent clock
    // is keeping time. Drawn in both layouts — the two-row bar's state word
    // still has to say play or stop.
    let warning = Style::default().fg(theme::rec_active_val()).bg(theme::bg_val());
    if nav.audio_silent {
        fields.push(field(Keep::Live, vec![Span::styled("\u{26A0}SILENT", warning.add_modifier(Modifier::BOLD))], None));
    } else if nav.audio_struggling && !glow {
        fields.push(field(Keep::Live, vec![Span::styled("\u{26A0}audio", warning)], None));
    }
    // The safety limiter, when it is working and through its peak's hold
    // after, so it does not blink with each beat. Silent otherwise: a readout
    // that is always on screen showing 0.0 teaches the eye to ignore it.
    // Drawn through the same widget the compressor's panel uses, in its
    // compact width, so the master's reduction and a track's are one
    // picture of one quantity.
    let (reduction, lim_peak) = nav.limiter_gr.get();
    if nav.limiter_gr.is_held() {
        fields.push(field(Keep::Meter, super::super::meters::gr_meter_spans("lim", reduction, lim_peak, super::super::meters::GR_COMPACT_WIDTH), None));
    }
    fields
}

/// Beats left in the count-in, in the signature the take starts in —
/// eighths into a 7/8 — and how many digits the whole count takes, which
/// every number of it is drawn to, so a count down from 16 to 9 does not
/// narrow the bar and move what is beside it.
pub(super) fn count_in_beats(nav: &NavState, snap: &TransportSnapshot) -> (i64, usize) {
    let beat = nav.tempo.signature_at(snap.position_ticks).beat_ticks();
    let beats = |ticks: i64| (ticks + beat - 1) / beat;
    let left = beats(snap.count_in_remaining);
    (left, beats(snap.count_in_total.max(snap.count_in_remaining)).to_string().len())
}
