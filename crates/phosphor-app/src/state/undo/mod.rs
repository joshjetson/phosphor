//! Undo/redo — every change is a step holding the state it replaced.
//!
//! A step stores the touched slice of the project twice: as it was before
//! the change and as it was after. Undo puts `before` back, redo puts
//! `after` back, and the code that applies a slice cannot tell which
//! direction it is working in. That symmetry is the whole design: a change
//! that can be undone can always be redone, and a new kind of change is
//! mapped by capturing its slice — never by writing its inverse by hand,
//! which is how three kinds of redo quietly went missing from the first
//! version of this file.
//!
//! Mapping a mutation is two lines around it:
//!
//! ```ignore
//! let before = nav.undo_checkpoint(UndoScope::TrackClips { track_idx });
//! /* ...mutate clips however you like... */
//! nav.commit_undo(before, "move note");
//! ```
//!
//! `commit_undo` captures the same scope again as `after`, drops the step
//! when nothing actually changed — so a gesture that hit a wall does not
//! eat a press of `u` — and pushes it. Steps the recorder commits go
//! through [`NavState::commit_undo_take`] instead, which marks them as
//! takes: the ones undo may peel while the transport is still recording.


mod slice;
mod stack;
#[cfg(test)]
pub(crate) mod tests;

pub use slice::{StateSlice, UndoScope};
pub use stack::UndoStack;

use crate::state::NavState;

/// Names the continuous control a step came from, so that a sweep — forty
/// presses of `l` on one knob — folds into one step instead of forty.
///
/// The grain is the *panel or control group*, not the single parameter, on
/// purpose: some single gestures write two parameters at once (switching a
/// compressor off auto-makeup seeds the manual makeup from it), and two
/// steps for one keypress means undo lands on a state the player never saw.
/// The cost is that two different knobs on the same slot touched within the
/// window merge too, which reads as "undo my last burst of tweaking".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoGesture {
    /// One effect slot's controls.
    FxSlot { track_idx: usize, slot: usize },
    /// One MIDI-effect slot's controls.
    MidiFxSlot { track_idx: usize, slot: usize },
    /// An instrument panel's controls.
    SynthPanel { track_idx: usize },
    /// One row of an external synth's panel: walking its program up to
    /// the one wanted is one step, and then its latency is another.
    External { track_idx: usize, row: usize },
    /// One cell of a Dream patch's layer table: walking a zone's edge to
    /// the key wanted is one step, and then its level is another.
    Dream { track_idx: usize, layer: usize, field: u8 },
    /// A strip's fader.
    Fader { track_idx: usize },
    /// A strip's pan or one of its sends.
    Routing { track_idx: usize },
    /// One of a strip's channel EQ knobs: a ride of HIGH is one step, and
    /// HIGH then LOW are two decisions.
    Eq { track_idx: usize, knob: super::channel_eq::EqKnob },
    /// A sequencer's grid and knobs.
    Sequencer { track_idx: usize },
    /// One sequencer row's hits, or its rotation. Narrower than the rest of
    /// the sequencer on purpose: spreading the hits and then turning the
    /// row are two decisions, and so are the same turn on two rows.
    SeqLaneShape { track_idx: usize, lane: usize, rotate: bool },
    /// A pad's controls, and the controls of the layers on it. The whole
    /// panel is one gesture, the way an effect slot's is: a player nudging
    /// the decay and then the level has made one adjustment to one pad, and
    /// one `u` should put both back.
    SamplerPad { track_idx: usize, pad: usize },
    /// A zone's brace. Anchored on the edge that is *not* moving, so a run
    /// of presses on one edge folds into one step and a run on the other
    /// one does not join it — two edges are two decisions.
    SamplerZone { track_idx: usize, anchor: usize },
    /// The knob that walks a sequencer's child instrument list. Its own
    /// gesture, so a flick through five instruments is one step back to
    /// the one the player left — and never folds into a pattern sweep.
    ChildSwap { track_idx: usize },
    /// Drawing on an automation lane — a whole sweep across columns folds
    /// into one step, so one `u` lifts the curve back to where it began.
    Automation { track_idx: usize },
    /// Riding note velocities in the editor — held presses fold, so one
    /// `u` puts the dynamics back where the ride began.
    Velocity { track_idx: usize },
    /// Stepping notes' chance in the editor — a run of `%` presses down
    /// the ladder is one step back to where it began.
    Chance { track_idx: usize },
    /// The transport's tempo.
    Tempo,
    /// The loop brace.
    LoopRange,
    /// One audio clip's gain.
    ClipGain { track_idx: usize, clip_idx: usize },
    /// One audio clip's own tempo, nudged.
    ClipTempo { track_idx: usize, clip_idx: usize },
    /// The take editor's notes moved by held keys: a run of `k` on the
    /// notes picked, from the first of them, is one step back.
    PitchNotes { track_idx: usize, clip_idx: usize, first: usize },
    /// One LFO's settings, turned on its panel.
    Lfo { track_idx: usize, slot: usize },
    /// A point on a track's automation lane raised, lowered, bent or moved
    /// by held keys: a ride of j is one step back to where it began. By the
    /// tick the ride started on, so the next point drawn is a step of its
    /// own.
    Lane { track_idx: usize, tick: i64 },
    /// One effect slot's controls on a playground circle, by the circle's
    /// id — the track's `FxSlot`, for a loop's own chain.
    LoopFx { circle: u16, slot: usize },
}

/// How long a gesture stays open: a commit with the same gesture inside
/// this window folds into the step before it.
const GESTURE_WINDOW: std::time::Duration = std::time::Duration::from_millis(500);

/// One undoable change.
#[derive(Debug, Clone)]
pub struct UndoStep {
    pub before: StateSlice,
    pub after: StateSlice,
    /// What the status bar calls this change — "draw note", "delete clip",
    /// "take". Named at the call site, printed by undo and redo alike.
    pub label: &'static str,
    /// True when the recorder committed this step. While the transport is
    /// recording, `u` peels takes and only takes — it must not reach past
    /// the recording and eat an edit made before it.
    pub is_take: bool,
    /// The continuous control this step came from, for steps that are part
    /// of a sweep. `None` for discrete edits, which never fold into
    /// anything — and for a step undo or redo has passed over, whose sweep
    /// is over: see [`UndoStack::pop_undo`].
    gesture: Option<UndoGesture>,
    /// When the step was made, or last moved by the sweep folding into it:
    /// the gesture window's clock, and the age the undo history shows.
    pub at: std::time::Instant,
    /// Which state of the song this step leaves it in, unique for the life
    /// of the stack — see [`UndoStack::is_changed`]. Given by the stack.
    id: u64,
    /// The automation lanes the step's turn of a knob took off their
    /// lanes, by track id and lane index: an undo plays them again, a redo
    /// overrides them again — what was heard either side of the turn.
    pub turned: Vec<(usize, usize)>,
}

impl NavState {
    /// Capture `scope` before mutating it. Pair with [`Self::commit_undo`].
    ///
    /// A scope that holds lanes closes the knob moves being recorded on the
    /// tracks it covers into a step of their own first, while those lanes
    /// are still as the recording left them: the edit then lands on
    /// finished lanes, and nothing the recording lays down afterwards can
    /// be laid over it. Writes on other tracks — a latch held to stop —
    /// carry on.
    #[must_use]
    pub fn undo_checkpoint(&mut self, scope: UndoScope) -> StateSlice {
        if scope.holds_lanes() && self.automation.record.writing() {
            let ids = match scope {
                UndoScope::TrackFx { track_idx } | UndoScope::TrackAutomation { track_idx } | UndoScope::Track { track_idx } => {
                    Some(self.tracks.get(track_idx).and_then(|t| t.mixer_id).into_iter().collect::<Vec<_>>())
                }
                // A section's move carries every track's lanes.
                _ => None,
            };
            match ids {
                Some(ids) => self.end_writes_on(&ids),
                None => {
                    self.end_run(true);
                }
            }
        }
        StateSlice::capture(self, scope)
    }

    /// [`Self::undo_checkpoint`] for a turn of a knob, which a recording
    /// writes into its lane rather than being closed by it: an effect's
    /// knob, whose slice holds the lanes that move with the effect.
    #[must_use]
    pub fn undo_checkpoint_turn(&self, scope: UndoScope) -> StateSlice {
        StateSlice::capture(self, scope)
    }

    /// Push the step for a mutation that already happened. A no-op when the
    /// scope holds exactly what the checkpoint saw.
    pub fn commit_undo(&mut self, before: StateSlice, label: &'static str) {
        self.commit_step(before, label, false);
    }

    /// [`Self::commit_undo`], marked as a recorded take.
    pub fn commit_undo_take(&mut self, before: StateSlice) {
        self.commit_step(before, "take", true);
    }

    fn commit_step(&mut self, mut before: StateSlice, label: &'static str, is_take: bool) {
        // A turn of an automated knob lands before the step is taken, so
        // the step holds what is heard (see `NavState::land_turns`).
        let turned = self.land_turns();
        let after = StateSlice::capture(self, before.scope());
        let recorded = self.automation.record.take_written_tracks();
        keep_recording_out(&mut before, &after, &recorded);
        if before.same_as(&after) {
            return;
        }
        let mut step = UndoStep::new(before, after, label, is_take, None);
        step.turned = turned;
        // A recording carries on past it: a step whose slice held lanes
        // closed the writes it covers at its checkpoint, and any other
        // never touches what the recording writes.
        self.undo_stack.push(step);
    }

    /// An undo or a redo about to be applied, `u` scrapping a run, or a
    /// step built by hand going on the stack, while knob moves are being
    /// recorded: what the run wrote so far becomes its step first, and a
    /// fresh run carries on — so two steps never cover one change. Answers
    /// whether a step was made.
    pub fn close_record_run(&mut self) -> bool {
        self.automation.record.writing() && self.end_run(true)
    }

    /// The recording's own step, pushed without closing the recording.
    pub(crate) fn push_recorded_step(&mut self, before: StateSlice, after: StateSlice) {
        self.undo_stack.push(UndoStep::new(before, after, "record automation", false, None));
    }

    /// [`Self::commit_undo`] for a continuous control: successive commits
    /// with the same gesture inside [`GESTURE_WINDOW`] fold into one step,
    /// so a sweep is one press of `u`, not one per tick of the knob.
    ///
    /// The fold keeps the first commit's `before` — the state the sweep
    /// started from — and takes the newest `after`. A sweep that comes all
    /// the way back to where it began dissolves: the step is dropped rather
    /// than left as a change that changes nothing.
    pub fn commit_undo_coalesced(
        &mut self,
        mut before: StateSlice,
        label: &'static str,
        gesture: UndoGesture,
    ) {
        let turned = self.land_turns();
        let after = StateSlice::capture(self, before.scope());
        let recorded = self.automation.record.take_written_tracks();
        keep_recording_out(&mut before, &after, &recorded);
        if before.same_as(&after) {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(top) = self.undo_stack.top_mut() {
            if let Some(key) = top.gesture {
                // The scope check is belt and braces: gesture keys carry
                // their scope in practice, but a fold across two different
                // slices would weld half of one change onto half of another.
                if key == gesture
                    && now.duration_since(top.at) <= GESTURE_WINDOW
                    && top.before.scope() == before.scope()
                {
                    keep_recording_out(&mut top.before, &after, &recorded);
                    top.after = after;
                    top.at = now;
                    top.turned.extend(turned);
                    if top.before.same_as(&top.after) {
                        self.undo_stack.drop_top();
                    } else {
                        // A different state from the one the step left
                        // before the fold — which a save may have marked.
                        self.undo_stack.renew_top();
                    }
                    return;
                }
            }
        }
        let mut step = UndoStep::new(before, after, label, false, Some(gesture));
        step.turned = turned;
        self.undo_stack.push(step);
    }

    /// A gesture begins — a press of the mouse that a drag may follow.
    /// The newest step is closed to folding, so the gesture never joins a
    /// sweep made before it, and the mark returned is what
    /// [`Self::fold_undo_since`] folds back to.
    #[must_use]
    pub fn begin_undo_gesture(&mut self) -> u64 {
        self.undo_stack.close_top();
        self.undo_stack.newest_id()
    }

    /// A gesture is over — the button came up. Its step is closed to
    /// folding too, so a key pressed straight after is a step of its own
    /// rather than part of the drag.
    pub fn end_undo_gesture(&mut self) {
        self.undo_stack.close_top();
    }

    /// Fold every step made since `mark` into one, so a drag — many
    /// key-sized edits made by one hand — is one press of `u`. The folded
    /// step keeps the first step's `before` and name — what the press did,
    /// "draw note" before the drag that stretched it — and the newest
    /// one's `after`; a drag that came back to where it began leaves
    /// nothing.
    /// Steps of different slices, or a recorded take among them, are left
    /// as they are: a fold across two slices would weld half of one change
    /// onto half of another. Answers the mark to fold back to next: the
    /// same one, or — when the run was broken — the one before the newest
    /// step, so the rest of the gesture still folds into one more step.
    #[must_use]
    pub fn fold_undo_since(&mut self, mark: u64) -> u64 {
        self.undo_stack.fold_since(mark)
    }

    /// The newest step taken back off the history without undoing it, when
    /// it is the step called `label`: for a change that a question asked
    /// straight after grows into a bigger one — a vocoder, then the voice
    /// track for it — whose one step is pushed in its place, so one `u`
    /// takes back both. Answers the step's `before`.
    pub fn reclaim_newest_step(&mut self, label: &'static str) -> Option<StateSlice> {
        if self.undo_stack.done().last()?.label != label {
            return None;
        }
        self.undo_stack.pop_undo().map(|step| step.before)
    }

    /// Whether the newest step's `after` is still what the song holds:
    /// nothing has changed what it covers since, by any road — the test a
    /// gesture worked out afresh from its start (a held clip's run of
    /// keys) passes before taking that step back to redo it. True with no
    /// step.
    #[must_use]
    pub fn newest_step_stands(&self) -> bool {
        self.undo_stack.done().last().is_none_or(|step| self.still_as(&step.after))
    }

    /// Whether the song still holds what `slice` captured.
    fn still_as(&self, slice: &StateSlice) -> bool {
        match slice {
            StateSlice::Group(parts) => parts.iter().all(|s| self.still_as(s)),
            s => s.same_as(&StateSlice::capture(self, s.scope())),
        }
    }

    /// Push a step whose two sides the caller built by hand.
    ///
    /// For changes to a track's *existence*. The checkpoint/commit pair
    /// cannot capture those: after a delete, re-capturing the same index
    /// would photograph whichever track slid into the gap, and the step
    /// would redo into the wrong track. Deleting and creating construct
    /// their `Some`/`None` sides explicitly instead.
    ///
    /// A caller whose slices hold a track's lanes ends that track's
    /// recorded writes before it captures anything
    /// (`NavState::end_writes_on_tracks`), so its before holds a finished
    /// write and the recording's own step comes first.
    pub fn push_undo_step(&mut self, before: StateSlice, after: StateSlice, label: &'static str) {
        self.undo_stack.push(UndoStep::new(before, after, label, false, None));
    }

    /// [`Self::push_undo_step`] for a hand-built step that also turned a
    /// control a lane plays — a bounce muting its source under a mute lane:
    /// the turn lands now and the step keeps the lanes it overrode, so an
    /// undo gives them back their control, as [`Self::commit_undo`] does.
    pub fn push_undo_step_turning(&mut self, before: StateSlice, after: StateSlice, label: &'static str) {
        let turned = self.land_turns();
        let mut step = UndoStep::new(before, after, label, false, None);
        step.turned = turned;
        self.undo_stack.push(step);
    }
}

/// What knob moves being recorded wrote on tracks `recorded` while a step
/// was being taken stays out of it: copied into its `before` from its
/// `after`, so a recorded knob's own turn holds nothing of the lane — the
/// writes are the recording's one step (see `envelope::record`).
fn keep_recording_out(before: &mut StateSlice, after: &StateSlice, recorded: &[usize]) {
    for &track_idx in recorded {
        if let (Some(now), Some(was)) = (after.lanes(track_idx), before.lanes_mut(track_idx)) {
            was.clone_from(now);
        }
    }
}

impl UndoStep {
    /// A step made now. Its id is the stack's to give.
    fn new(
        before: StateSlice,
        after: StateSlice,
        label: &'static str,
        is_take: bool,
        gesture: Option<UndoGesture>,
    ) -> Self {
        Self { before, after, label, is_take, gesture, at: std::time::Instant::now(), id: 0, turned: Vec::new() }
    }
}
