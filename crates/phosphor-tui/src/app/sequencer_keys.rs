//! Keys → [`SeqOp`]. Nothing else.
//!
//! Every key in the step grid names an operation and hands it to
//! [`App::sequencer_op`]. Not one of them reaches into a pattern, which is
//! what makes the same grid drivable by a box with sixteen buttons on it
//! later: the controller maps to the same ops, and there is no second
//! implementation of "toggle the step under the cursor" to disagree with.
//!
//! # The grammar
//!
//! The house pattern, applied to a machine with four bands of controls:
//!
//! ```text
//! j/k      down the screen      the sounds, then the panels under them
//! h/l      along a row          steps, knobs, slots
//! n        write a hit under the cursor
//! enter    grid: open its panel · step/pattern: hold the knob · slots: queue
//! esc      release a knob, then leave the band, then leave the view
//! [ ]      the sound — one keypress, at any depth, never a locked knob
//! ```
//!
//! `j` and `k` walk the rows that are on the screen. On a kit those are the
//! sounds, so the hand that reaches down from the kick gets the snare; on a
//! keyboard they are the eight voices a chord can be layered across. Off the
//! last one it carries on into the panels below, and back up off the step
//! panel it lands on the last row again. One column of things to stand on,
//! top to bottom.
//!
//! A locked knob takes every key it is given, exactly as the fader does:
//! `h`/`l` move it, `H`/`L` move it in strides, `Esc` lets go, and nothing
//! else gets a look. That is what makes `h` mean "adjust" without it also
//! meaning "move the cursor".

use super::*;

use phosphor_app::sequencer::ops::SeqOp;
use phosphor_app::sequencer::SequencerState;
use phosphor_core::pattern::{LANES, SLOTS};

use crate::state::{SeqBand, SeqKnob};

/// The controls the step band shows, in cursor order.
///
/// Two panels, because a drum lane and a keyboard lane are different
/// instruments: a lane pinned to a kit voice has no pitch to set, and a step
/// on it says only *when*.
pub(crate) fn step_knobs(state: &SequencerState) -> &'static [SeqKnob] {
    if state.lane().is_pitched() {
        &[
            SeqKnob::Pitch,
            SeqKnob::Chord,
            SeqKnob::Voicing,
            SeqKnob::RootBelow,
            SeqKnob::Gate,
            SeqKnob::Chance,
            SeqKnob::Hits,
            SeqKnob::Rot,
        ]
    } else {
        // A drum step has no pitch or gate of its own, but it has its odds:
        // a hat that only sometimes ticks is the drum machine's oldest trick.
        &[SeqKnob::Voice, SeqKnob::Mute, SeqKnob::Solo, SeqKnob::Chance, SeqKnob::Hits, SeqKnob::Rot]
    }
}

/// The controls the pattern band shows, in cursor order. The child comes
/// first: which instrument the sequencer drives is the biggest decision on
/// the band, and a knob nobody scrolls to is a knob nobody finds.
pub(crate) const PATTERN_KNOBS: [SeqKnob; 10] = [
    SeqKnob::Child,
    SeqKnob::Length,
    SeqKnob::Rate,
    SeqKnob::Swing,
    SeqKnob::DefaultGate,
    SeqKnob::BaseVelocity,
    SeqKnob::AccentVelocity,
    SeqKnob::Mode,
    SeqKnob::Tonic,
    SeqKnob::Switch,
];

/// The knobs of whichever band has the cursor, or none for the two bands that
/// have no knobs on them.
pub(crate) fn knobs_of(state: &SequencerState, band: SeqBand) -> &'static [SeqKnob] {
    match band {
        SeqBand::Step => step_knobs(state),
        SeqBand::Pattern => &PATTERN_KNOBS,
        SeqBand::Grid | SeqBand::Slots => &[],
    }
}

/// One press of a knob, as operations.
///
/// `coarse` is the shifted press: an octave rather than a semitone, five
/// percent rather than one. A control with no coarse setting ignores it,
/// which is better than inventing a stride nobody asked for.
///
/// Toggles read their own state so that a knob turned right always means on:
/// `h` and `l` on a switch are "off" and "on", not "flip" twice.
fn knob_ops(state: &SequencerState, knob: SeqKnob, delta: i8, coarse: bool) -> Vec<SeqOp> {
    let pattern = state.pattern();
    let step = state.step();
    let up = delta > 0;
    match knob {
        SeqKnob::Pitch => {
            vec![if coarse { SeqOp::NudgeOctave(delta) } else { SeqOp::NudgePitch(delta) }]
        }
        SeqKnob::Chord => vec![SeqOp::CycleChord(delta)],
        SeqKnob::Voicing => vec![SeqOp::CycleVoicing(delta)],
        SeqKnob::RootBelow => {
            if step.root_below() == up { Vec::new() } else { vec![SeqOp::ToggleRootBelow] }
        }
        SeqKnob::Gate => {
            // The gate walks in fives and off the top into the tie, so a
            // coarse press is five of them rather than a different control.
            vec![SeqOp::NudgeGate(if coarse { delta.saturating_mul(5) } else { delta })]
        }
        SeqKnob::Chance => vec![SeqOp::NudgeChance(delta.saturating_mul(if coarse { 25 } else { 5 }))],
        SeqKnob::Voice => {
            let note = state.lane().note;
            let stride = i32::from(delta) * if coarse { 12 } else { 1 };
            let next = (i32::from(note) + stride).clamp(0, 127) as u8;
            vec![SeqOp::SetLaneNote(next)]
        }
        SeqKnob::Mute => {
            if state.lane().muted == up { Vec::new() } else { vec![SeqOp::ToggleLaneMute] }
        }
        SeqKnob::Solo => {
            if state.lane().soloed == up { Vec::new() } else { vec![SeqOp::ToggleLaneSolo] }
        }
        SeqKnob::Hits => {
            // From what is on the lane now, so a hand-drawn row picks up
            // where it is rather than where the knob was last left. A beat's
            // worth of hits per stride on a sixteen-step bar.
            let steps = pattern.step_count();
            let hits = phosphor_app::sequencer::euclid::hit_count(state.lane(), steps) as i32;
            let stride = i32::from(delta) * if coarse { 4 } else { 1 };
            let next = (hits + stride).clamp(0, steps as i32);
            vec![SeqOp::Euclid { hits: next as u8 }]
        }
        SeqKnob::Rot => vec![SeqOp::RotateLane(delta)],
        SeqKnob::Length => vec![SeqOp::CycleLength(delta)],
        SeqKnob::Rate => vec![SeqOp::CycleRate(delta)],
        SeqKnob::Swing => vec![SeqOp::NudgeSwing(if coarse { delta.saturating_mul(5) } else { delta })],
        SeqKnob::DefaultGate => vec![SeqOp::NudgeDefaultGate(delta)],
        SeqKnob::BaseVelocity => {
            vec![SeqOp::NudgeBaseVelocity(if coarse { delta.saturating_mul(10) } else { delta })]
        }
        SeqKnob::AccentVelocity => {
            vec![SeqOp::NudgeAccentVelocity(if coarse { delta.saturating_mul(10) } else { delta })]
        }
        SeqKnob::Mode => vec![SeqOp::CycleMode(delta)],
        SeqKnob::Tonic => {
            let next = (i32::from(pattern.tonic) + i32::from(delta)).rem_euclid(12) as u8;
            vec![SeqOp::SetTonic(next)]
        }
        SeqKnob::Switch => vec![SeqOp::CycleSwitchQuant(delta)],
        // Needs the track, not the sequencer state — handled by the caller.
        SeqKnob::Child => Vec::new(),
    }
}

/// The instruments a sequencer may drive: everything except itself.
pub(crate) fn child_choices() -> impl Iterator<Item = InstrumentType> {
    InstrumentType::ALL.iter().copied().filter(|t| !t.is_sequencer())
}

impl App {
    /// One key, in the step grid.
    pub(crate) fn handle_sequencer_keys(&mut self, key: crossterm::event::KeyEvent) {
        use crate::debug_log as dbg;

        // A tab open on a track with no sequencer on it can still be left.
        if self.nav.current_track().and_then(|t| t.sequencer.as_deref()).is_none() {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.nav.escape();
            }
            return;
        }

        dbg::user(&format!(
            "sequencer: {:?} band={:?} knob={} locked={}",
            key.code,
            self.nav.clip_view.sequencer.band,
            self.nav.clip_view.sequencer.knob,
            self.nav.clip_view.sequencer.locked,
        ));

        if self.nav.clip_view.sequencer.locked {
            self.sequencer_locked_key(key);
            return;
        }

        // A number being typed is abandoned the moment anything else is
        // pressed, so a `1` left over from a change of mind cannot turn the
        // next `2` into step twelve.
        if !matches!(key.code, KeyCode::Char('0'..='9')) {
            self.nav.clip_view.sequencer.digits.clear();
        }
        if self.sequencer_band_key(key) {
            return;
        }
        self.sequencer_view_key(key);
    }

    /// A knob is held: `h`/`l` move it, `H`/`L` move it in strides, and every
    /// other key is swallowed so that nothing leaks out of a locked control.
    fn sequencer_locked_key(&mut self, key: crossterm::event::KeyEvent) {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.nav.clip_view.sequencer.locked = false;
                self.status_message = None;
            }
            KeyCode::Char('H') => self.sequencer_adjust(-1, true),
            KeyCode::Char('L') => self.sequencer_adjust(1, true),
            KeyCode::Char('h') | KeyCode::Left => self.sequencer_adjust(-1, shift),
            KeyCode::Char('l') | KeyCode::Right => self.sequencer_adjust(1, shift),
            _ => {}
        }
    }

    /// Turn the knob under the cursor.
    pub(crate) fn sequencer_adjust(&mut self, delta: i8, coarse: bool) {
        let view_band = self.nav.clip_view.sequencer.band;
        let cursor = self.nav.clip_view.sequencer.knob;
        let Some(state) = self.nav.current_track().and_then(|t| t.sequencer.as_deref()) else {
            return;
        };
        let knobs = knobs_of(state, view_band);
        let Some(&knob) = knobs.get(cursor) else { return };
        // The child knob walks the instrument list, which lives on the track
        // rather than in the sequencer state the pure knob table can see.
        if knob == SeqKnob::Child {
            let current = self.nav.current_track().and_then(|t| t.instrument_type);
            let choices: Vec<_> = child_choices().collect();
            let at = current
                .and_then(|c| choices.iter().position(|&x| x == c))
                .unwrap_or(0);
            let next = (at as i32 + i32::from(delta)).rem_euclid(choices.len() as i32) as usize;
            self.sequencer_op(SeqOp::SetChild(choices[next]));
            return;
        }
        let ops = knob_ops(state, knob, delta, coarse);
        if knob == SeqKnob::Chance && self.refuse_empty_step() {
            return;
        }
        for op in ops {
            if matches!(op, SeqOp::Euclid { .. } | SeqOp::RotateLane(_)) {
                self.shape_lane(op);
            } else {
                self.sequencer_op(op);
            }
        }
    }

    /// A drum sequencer's rows, after its kit may have moved under them:
    /// the patterns whose rows moved to the audio thread, and the one thing
    /// worth saying about it. Nothing at all when no row moved.
    pub(crate) fn send_kit_rows(&mut self, track_idx: usize) {
        let Some(followed) = self.nav.kit_rows_followed.take() else { return };
        for sync in self.nav.sequencer_syncs(track_idx, followed.moved) {
            let _ = self.engine.shared.mixer_command_tx.send(sync.command());
        }
        if let Some(words) = followed.kept {
            self.flash(words);
        }
    }

    /// Respread or turn the lane under the cursor, and say what happened in
    /// the lane's own name — the hits knob, the rot knob and `<`/`>` all come
    /// through here, so they cannot word the same change two ways.
    pub(crate) fn shape_lane(&mut self, op: SeqOp) {
        let Some(track) = self.nav.current_track() else { return };
        let Some(state) = track.sequencer.as_deref() else { return };
        let name = crate::ui::lane_label(state, track.drum_kit(), state.lane_cursor());
        let steps = state.pattern().step_count();
        let hits = phosphor_app::sequencer::euclid::hit_count(state.lane(), steps);
        // At the ends there is nothing to do, and saying why beats a knob
        // that silently stops: nothing is sent, so nothing lands on undo.
        let refusal = match op {
            SeqOp::Euclid { hits: wanted } if usize::from(wanted) == hits && hits == steps => {
                Some(format!("{steps} hits is every step"))
            }
            SeqOp::Euclid { hits: 0 } if hits == 0 => {
                Some(format!("{name} has no hits \u{00b7} l adds one"))
            }
            SeqOp::RotateLane(_) if hits == 0 => {
                Some(format!("nothing on {name} to turn \u{00b7} n writes a step"))
            }
            SeqOp::RotateLane(_)
                if !phosphor_app::sequencer::euclid::rotation_changes_anything(state.lane(), steps) =>
            {
                Some(format!("every step of {name} is the same \u{00b7} nothing to turn"))
            }
            _ => None,
        };
        if let Some(words) = refusal {
            self.flash(words);
            return;
        }
        self.sequencer_op(op);
        // A frozen track was asked about instead; the question is the answer.
        if self.nav.confirm_modal.open {
            return;
        }
        let message = match op {
            SeqOp::Euclid { hits } => {
                format!("{name} \u{00b7} {hits} hits over {steps} \u{00b7} u undoes")
            }
            SeqOp::RotateLane(by) => {
                let to = i32::from(by).rem_euclid(steps as i32) + 1;
                format!("{name} rotated \u{00b7} step 1 is now step {to}")
            }
            _ => return,
        };
        self.flash(message);
    }

    /// One row down the screen.
    fn sequencer_down(&mut self) {
        if self.nav.clip_view.sequencer.band != SeqBand::Grid {
            self.nav.clip_view.sequencer.move_band(1);
            return;
        }
        let lane = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .map_or(0, SequencerState::lane_cursor);
        if lane + 1 < LANES {
            self.sequencer_op(SeqOp::MoveLane(1));
        } else {
            self.nav.clip_view.sequencer.move_band(1);
        }
    }

    /// One row up the screen.
    fn sequencer_up(&mut self) {
        let band = self.nav.clip_view.sequencer.band;
        if band == SeqBand::Grid {
            self.sequencer_op(SeqOp::MoveLane(-1));
            return;
        }
        self.nav.clip_view.sequencer.move_band(-1);
        // Coming back into the grid lands on the row it was left from, which
        // is the bottom one — the same square the cursor walked off.
        if band == SeqBand::Step {
            self.sequencer_op(SeqOp::SelectLane(LANES as u8 - 1));
        }
    }

    /// The keys whose meaning depends on which band has the cursor. Answers
    /// whether the key was one of them.
    fn sequencer_band_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let band = self.nav.clip_view.sequencer.band;
        let arrow_left = matches!(key.code, KeyCode::Char('h') | KeyCode::Left);
        let arrow_right = matches!(key.code, KeyCode::Char('l') | KeyCode::Right);
        let delta: i8 = if arrow_left { -1 } else { 1 };

        // j/k walks *down the screen*. In the grid of a kit that means the
        // lanes, because the lanes are the rows: a hand reaching down from
        // the kick expects the snare, not a panel. Walking off the last lane
        // carries on into the panels below, and walking back up off the step
        // panel lands on the last lane again, so the whole view is one
        // continuous column of things to stand on.
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.sequencer_down();
                return true;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.sequencer_up();
                return true;
            }
            _ => {}
        }

        if !arrow_left && !arrow_right {
            return self.sequencer_enter_key(key);
        }

        match band {
            SeqBand::Grid => self.sequencer_op(SeqOp::MoveStep(delta)),
            SeqBand::Step | SeqBand::Pattern => {
                let count = self
                    .nav
                    .current_track()
                    .and_then(|t| t.sequencer.as_deref())
                    .map_or(0, |state| knobs_of(state, band).len());
                self.nav.clip_view.sequencer.move_knob(i32::from(delta), count);
            }
            // The slot cursor *is* the selected slot: moving it swaps what
            // the grid above is showing, which is the only way to compare two
            // patterns without a second cursor to keep track of.
            SeqBand::Slots => {
                let selected = self
                    .nav
                    .current_track()
                    .and_then(|t| t.sequencer.as_deref())
                    .map_or(0, SequencerState::selected_slot);
                let next = (i32::from(selected) + i32::from(delta)).clamp(0, SLOTS as i32 - 1);
                self.sequencer_op(SeqOp::SelectSlot(next as u8));
            }
        }
        true
    }

    /// Enter, Esc and the digits: one meaning per band.
    fn sequencer_enter_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        let band = self.nav.clip_view.sequencer.band;
        match key.code {
            KeyCode::Enter => {
                match band {
                    // Enter opens what is under the cursor, which is what it
                    // does everywhere else in this application: on a track,
                    // on a fader, on a knob, in a menu. It used to write a
                    // hit — a second `n` — and in doing so it took away the
                    // only key a player would think to press to find out
                    // what a step is set to. `n` writes; Enter looks inside.
                    SeqBand::Grid => {
                        self.nav.clip_view.sequencer.focus_band(SeqBand::Step);
                        self.status_message = Some((
                            "step panel: h/l picks a control, enter holds it, esc goes back"
                                .into(),
                            std::time::Instant::now(),
                        ));
                    }
                    SeqBand::Step | SeqBand::Pattern => {
                        let count = self
                            .nav
                            .current_track()
                            .and_then(|t| t.sequencer.as_deref())
                            .map_or(0, |state| knobs_of(state, band).len());
                        if count > 0 {
                            self.nav.clip_view.sequencer.locked = true;
                            self.status_message = Some((
                                "knob held: h/l adjust, H/L strides, esc releases".into(),
                                std::time::Instant::now(),
                            ));
                        }
                    }
                    SeqBand::Slots => self.queue_selected_slot(),
                }
                true
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                if band == SeqBand::Grid {
                    self.nav.escape();
                } else {
                    self.nav.clip_view.sequencer.focus_band(SeqBand::Grid);
                }
                true
            }
            KeyCode::Char(ch @ '0'..='9') => {
                self.sequencer_digit(ch);
                true
            }
            _ => false,
        }
    }

    /// A digit types towards a step number in the grid and a slot number in
    /// the pattern strip — the number that is on the screen in front of it in
    /// each case.
    fn sequencer_digit(&mut self, ch: char) {
        let band = self.nav.clip_view.sequencer.band;
        let Some(state) = self.nav.current_track().and_then(|t| t.sequencer.as_deref()) else {
            return;
        };
        let max = match band {
            SeqBand::Slots => SLOTS,
            _ => state.pattern().step_count(),
        };
        let Some(number) = self.nav.clip_view.sequencer.type_digit(ch, max) else { return };
        match band {
            SeqBand::Slots => self.sequencer_op(SeqOp::SelectSlot(number as u8 - 1)),
            _ => self.sequencer_op(SeqOp::SelectStep(number as u8 - 1)),
        }
    }

    /// Queue the slot being looked at, or take back the queue when it is
    /// already the one queued — one key, both directions.
    fn queue_selected_slot(&mut self) {
        let Some(state) = self.nav.current_track().and_then(|t| t.sequencer.as_deref()) else {
            return;
        };
        let selected = state.selected_slot();
        if state.queued_slot() == Some(selected) {
            self.sequencer_op(SeqOp::ClearQueue);
            self.status_message =
                Some(("queue cleared".into(), std::time::Instant::now()));
            return;
        }
        if state.is_chained() {
            self.status_message = Some((
                "a chain is running — C clears it".into(),
                std::time::Instant::now(),
            ));
            return;
        }
        if state.live_slot() == selected {
            return;
        }
        self.sequencer_op(SeqOp::QueueSlot(selected));
    }

    /// The keys that mean the same thing in every band.
    fn sequencer_view_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Char('[') => self.sequencer_op(SeqOp::MoveLane(-1)),
            KeyCode::Char(']') => self.sequencer_op(SeqOp::MoveLane(1)),
            KeyCode::Char('n') => self.sequencer_op(SeqOp::ToggleStep),
            KeyCode::Char('a') => self.sequencer_op(SeqOp::ToggleAccent),
            KeyCode::Char('x') => self.sequencer_op(SeqOp::ClearStep),
            KeyCode::Char('m') => self.sequencer_op(SeqOp::ToggleLaneMute),
            KeyCode::Char('s') => self.sequencer_op(SeqOp::ToggleLaneSolo),
            KeyCode::Char('t') => self.toggle_pattern_playback(),
            KeyCode::Char('r') => self.toggle_step_record(),
            KeyCode::Char('b') => self.bounce_pattern(),
            KeyCode::Char('_') => self.sequencer_tie(),
            KeyCode::Char('.') => self.sequencer_op(SeqOp::RecordRest),
            KeyCode::Char('c') => self.chain_selected_slot(),
            KeyCode::Char('C') => {
                self.sequencer_op(SeqOp::ClearChain);
                self.status_message = Some(("chain cleared".into(), std::time::Instant::now()));
            }
            KeyCode::Char('y') => self.sequencer_yank(),
            KeyCode::Char('p') => self.sequencer_paste(),
            KeyCode::Char('X') => self.clear_pattern(),
            KeyCode::Char('%') => self.sequencer_chance(),
            // Trig shift, as on an Elektron: the whole row slides a step,
            // wrapping, whatever band the cursor is standing in.
            KeyCode::Char('<') => self.shape_lane(SeqOp::RotateLane(-1)),
            KeyCode::Char('>') => self.shape_lane(SeqOp::RotateLane(1)),
            _ => {}
        }
    }

    /// `%`: the step under the cursor one rung down the chance ladder, as
    /// on the piano roll.
    fn sequencer_chance(&mut self) {
        if self.refuse_empty_step() {
            return;
        }
        self.sequencer_op(SeqOp::StepChanceDown);
        let chance = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .map_or(phosphor_core::chance::ALWAYS, |s| s.step().chance);
        self.flash(phosphor_app::chance::words(chance));
    }

    /// A step's chance needs a step: on an empty one, say how to write it
    /// and answer that the key was refused.
    fn refuse_empty_step(&mut self) -> bool {
        let empty = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .is_none_or(|s| !s.step().on);
        if empty {
            self.flash("no step here \u{00b7} n writes one");
        }
        empty
    }

    /// Whether the pattern on this track is generating notes.
    fn toggle_pattern_playback(&mut self) {
        // With the transport stopped, `t` means GO — full stop. Patterns run
        // from birth, so a toggle here would MUTE a fresh pattern: the first
        // real play-through pressed t on a brand-new beat and silenced it
        // while the coaching line was still saying "t — play". A drum
        // machine's start button never needs the machine explained to it.
        // While the transport rolls, `t` is the pattern's mute — stopping the
        // pattern leaves the transport alone, other tracks may be playing.
        //
        // A start like any other — with the record switch armed it counts
        // in — and, like any transport key, a press during the countdown
        // calls it off.
        if self.cancel_count_in() {
            return;
        }
        if !self.engine.transport.is_playing() {
            self.sequencer_op(SeqOp::SetPlaying(true));
            self.sync_loop_to_transport();
            if !self.roll_from_stopped(super::transport::Roll::Play, Some("")) {
                self.status_message = Some((
                    "pattern running · transport started".to_string(),
                    std::time::Instant::now(),
                ));
            }
            return;
        }
        self.sequencer_op(SeqOp::TogglePlaying);
        let running = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .is_some_and(SequencerState::is_playing);
        self.status_message = Some((
            if running { "pattern running".to_string() } else { "pattern muted — t unmutes".to_string() },
            std::time::Instant::now(),
        ));
    }

    /// Arm step record, so that playing writes into the pattern.
    fn toggle_step_record(&mut self) {
        let armed = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .is_some_and(SequencerState::is_step_recording);
        self.sequencer_op(SeqOp::ArmStepRecord(!armed));
        self.held_notes.clear();
        self.recorded_notes.clear();
        self.status_message = Some((
            if armed {
                "step record off".to_string()
            } else {
                "step record: play to write, . rests, _ ties".to_string()
            },
            std::time::Instant::now(),
        ));
    }

    /// The tie key: while recording it ties the step just written, and
    /// otherwise it holds the step under the cursor into the next one. One
    /// key, because it is one idea.
    fn sequencer_tie(&mut self) {
        let recording = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .is_some_and(SequencerState::is_step_recording);
        self.sequencer_op(if recording { SeqOp::RecordTie } else { SeqOp::ToggleTie });
    }

    /// Add the slot being looked at to the chain — or, when it is already the
    /// last entry, ask for it one more time. Pressing `c` four times on A is
    /// `A×4`, which is how a chain gets written.
    fn chain_selected_slot(&mut self) {
        let Some(state) = self.nav.current_track().and_then(|t| t.sequencer.as_deref()) else {
            return;
        };
        let slot = state.selected_slot();
        let chain = state.chain();
        let op = match chain.last() {
            Some(entry) if entry.slot == slot && entry.repeats < 64 => SeqOp::SetChainRepeats {
                index: chain.len() as u8 - 1,
                repeats: entry.repeats + 1,
            },
            _ => SeqOp::PushChainEntry { slot, repeats: 1 },
        };
        self.sequencer_op(op);
    }

    /// `y`, by where the cursor stands. On the grid it takes the one step
    /// under it — chord, voicing, gate, accent, all of it. Anywhere else it
    /// takes the whole pattern, as a block, so `p` can land it on another
    /// slot or another track entirely.
    pub(crate) fn sequencer_yank(&mut self) {
        let band = self.nav.clip_view.sequencer.band;
        let Some(state) = self.nav.current_track().and_then(|t| t.sequencer.as_deref()) else {
            return;
        };
        // The step panel is *about* the step under the cursor, so y there
        // takes the step exactly as it does on the grid — a player who has
        // just dressed a chord in the panel is looking at the thing they
        // mean to take.
        if matches!(band, crate::state::SeqBand::Grid | crate::state::SeqBand::Step) {
            let step = *state.step();
            if !step.on {
                self.flash("nothing on this step");
                return;
            }
            self.seq_step_clip = Some(step);
            self.flash("step yanked \u{00b7} p drops it on the cursor");
            self.copied(Cut::Key('x'));
        } else {
            let slot = state.selected_slot();
            self.seq_pattern_clip = Some(Box::new(state.block(slot as usize)));
            self.flash(format!(
                "pattern {} yanked \u{00b7} p pastes it, any track",
                (b'A' + slot) as char
            ));
            self.copied(Cut::Key('X'));
        }
    }

    /// `p`, by where the cursor stands: a yanked step onto the grid
    /// position, or a yanked pattern into the selected slot — of whichever
    /// track's sequencer the cursor is on.
    pub(crate) fn sequencer_paste(&mut self) {
        let band = self.nav.clip_view.sequencer.band;
        if matches!(band, crate::state::SeqBand::Grid | crate::state::SeqBand::Step) {
            let Some(step) = self.seq_step_clip else {
                self.flash("nothing yanked \u{00b7} y on a step first");
                return;
            };
            self.sequencer_op(SeqOp::PasteStep(step));
            self.flash("step pasted");
            return;
        }
        let Some(block) = self.seq_pattern_clip.clone() else {
            self.flash("nothing yanked \u{00b7} y on the instrument row first");
            return;
        };
        let track_idx = self.nav.track_cursor;
        let before = self.nav.undo_checkpoint(
            crate::state::undo::UndoScope::Sequencer { track_idx },
        );
        let syncs = self.nav.paste_sequencer_pattern(track_idx, &block);
        if syncs.is_empty() {
            self.flash("no sequencer here to paste into");
            return;
        }
        for sync in syncs {
            let _ = self.engine.shared.mixer_command_tx.send(sync.command());
        }
        self.nav.commit_undo(before, "paste pattern");
        let slot = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .map_or('A', |s| (b'A' + s.selected_slot()) as char);
        self.flash(format!("pattern pasted \u{2192} {slot}"));
    }

    fn clear_pattern(&mut self) {
        let letter = self
            .nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .map_or('A', |s| (b'A' + s.selected_slot()) as char);
        self.sequencer_op(SeqOp::ClearPattern);
        self.status_message =
            Some((format!("pattern {letter} cleared"), std::time::Instant::now()));
    }
}
