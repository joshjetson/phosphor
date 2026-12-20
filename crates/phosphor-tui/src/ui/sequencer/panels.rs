//! The step grid's bands under the lanes: the step's knobs, the chord
//! readout, the pattern's knobs, and the slots.

use super::*;

/// A mode's name in three characters, for a knob that sits in a row of nine.
/// The full word is on the readout line under it.
fn mode_short(mode: Mode) -> &'static str {
    match mode {
        Mode::Chromatic => "off",
        Mode::Ionian => "ion",
        Mode::Dorian => "dor",
        Mode::Phrygian => "phr",
        Mode::Lydian => "lyd",
        Mode::Mixolydian => "mix",
        Mode::Aeolian => "aeo",
        Mode::Locrian => "loc",
    }
}

/// The value and dial position of one control.
pub(super) fn knob_of(seq: &Seq, knob: SeqKnob) -> Knob {
    let pattern = seq.state.pattern();
    let step = *seq.step();
    let lane = seq.lane();
    let label = knob.label();

    match knob {
        SeqKnob::Child => {
            let choices: Vec<_> = crate::app::sequencer_keys::child_choices().collect();
            let at = seq
                .child
                .and_then(|c| choices.iter().position(|&x| x == c))
                .unwrap_or(0);
            let name = seq.child.map_or("—".into(), InstrumentType::label);
            Knob::at(label, name, at, choices.len())
        }
        SeqKnob::Pitch => {
            // One control. The storage is an octave and a key; what the
            // player is given is a note, and a degree beside it when the
            // pattern is in a mode.
            let root = step.root();
            let value = match chords::degree_label(pattern.mode, pattern.tonic, root) {
                Some(degree) => format!("{degree}\u{00B7}{}", chords::note_label(root)),
                None => chords::note_label(root),
            };
            Knob::new(label, value, f64::from(root) / 127.0)
        }
        SeqKnob::Chord => Knob::at(
            label,
            chords::chord_name(step.chord_kind()),
            step.chord_kind().index() as usize,
            Chord::ALL.len(),
        ),
        SeqKnob::Voicing => Knob::at(
            label,
            step.voicing_kind().label(),
            step.voicing_kind().index() as usize,
            Voicing::ALL.len(),
        ),
        SeqKnob::RootBelow => Knob::toggle(label, step.root_below()),
        SeqKnob::Gate => {
            if step.gate == Step::TIE {
                Knob::new(label, "tie", 1.0)
            } else {
                Knob::new(
                    label,
                    format!("{}%", step.gate),
                    f64::from(step.gate) / f64::from(Step::MAX_GATE),
                )
            }
        }
        SeqKnob::Chance => Knob::new(
            label,
            format!("{}%", step.chance),
            f64::from(step.chance) / f64::from(phosphor_core::chance::ALWAYS),
        ),
        SeqKnob::Voice => Knob::new(
            label,
            format!("{} {}", drum_label(lane.note, seq.kit), lane.note),
            f64::from(lane.note) / 127.0,
        ),
        SeqKnob::Mute => Knob::toggle(label, lane.muted),
        SeqKnob::Solo => Knob::toggle(label, lane.soloed),
        SeqKnob::Hits => {
            // Counted, not stored: the lane's steps are the only record, so
            // hand-drawn hits and spread ones read the same way. At most
            // thirty-two flags, the same walk the grid row above just drew.
            let steps = pattern.step_count();
            let hits = phosphor_app::sequencer::euclid::hit_count(lane, steps);
            Knob::at(label, format!("{hits}/{steps}"), hits, steps + 1)
        }
        // Not a setting but a pair of arrows: the lane's position is its
        // steps, so there is no number here that would mean anything.
        SeqKnob::Rot => Knob::new(label, "\u{25c2} \u{25b8}", 0.5),
        SeqKnob::Length => Knob::at(
            label,
            format!("{}", pattern.step_count()),
            STEP_COUNTS.iter().position(|&c| c == pattern.steps).unwrap_or(3),
            STEP_COUNTS.len(),
        ),
        SeqKnob::Rate => Knob::at(
            label,
            pattern.rate.label(),
            pattern.rate.index() as usize,
            Rate::ALL.len(),
        ),
        SeqKnob::Swing => Knob::new(
            label,
            format!("{}%", pattern.swing),
            f64::from(pattern.swing - PatternBlock::MIN_SWING)
                / f64::from(PatternBlock::MAX_SWING - PatternBlock::MIN_SWING),
        ),
        SeqKnob::DefaultGate => Knob::new(
            label,
            format!("{}%", pattern.default_gate),
            f64::from(pattern.default_gate) / f64::from(Step::MAX_GATE),
        ),
        SeqKnob::BaseVelocity => {
            Knob::new(label, format!("{}", pattern.base_vel), f64::from(pattern.base_vel) / 127.0)
        }
        SeqKnob::AccentVelocity => Knob::new(
            label,
            format!("{}", pattern.accent_vel),
            f64::from(pattern.accent_vel) / 127.0,
        ),
        SeqKnob::Mode => Knob::at(
            label,
            mode_short(pattern.mode),
            pattern.mode.index() as usize,
            Mode::ALL.len(),
        ),
        SeqKnob::Tonic => Knob::at(
            label,
            chords::note_name(pattern.tonic),
            pattern.tonic as usize,
            12,
        ),
        SeqKnob::Switch => Knob::at(
            label,
            seq.state.switch_quant().label(),
            seq.state.switch_quant().index() as usize,
            SwitchQuant::ALL.len(),
        ),
    }
}

/// The controls belonging to the step under the cursor — or to the lane,
/// when the lane is a drum voice and the step only says *when*.
pub(super) fn step_rows(seq: &Seq) -> LaidOut {
    let knobs: Vec<Knob> = crate::app::sequencer_keys::step_knobs(seq.state)
        .iter()
        .map(|&knob| knob_of(seq, knob))
        .collect();
    // Both the row and the step, on either kind of row: the panel holds
    // knobs for each (hits and rot turn the row; chance, and on a synth row
    // the pitch, belong to the step).
    let title = format!(
        "lane {} \u{00b7} step {}",
        lane_label(seq.state, seq.kit, seq.state.lane_cursor()),
        seq.state.step_cursor() + 1
    );
    seq.knob_rows(&title, &knobs, SeqBand::Step)
}

/// What the step under the cursor is playing, spelled out.
///
/// The chord's name and its notes, always on the screen: a player should not
/// have to open anything to find out what `min7` in the second inversion
/// actually sounds like.
///
/// Only drawn on a melodic pattern. On a kit the row a step is on is already
/// named after the sound it plays, which is the same question answered by
/// the grid itself.
pub(super) fn readout_line(seq: &Seq) -> Line<'static> {
    let state = seq.state;
    let pattern = state.pattern();
    let step = *state.step();

    let mark = if step.on { "\u{25B8}" } else { " " };
    let mut spans: Vec<Span> = vec![Span::styled(
        format!("{:>w$} ", mark, w = LABEL_W + 3),
        theme::dim(),
    )];

    let root = step.root();
    spans.push(Span::styled(
        chords::readout(
            root,
            step.chord_kind(),
            step.voicing_kind(),
            step.root_below(),
            pattern.mode,
            pattern.tonic,
        ),
        if step.on { theme::normal() } else { theme::dim() },
    ));
    if pattern.mode != Mode::Chromatic {
        spans.push(Span::styled(
            format!("   {} {}", pattern.mode.label(), chords::note_name(pattern.tonic)),
            theme::muted(),
        ));
    }
    if step.accent {
        spans.push(Span::styled("  accent", theme::amber_bright()));
    }
    Line::from(spans)
}

/// The pattern's own settings.
pub(super) fn pattern_rows(seq: &Seq) -> LaidOut {
    let knobs: Vec<Knob> = crate::app::sequencer_keys::PATTERN_KNOBS
        .iter()
        .map(|&knob| knob_of(seq, knob))
        .collect();
    seq.knob_rows("pattern", &knobs, SeqBand::Pattern)
}

/// The eight slots, what is playing, what is queued, and the chain.
pub(super) fn slots_line(seq: &Seq) -> Line<'static> {
    let state = seq.state;
    let focused = seq.on(SeqBand::Slots);
    let mut spans: Vec<Span> = vec![Span::styled(
        format!("{:>w$} ", "slots", w = LABEL_W + 3),
        if focused {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if seq.focused {
            theme::muted()
        } else {
            theme::dim()
        },
    )];

    for slot in 0..SLOTS as u8 {
        let selected = slot == state.selected_slot();
        let live = slot == state.live_slot() && state.is_playing();
        let queued = state.queued_slot() == Some(slot);
        let used = state.pattern_at(slot as usize).lanes.iter().any(|l| l.steps.iter().any(|s| s.on));

        let mut style = if live {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if queued {
            theme::amber()
        } else if used {
            Style::default().fg(seq.colour).bg(theme::bg_val())
        } else {
            theme::dim()
        };
        if selected {
            style = style.bg(if focused { theme::col_row_bg() } else { theme::col_highlight_bg() });
        }
        let mark = if live {
            '\u{25B6}'
        } else if queued {
            '\u{00BB}'
        } else if selected {
            '\u{25B8}'
        } else {
            ' '
        };
        spans.push(Span::styled(format!("{mark}{}", slot_letter(slot)), style));
        spans.push(Span::styled(" ", theme::bg()));
    }

    // Where a queued switch will land, beside the queueing itself. The knob
    // that sets it is on the pattern panel; this is the reading of it, and it
    // belongs next to the slot that is waiting on it.
    spans.push(Span::styled(
        format!(" on {} ", seq.state.switch_quant().label()),
        theme::muted(),
    ));

    let chain = state.chain();
    if chain.is_empty() {
        spans.push(Span::styled(" chain \u{2014}", theme::dim()));
    } else {
        spans.push(Span::styled(" chain ", theme::dim()));
        for entry in chain {
            let text = if entry.repeats > 1 {
                format!("{}\u{00D7}{} ", slot_letter(entry.slot), entry.repeats)
            } else {
                format!("{} ", slot_letter(entry.slot))
            };
            spans.push(Span::styled(text, theme::normal()));
        }
    }
    Line::from(spans)
}
