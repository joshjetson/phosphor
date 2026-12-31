//! The track header: the strip at the left of every lane, three rows tall,
//! in three widths.
//!
//! * **12 columns**, the narrow screen's: the row's number (a return's
//!   letter, the master's M), `fx`, the fader's
//!   dB, the arm; mute, solo, the input or chord follow, a meter; pan and
//!   the two sends.
//! * **20 columns**: the track's name, a thin fader beside its dB, `m s ●`,
//!   and a longer meter with its peak tick and clip light.
//! * **28 columns**: the device and its patch beside the name, a longer
//!   fader, and the meter's peak number.
//!
//! Every width carries every cell the cursor stops on — `h`/`l` walk the
//! same cells in the same order at any size — so a wider screen only ever
//! adds pictures and words, never a control. The cells are worked out once
//! ([`Cells::of`]) and laid out per width, so the three layouts cannot
//! disagree about what a cell says or how it is lit.
//!
//! A fader is a rail and a handle and a meter is eighth blocks
//! ([`super::kit::meter`]): side by side, the control never reads as a
//! level. The meter remembers its peak tick, peak number and clip light in
//! [`phosphor_app::state::meter_hold`]; they clear when playback starts.

use super::kit::meter::{dbfs, fader, meter_h, peak_words, Level, FLOOR_DB};
use super::*;

/// How wide the headers are on a screen `screen_w` columns wide.
pub(super) fn header_width(screen_w: u16) -> u16 {
    match screen_w {
        140.. => 28,
        100.. => 20,
        _ => 12,
    }
}

/// The fader's travel, for drawing its handle: the bottom of the stepped
/// range to the top of the makeup gain.
const FADER_BOTTOM_DB: f32 = TrackState::VOLUME_FLOOR_DB;
const FADER_TOP_DB: f32 = 6.0;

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

/// A cell's style: lit when it is on, the cursor's fill when the cursor is
/// on it — and otherwise on the header's own background, so a row of cells
/// reads as words beside the fader and the meter rather than as boxes.
pub(super) fn cell(active: bool, focused: bool, tc: Color) -> Style {
    let style = theme::btn_style(active, focused, tc);
    if focused { style } else { style.bg(theme::bg_val()) }
}

/// The arm dot's style: full red when the track will record, dim red when
/// it is armed but MIDI goes to another track (it records once selected),
/// quiet when it is not armed.
pub(super) fn arm_style(track: &TrackState) -> Style {
    let records = track.is_midi_target() || track.is_audio();
    if track.armed && records {
        Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())
    } else if track.armed {
        Style::default().fg(theme::rec_dim_val()).bg(theme::bg_val())
    } else {
        theme::dim()
    }
}

/// A solo switch's style: the theme's solo colour while it is on, a
/// plain cell while it is off.
pub(super) fn solo_style(soloed: bool, focused: bool, tc: Color) -> Style {
    if soloed {
        Style::default()
            .fg(theme::solo_active_fg())
            .bg(if focused { theme::solo_focused_bg() } else { theme::solo_active_bg() })
            .add_modifier(Modifier::BOLD)
    } else {
        cell(false, focused, tc)
    }
}

/// Where the fader's handle sits along its rail, 0..1.
pub(super) fn fader_position(volume: f32) -> f32 {
    phosphor_dsp::meter::db_of(volume)
        .map_or(0.0, |db| (db - FADER_BOTTOM_DB) / (FADER_TOP_DB - FADER_BOTTOM_DB))
}

/// What the header's device line says the track is: a drum rack by its
/// kit, an instrument by its name and patch, a plugin by its name, a bus by
/// what is in it, a group by how much it holds.
///
/// One string, built once a frame for each wide header: the names it is
/// made of are the instruments' and the banks' own `'static` text, the
/// patch lookup is a table, and a DX7 voice's padding is closed up as it
/// is copied rather than through a list of its words.
pub(super) fn device_words(nav: &NavState, index: usize) -> std::borrow::Cow<'static, str> {
    use std::borrow::Cow;
    let Some(track) = nav.tracks.get(index) else { return Cow::Borrowed("") };
    // A return's name is what is in it already; the device line says what
    // the row is, the arrow a return's mark.
    if track.return_slot().is_some() {
        return Cow::Borrowed("\u{21a9} return");
    }
    if track.is_master() {
        return Cow::Borrowed("the mix");
    }
    if track.is_group() {
        let held = nav.group_members(index).len();
        return Cow::Owned(format!("group \u{00b7} {held}"));
    }
    if track.is_audio() {
        return Cow::Borrowed("audio");
    }
    let Some(instrument) = track.instrument_type else { return Cow::Borrowed("") };
    if let Some(kit) = track.user_kit() {
        return Cow::Owned(kit.name.clone());
    }
    // The player's preset by its own name, as the patch control reads it.
    if let Some(name) = &track.preset {
        return Cow::Owned(format!("{} \u{00b7} {name}", instrument.label()));
    }
    let patch = phosphor_app::factory::patch_selector(instrument)
        .and_then(|p| super::params::discrete_label(Some(instrument), &track.synth_params, p));
    match (instrument, patch) {
        (InstrumentType::DrumRack, Some(kit)) => Cow::Borrowed(kit),
        (_, Some(patch)) => {
            let label = instrument.label();
            let mut words = String::with_capacity(label.len() + 3 + patch.len());
            words.push_str(&label);
            words.push_str(" \u{00b7}");
            for word in patch.split_whitespace() {
                words.push(' ');
                words.push_str(word);
            }
            Cow::Owned(words)
        }
        (_, None) => instrument.label(),
    }
}

/// Every cell of one header, worked out once and laid out per width.
struct Cells {
    /// The accent bar down the left edge, and its style.
    spine: (&'static str, Style),
    /// The row's number, or a return's letter, two columns wide.
    letter: Span<'static>,
    /// `fx` (or `frz`) and the fader's dB, on every row, and the arm
    /// switch or a group's fold — not on a bus.
    fx: Span<'static>,
    vol: Span<'static>,
    arm: Option<Span<'static>>,
    mute: Span<'static>,
    /// Not on a return or the master: they are always heard.
    solo: Option<Span<'static>>,
    /// An audio track's input or an instrument's chord follow, when it
    /// shows, and which of the two it is.
    side: Option<Span<'static>>,
    side_is: TrackElement,
    /// The arm switch as a cell: not a group's fold, which only looks like
    /// one.
    arm_is: Option<TrackElement>,
    /// The routing line's cells: a track's pan, sends A and B and `+n`; a
    /// return's pan and `pst`/`pre` switch; the master's mono check.
    routing: Option<Vec<(Span<'static>, TrackElement)>>,
    /// The key-listen and pattern marks.
    marks: Vec<Span<'static>>,
    /// What the meter shows, and its peak number.
    level: Level,
    peak_number: Option<f32>,
    /// The fader's handle, 0..1, and whether the cursor is on it.
    fader_at: f32,
    fader_focus: bool,
    /// The track's colour, and whether the row is dimmed by mute or solo.
    tc: Color,
    dim: bool,
}

impl Cells {
    fn of(ctx: &TrackCtx) -> Self {
        let TrackCtx { track, index, is_cursor: cur, is_selected: sel, is_dimmed: dim, vu_level, nav, .. } = *ctx;
        let tc = theme::track_color(track.color_index);
        let id = nav.row_tag(index);
        let is_special = track.is_bus();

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
        let ac_s = if cur || sel || in_sel {
            Style::default().fg(ac_tc).bg(theme::bg_val())
        } else {
            Style::default().fg(theme::dim_color(ac_tc, if dim { 15 } else { 30 })).bg(theme::bg_val())
        };
        // The strip's number names the row; at 40% of a bus's darker colour it
        // could not be read.
        let id_s = Style::default().fg(theme::dim_color(tc, if dim { 35 } else { 75 })).bg(theme::bg_val());

        // Record arm dot. Honest about routing: MIDI goes to one track at a
        // time, so an armed track that is not the MIDI target will not record
        // until it is selected — its dot draws dim, meaning "will record when
        // selected", instead of a full red that promises something the mixer
        // will not do. Every armed audio track records, whichever track the
        // keys are on.
        let arm_s = arm_style(track);

        let focus = |e: TrackElement| sel && nav.track_element == e;
        // Every row has a fader: a send's return level and the master's
        // volume are faders as much as a track's is.
        let v_f = focus(TrackElement::Volume);
        let volume = super::lfo::Mark::strip_value(nav, track, phosphor_app::lfo::Target::Volume, track.volume, v_f);
        // A hardware synth's fader is its MIDI volume, and reads as the
        // CC 7 it sends rather than as decibels of a sound not here.
        let label = match track.external_out() {
            Some(_) => format!("{:>3}", phosphor_core::mixer::volume_cc(volume)),
            None => fader_label(volume),
        };
        let vol = Span::styled(label, cell(nav.element_locked && v_f, v_f, tc));
        // Every row has inserts too, a bus's and the master's among them.
        // A frozen track's are in its frozen audio, so the cell says `frz`
        // instead — red when the audio is missing or out of date and the
        // track is playing live.
        let fx_f = focus(TrackElement::Fx);
        let fx = match &track.frozen {
            Some(frozen) if frozen.audio_for(&nav.tempo, &nav.chord_map).is_ok() => {
                Span::styled("frz", cell(true, fx_f, tc))
            }
            Some(_) => Span::styled("frz", Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())),
            None => Span::styled("fx", cell(!track.fx_chain.is_empty(), fx_f, tc)),
        };
        // A group records nothing; where its arm would be, its fold. A bus
        // has neither.
        let arm = (!is_special).then(|| {
            if track.is_group() {
                Span::styled(if track.folded { "\u{25B8}" } else { "\u{25BE}" }, Style::default().fg(tc).bg(theme::bg_val()))
            } else {
                Span::styled(if track.armed { "\u{25CF}" } else { " " }, arm_s)
            }
        });

        let solo_s = solo_style(track.soloed, focus(TrackElement::Solo), tc);
        // A mute lane playing decides the switch.
        let mute = Span::styled("m", cell(nav.shows_muted(track), focus(TrackElement::Mute), tc));
        let solo = track.has_cell(TrackElement::Solo).then(|| Span::styled("s", solo_s));

        // An audio track's input — the cell the cursor stops on, crossed out
        // while monitoring is off, red when the interface has no such input
        // — or an instrument row's chord follow, in the same place: shown
        // when it is on and when the cursor is on it, and nothing at all
        // otherwise, so a track that does not follow pays no columns for the
        // possibility.
        let side = if track.is_audio() {
            let mut in_s = cell(false, focus(TrackElement::Input), tc);
            if !track.monitor {
                in_s = in_s.add_modifier(Modifier::CROSSED_OUT | Modifier::DIM);
            }
            let computer_trouble = track.input.is_computer() && nav.audio_setup.computer.trouble_for(&track.computer).is_some();
            if nav.audio_setup.missing_input(track.input).is_some() || computer_trouble {
                in_s = in_s.fg(theme::rec_active_val());
            }
            Some(Span::styled(phosphor_app::audio_track::setup::input_label(track.input), in_s))
        } else {
            let follow_f = focus(TrackElement::Follow);
            let following = track.engine_follow() != phosphor_core::midi_fx::Follow::Off;
            // A follow mode a live chordulator stands in front of: drawn,
            // struck through, so the override is in sight rather than the
            // mode vanishing.
            let overridden = track.follow != phosphor_core::midi_fx::Follow::Off && track.chordulator_leads();
            (!is_special && (following || follow_f || overridden)).then(|| {
                let mut follow_s = cell(following, follow_f, tc);
                if track.follow_refusal().is_some() || overridden {
                    follow_s = follow_s.add_modifier(Modifier::CROSSED_OUT | Modifier::DIM);
                }
                let shown = if overridden { track.follow } else { track.engine_follow() };
                let tag = match shown.tag() {
                    "" => "fol",
                    tag => tag,
                };
                Span::styled(tag, follow_s)
            })
        };

        // Where the track is going. Pan, send A, send B: here rather than on
        // a page of their own because a send nobody can see is a send nobody
        // opens. A pan or a send an LFO is moving reads where it is now, as
        // the fader does; the cursor on it reads the setting it turns.
        let pan_span = |pan: f32| {
            let pan_f = focus(TrackElement::Pan);
            (Span::styled(phosphor_app::format::pan_cell(pan), cell(track.pan.abs() > 0.001, pan_f, tc)), TrackElement::Pan)
        };
        let routing = if !is_special {
            use phosphor_app::lfo::Target;
            let now = |target, base, focused| super::lfo::Mark::strip_value(nav, track, target, base, focused);
            // The two cells are the first two returns by place, A and B,
            // whatever slots they are in, each wearing its letter: `A▊`
            // with a small bar of how much, `A··` when off, and the number
            // itself, `A35`, while the cursor is on it. A song with fewer
            // returns has a quiet dash.
            // A track that also sends past B makes room for its `+n` with a
            // one-cell bar in each send: eight steps still read at a glance.
            let more = nav.more_sends(index);
            let bar_cells = if more > 0 { 1 } else { 2 };
            let send_cell = |place: usize, element: TrackElement| {
                let focused = focus(element);
                let letter = phosphor_app::state::returns::place_letter(place);
                let Some(slot) = nav.return_at_place(place) else {
                    return (Span::styled(" \u{2013} ", cell(false, focused, tc)), element);
                };
                // A hardware synth's sound never comes back in: its sends
                // have nothing to send, and say so dimmed.
                if track.external_out().is_some() {
                    let style = if focused { cell(false, true, tc) } else { theme::dim() };
                    return (Span::styled(format!("{letter}{}", "\u{00b7}".repeat(bar_cells)), style), element);
                }
                let gain = now(Target::Send(slot), track.send(slot), focused);
                let text = match phosphor_app::sends::cell_number(letter, gain) {
                    Some(number) if focused => number,
                    Some(_) => format!("{letter}{}", super::kit::meter::send_bar(phosphor_app::sends::percent(gain) / 100.0, bar_cells, None)),
                    None => format!("{letter}{}", "\u{00b7}".repeat(bar_cells)),
                };
                (Span::styled(text, cell(track.send(slot) > 0.0, focused, tc)), element)
            };
            let mut cells = vec![
                pan_span(now(Target::Pan, track.pan, focus(TrackElement::Pan))),
                send_cell(0, TrackElement::SendA),
                send_cell(1, TrackElement::SendB),
            ];
            // `+2`: sends to returns past B, which have no cell of their
            // own — Enter or a click opens the sends block, where they are.
            match more {
                0 => {}
                n => cells.push((
                    Span::styled(format!("+{}", n.min(9)), cell(true, focus(TrackElement::MoreSends), tc)),
                    TrackElement::MoreSends,
                )),
            }
            Some(cells)
        } else if track.return_slot().is_some() {
            // A return's line: where it sits in the master's image, and
            // whether the tracks feed it from before their faders or after.
            Some(vec![
                pan_span(track.pan),
                (
                    Span::styled(if track.pre_fader { "pre" } else { "pst" }, cell(track.pre_fader, focus(TrackElement::PrePost), tc)),
                    TrackElement::PrePost,
                ),
            ])
        } else if track.is_master() {
            // The master's: its mono check, lit while the speakers play mono.
            let mono = ctx.nav.master.mono;
            Some(vec![(Span::styled("mono", cell(mono, focus(TrackElement::Mono), tc)), TrackElement::Mono)])
        } else {
            None
        };

        // **The track that is playing its key says so on its own row**,
        // blinking in the record light's colour; and a pattern running on
        // this track — the one that matters, on a track that also has clips
        // on it, is two copies of the same part, which sounds like a badly
        // tuned instrument rather than like a mistake anyone made.
        let mut marks = Vec::new();
        if nav.is_key_listening(index) {
            marks.push(Span::styled(
                " K",
                if super::meters::blink_on() {
                    Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
                } else {
                    theme::dim()
                },
            ));
        }
        // An external synth says so, and says it red while its port is not
        // there — no port picked, or the synth unplugged — so a track that
        // is silent for that reason does not look like one that is quiet.
        if let Some(ext) = track.external_out() {
            let style = if nav.midi_out.is_open(&ext.port) {
                Style::default().fg(theme::dim_color(tc, 60)).bg(theme::bg_val())
            } else {
                Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())
            };
            marks.push(Span::styled(" ext", style));
        }
        if track.sequencer.as_deref().is_some_and(|s| s.is_playing()) {
            let doubled = !track.clips.is_empty();
            marks.push(Span::styled(
                if doubled { " \u{203C}" } else { " \u{25B6}" },
                if doubled {
                    theme::amber_bright().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme::dim_color(tc, 60)).bg(theme::bg_val())
                },
            ));
        }

        // The meter. Armed, an audio track's reads its input — what a
        // player setting up a recording is watching — with the input's own
        // clip warning; every other row reads the track's output, with the
        // peak tick, peak number and clip light the meters hold.
        let held = nav.meters.at(index);
        let id_num = track.mixer_id.unwrap_or(usize::MAX);
        let (level, peak_number) = if track.is_audio() && track.armed {
            let input = track.handle.as_ref().map_or(0.0, |h| h.input_vu.get().0);
            (Level { db: dbfs(input), peak_db: FLOOR_DB - 1.0, clipped: nav.audio_setup.clipped(id_num) }, None)
        } else {
            let tick = if dim { 0.0 } else { held.tick() };
            (Level { db: dbfs(vu_level), peak_db: dbfs(tick), clipped: held.clipped }, Some(held.max))
        };

        Self {
            spine: (ac, ac_s),
            // Two columns whatever it says — `1`, `12`, `A`, `M` — so the
            // cells after it stand in the same columns on every row.
            letter: Span::styled(format!("{id:>2}"), id_s),
            fx,
            vol,
            arm,
            mute,
            solo,
            side,
            side_is: if track.is_audio() { TrackElement::Input } else { TrackElement::Follow },
            arm_is: (!track.is_group()).then_some(TrackElement::RecordArm),
            routing,
            marks,
            level,
            peak_number,
            fader_at: fader_position(track.volume),
            fader_focus: v_f,
            tc,
            dim,
        }
    }
}

/// A row being written: its spans, and where the pictures go once the text
/// is down.
#[derive(Default)]
struct Row {
    spans: Vec<Span<'static>>,
    width: u16,
    meter: Option<(u16, u16)>,
    fader: Option<(u16, u16)>,
    /// The cells the cursor steps onto, where they landed: a click on one
    /// is the cursor put there.
    cells: Vec<(u16, u16, TrackElement)>,
}

impl Row {
    fn push(&mut self, span: Span<'static>) {
        self.width += span.content.chars().count() as u16;
        self.spans.push(span);
    }

    /// `span`, as the cell `element`.
    fn cell(&mut self, span: Span<'static>, element: TrackElement) {
        self.cell_if(span, Some(element));
    }

    /// `span`, as the cell `element` if it is one.
    fn cell_if(&mut self, span: Span<'static>, element: Option<TrackElement>) {
        if let Some(element) = element {
            self.cells.push((self.width, span.content.chars().count() as u16, element));
        }
        self.push(span);
    }

    fn gap(&mut self, n: usize) {
        self.push(Span::styled(" ".repeat(n), theme::bg()));
    }

    /// The routing line's cells in its eleven columns, a space between
    /// each — and, on a track whose `+n` would not fit, the spaces from the
    /// last one back given up first, so every cell stays whole.
    fn routing(&mut self, cells: &[(Span<'static>, TrackElement)]) {
        const ROOM: usize = 11;
        let text: usize = cells.iter().map(|(span, _)| span.width()).sum();
        let spaces = ROOM.saturating_sub(text).min(cells.len().saturating_sub(1));
        let mut used = 0;
        for (i, (span, element)) in cells.iter().enumerate() {
            if i > 0 && i <= spaces {
                self.gap(1);
                used += 1;
            }
            used += span.width();
            self.cell(span.clone(), *element);
        }
        self.gap(ROOM.saturating_sub(used));
    }

    /// The solo cell, or its room left blank on a strip that has none, so
    /// the meters still line up down the pane.
    fn solo(&mut self, c: &Cells) {
        match &c.solo {
            Some(solo) => self.cell(solo.clone(), TrackElement::Solo),
            None => self.gap(1),
        }
    }

    /// Room for a picture `w` cells wide, drawn after the text.
    fn hole(&mut self, w: u16) -> (u16, u16) {
        let at = (self.width, w);
        self.gap(usize::from(w));
        at
    }
}

pub(super) fn render_header(frame: &mut Frame, area: Rect, ctx: &TrackCtx, hits: &mut HitMap) {
    let c = Cells::of(ctx);
    let rows = if area.width >= 20 { wide(&c, ctx, area.width) } else { narrow(&c) };
    let lines: Vec<Line> = rows.iter().map(|r| Line::from(r.spans.clone())).collect();
    frame.render_widget(Paragraph::new(lines), area);
    for (y, row) in rows.iter().enumerate().take(usize::from(area.height)) {
        for &(x, w, element) in &row.cells {
            let rect = Rect::new(area.x + x, area.y + y as u16, w, 1).intersection(area);
            hits.add(rect, Target::Track(ctx.index, element));
        }
        if let Some((x, w)) = row.fader {
            hits.add(Rect::new(area.x + x, area.y + y as u16, w, 1).intersection(area), Target::Track(ctx.index, TrackElement::Volume));
        }
    }

    // The pictures, into the holes the text left for them.
    let buf = frame.buffer_mut();
    let bg = theme::bg_val();
    for (y, row) in rows.iter().enumerate() {
        let y = area.y + y as u16;
        if y >= area.bottom() {
            break;
        }
        if let Some((x, w)) = row.meter {
            meter_h(buf, area.x + x, y, w.min(area.width.saturating_sub(x)), c.level, bg);
        }
        if let Some((x, w)) = row.fader {
            let fbg = if c.fader_focus { cell(false, true, c.tc).bg.unwrap_or(bg) } else { bg };
            let ink = theme::dim_color(c.tc, if c.dim { 40 } else { 85 });
            fader(buf, area.x + x, y, w.min(area.width.saturating_sub(x)), c.fader_at, ink, fbg);
        }
    }
}

/// The twelve-column header: every cell, no words.
fn narrow(c: &Cells) -> Vec<Row> {
    let spine = || Span::styled(c.spine.0, c.spine.1);
    let mut r0 = Row::default();
    r0.push(spine());
    r0.cell(c.letter.clone(), TrackElement::Label);
    r0.gap(1);
    r0.cell(c.fx.clone(), TrackElement::Fx);
    if c.fx.content.chars().count() < 3 {
        r0.gap(1);
    }
    r0.cell(c.vol.clone(), TrackElement::Volume);
    if let Some(arm) = &c.arm {
        r0.gap(1);
        r0.cell_if(arm.clone(), c.arm_is);
    }

    let mut r1 = Row::default();
    r1.push(spine());
    r1.gap(if c.side.is_some() { 1 } else { 2 });
    r1.cell(c.mute.clone(), TrackElement::Mute);
    r1.gap(1);
    r1.solo(c);
    r1.gap(1);
    if let Some(side) = &c.side {
        r1.cell(side.clone(), c.side_is);
    }
    r1.meter = Some(r1.hole(3));
    for mark in &c.marks {
        r1.push(mark.clone());
    }

    let mut r2 = Row::default();
    r2.push(spine());
    match &c.routing {
        Some(cells) => r2.routing(cells),
        None => r2.push(Span::styled("\u{2500}".repeat(11), theme::border_style())),
    }
    vec![r0, r1, r2]
}

/// The twenty- and twenty-eight-column header: the name, a fader beside
/// its dB, a meter with its peak tick and clip light — and at 28 the
/// device and the peak number.
fn wide(c: &Cells, ctx: &TrackCtx, width: u16) -> Vec<Row> {
    let roomy = width >= 28;
    let spine = || Span::styled(c.spine.0, c.spine.1);
    let usable = usize::from(width - 1);

    // Row 0: the letter and the name, the marks, the device, then `fx`.
    let mut r0 = Row::default();
    r0.push(spine());
    r0.cell(c.letter.clone(), TrackElement::Label);
    r0.gap(1);
    let fx_w = 1 + c.fx.content.chars().count().max(2);
    let marks_w: usize = c.marks.iter().map(|m| m.content.chars().count()).sum();
    let room = usable.saturating_sub(c.letter.width() + 1 + fx_w + marks_w);
    let name_s = Style::default()
        .fg(if c.dim { theme::dim_color(c.tc, 45) } else { theme::bright_val() })
        .bg(theme::bg_val())
        .add_modifier(Modifier::BOLD);
    let name = phosphor_app::state::elide_right(&ctx.nav.strip_name(ctx.index), room);
    let name_w = name.chars().count();
    r0.cell(Span::styled(name, name_s), TrackElement::Label);
    for mark in &c.marks {
        r0.push(mark.clone());
    }
    let left = room.saturating_sub(name_w);
    if roomy && left > 3 {
        let device = phosphor_app::state::elide_right(&device_words(ctx.nav, ctx.index), left - 2);
        let pad = left - device.chars().count();
        r0.gap(pad);
        r0.push(Span::styled(device, Style::default().fg(theme::dim_color(c.tc, if c.dim { 40 } else { 70 })).bg(theme::bg_val())));
    } else {
        r0.gap(left);
    }
    r0.gap(1 + 2usize.saturating_sub(c.fx.content.chars().count()));
    r0.cell(c.fx.clone(), TrackElement::Fx);

    // Row 1: the fader and its dB, then m s and the arm, then the input or
    // the follow. A bus's fader is its return level, the master's the
    // song's: the same rail in the same place as a track's.
    let mut r1 = Row::default();
    r1.push(spine());
    let tail = 1 + 5 + c.side.as_ref().map_or(0, |s| 1 + s.content.chars().count()) as u16;
    r1.fader = Some(r1.hole((width - 1).saturating_sub(tail + 4)));
    r1.cell(c.vol.clone(), TrackElement::Volume);
    r1.gap(1);
    r1.cell(c.mute.clone(), TrackElement::Mute);
    r1.gap(1);
    r1.solo(c);
    r1.gap(1);
    match &c.arm {
        Some(arm) => r1.cell_if(arm.clone(), c.arm_is),
        None => r1.push(Span::styled(" ", theme::bg())),
    }
    if let Some(side) = &c.side {
        r1.gap(1);
        r1.cell(side.clone(), c.side_is);
    }

    // Row 2: the meter, its peak number at 28, then pan and the sends. A
    // bus has no pan or sends, so their place is left blank: its meter
    // keeps the width every row's has, and the levels compare down the
    // pane.
    let mut r2 = Row::default();
    r2.push(spine());
    let peak = c.peak_number.filter(|_| roomy);
    let routing_w = 12u16;
    let meter_w = (width - 1).saturating_sub(routing_w + if peak.is_some() { 5 } else { 0 });
    r2.meter = Some(r2.hole(meter_w));
    if let Some(peak) = peak {
        let s = if c.level.clipped {
            Style::default().fg(theme::glow().clip).bg(theme::bg_val())
        } else {
            theme::quiet()
        };
        r2.push(Span::styled(peak_words(peak), s));
        r2.gap(1);
    }
    r2.gap(1);
    match &c.routing {
        Some(cells) => r2.routing(cells),
        None => r2.gap(usize::from(routing_w) - 1),
    }
    vec![r0, r1, r2]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exactly three characters at every fader position, because the
    /// narrow header has no slack: one character more and the record-arm
    /// dot is pushed off the end of the track header.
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

    /// The header grows with the screen, in three steps.
    #[test]
    fn the_header_grows_in_three_steps() {
        assert_eq!(header_width(60), 12);
        assert_eq!(header_width(99), 12);
        assert_eq!(header_width(100), 20);
        assert_eq!(header_width(160), 28);
    }

    /// The handle runs the travel: silent at the bottom, unity most of the
    /// way up, the top of the makeup gain at the end.
    #[test]
    fn the_fader_handle_runs_the_travel() {
        assert_eq!(fader_position(0.0), 0.0);
        assert!((fader_position(1.0) - 40.0 / 46.0).abs() < 1e-4);
        assert!((fader_position(2.0) - 1.0).abs() < 0.01);
    }
}
