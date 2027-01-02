//! Step record: what is played goes into the pattern.
//!
//! # Where the notes come from
//!
//! MIDI reaches the audio thread through a lock-free ring that has exactly
//! one consumer, so the UI cannot read it — it would be taking notes out of
//! the instrument's mouth. What it gets instead is a tap: the same `midir`
//! callback that fills the ring also drops note-ons and note-offs into a
//! channel that this drains once a frame. The audio path is untouched, and a
//! frame of latency does not matter for something written into a step rather
//! than played.
//!
//! # One gesture, one step
//!
//! Notes accumulate while any key is down and are written when the last one
//! comes back up. That is what makes chords work without a timer: hold three
//! keys, get a chord in one step; play one note, get one note. The step is
//! written once per gesture and the cursor moves on once, so a four-finger
//! chord does not walk four steps forward.

use super::*;

use phosphor_app::sequencer::ops::{HeldNotes, SeqOp};
use phosphor_app::sequencer::SequencerState;
use phosphor_midi::MidiMessageType;

impl App {
    /// Take everything the MIDI tap has seen since the last frame; answers
    /// whether anything came, which the screen answers as it does a key.
    pub(crate) fn poll_step_record(&mut self) -> bool {
        let Some(rx) = self.midi_ui_rx.as_ref() else { return false };
        let taps: Vec<phosphor_app::surface::pads::Tap> = rx.try_iter().collect();
        let heard = !taps.is_empty();
        for tap in taps {
            self.handle_tap(tap);
        }
        heard
    }

    /// One message off the wire: a deck control, or a performance.
    pub(crate) fn handle_tap(&mut self, tap: phosphor_app::surface::pads::Tap) {
        // A learned knob or the Deck is a hand on a knob: what it turns may
        // be recorded, at the moment the message arrived.
        let stamp = tap.message.received_micros.unwrap_or_else(phosphor_midi::clock::now_micros);
        self.open_input(stamp);
        self.route_tap(tap);
        self.close_input();
    }

    /// [`Self::handle_tap`]'s message, routed.
    fn route_tap(&mut self, tap: phosphor_app::surface::pads::Tap) {
        // The Phosphor Deck's controls come from its own port and are the
        // deck's, never a performance.
        if tap.deck && self.handle_deck_message(tap.message.message_type) {
            return;
        }
        // A controller's learned knob or pad, or the answer to a learn that
        // is waiting for one: the app's to act on, and not a note to record
        // or practise. See `midi_learn`.
        if self.handle_learn_tap(tap) {
            return;
        }
        if self.handle_tap_event(tap.message.message_type, tap.message.received_micros) {
            self.capture_played(&tap.message);
        }
    }

    /// One message from the tap, routed.
    ///
    /// Separate from the drain above so that a test can play a controller
    /// without one: the modes that intercept the stream — the practice
    /// room, the progression editor's learn, the sampler's source mode —
    /// are decided here, and a test that reached past them would be
    /// checking a route nobody uses.
    ///
    /// Answers whether the message was a performance — heard by the
    /// instrument and taken by no mode — which is what Space+K may keep.
    pub(crate) fn handle_tap_event(&mut self, event: MidiMessageType, stamp: Option<u64>) -> bool {
        // Which keys are down, whatever takes the note below: the piano
        // roll lights them under the fingers.
        match event {
            MidiMessageType::NoteOn { note, velocity, .. } => self.nav.live_keys.set(note, velocity > 0),
            MidiMessageType::NoteOff { note, .. } => self.nav.live_keys.set(note, false),
            _ => {}
        }
        // The practice room hears everything while it is running: the
        // judge needs the arrival stamp, and a drilled note should not
        // also step-record.
        if self.nav.practice.open && self.nav.practice.run.is_some() {
            match event {
                MidiMessageType::NoteOn { note, velocity: 0, .. }
                | MidiMessageType::NoteOff { note, .. } => self.nav.practice.note_off(note),
                MidiMessageType::NoteOn { note, .. } => {
                    let at = stamp.unwrap_or_else(phosphor_midi::clock::now_micros);
                    self.nav.practice.note_on(note, at);
                }
                _ => {}
            }
            return false;
        }
        // The sampler's source mode takes it too, and for the same reason
        // twice over: the keys are a performance being recorded into a pad,
        // so they must not also step-record, and they must not walk the pad
        // cursor out from under the take that is landing on it.
        if self.nav.sampler_source.is_some() {
            let at = stamp.unwrap_or_else(phosphor_midi::clock::now_micros);
            match event {
                MidiMessageType::NoteOn { note, velocity: 0, .. }
                | MidiMessageType::NoteOff { note, .. } => {
                    self.sampler_source_note(note, 0, false, at);
                }
                MidiMessageType::NoteOn { note, velocity, .. } => {
                    self.sampler_source_note(note, velocity, true, at);
                }
                _ => {}
            }
            return false;
        }
        // Root-learn takes it next: with `R` armed, the next key played is
        // an answer to a question the zone asked, so it must not also walk
        // the pad cursor off that zone or step-record. One key spends the
        // arming, and the note still sounds — the tap is a copy of a stream
        // the instrument already has.
        // Tune learning a scale takes each key as a note of it, and the
        // note still sounds.
        if self.nav.tune_learn.is_some() {
            if let MidiMessageType::NoteOn { note, velocity, .. } = event {
                if velocity > 0 {
                    self.tune_learn_hears(note);
                }
            }
            return false;
        }
        if self.sampler_root_learn_armed() {
            if let MidiMessageType::NoteOn { note, velocity, .. } = event {
                if velocity > 0 {
                    self.learn_zone_root(note);
                }
            }
            return false;
        }
        // A program change, and a bank select before it, pick the selected
        // Dream Synth's patch: the controller's, not a note to record.
        match event {
            MidiMessageType::ProgramChange { program, .. } if self.dream_program_change(program) => return false,
            MidiMessageType::ControlChange { controller: 0, value, .. } if self.dream_bank_select(value) => return false,
            _ => {}
        }
        // A Dream layer learning its zone, its velocities or where it
        // lands takes it the same way: answers, and they still sound.
        if self.nav.dream.learn.is_some() {
            if let MidiMessageType::NoteOn { note, velocity, .. } = event {
                if velocity > 0 {
                    self.dream_learn_note(note, velocity);
                }
            }
            return false;
        }
        // The Tonnetz learning a pad grid takes it the same way: the two
        // pads asked for are answers, and still sound.
        if self.pad_learn_armed() {
            if let MidiMessageType::NoteOn { note, velocity, .. } = event {
                if velocity > 0 {
                    self.learn_pad(note);
                }
            }
            return false;
        }
        // The ruler's chord row takes it while it listens for a chord: a
        // chord played to be named should not also step-record.
        if self.nav.ruler.learn.is_some() {
            match event {
                MidiMessageType::NoteOn { note, velocity: 0, .. }
                | MidiMessageType::NoteOff { note, .. } => self.chord_learn_note(note, false),
                MidiMessageType::NoteOn { note, .. } => self.chord_learn_note(note, true),
                _ => {}
            }
            return false;
        }
        // The progression editor's learn mode takes the stream while it
        // is listening — a chord played to be captured should not also
        // step-record.
        if self.nav.prog_editor.open && self.nav.prog_editor.learn_armed {
            match event {
                MidiMessageType::NoteOn { note, velocity: 0, .. }
                | MidiMessageType::NoteOff { note, .. } => {
                    if self.nav.prog_editor.learn_note_off(note) {
                        self.flash("learned \u{00b7} the row is your chord");
                    }
                }
                MidiMessageType::NoteOn { note, .. } => {
                    self.nav.prog_editor.learn_note_on(note);
                }
                _ => {}
            }
            return false;
        }
        match event {
            // A note-on with no velocity is a note-off; every controller
            // that runs notes together sends them that way.
            MidiMessageType::NoteOn { note, velocity: 0, .. }
            | MidiMessageType::NoteOff { note, .. } => self.step_record_note_off(note),
            MidiMessageType::NoteOn { note, .. } => {
                // The sampler's pad cursor follows the keys — an
                // observation, not a capture: the note still plays
                // and still records.
                self.sampler_follow_note(note);
                self.observe_note_for_recording_undo();
                self.step_record_note_on(note);
            }
            _ => {}
        }
        // Played to the instrument and to nothing else: Space+K may keep
        // it — unless the practice room is open, whose drills are not
        // music the song asked for.
        !self.nav.practice.open
    }

    /// One more note the recorder may be holding — see
    /// [`App::live_take_notes`]. The tap sees the same stream the recorder
    /// does, so counting here is how undo knows an in-flight pass exists
    /// without asking the audio thread.
    pub(crate) fn observe_note_for_recording_undo(&mut self) {
        if self.recorder_takes_notes() {
            self.live_take_notes += 1;
        }
    }

    /// Whether what is played now goes into a take: recording, rolling, and
    /// a track armed to take it. A scan of the tracks per message — a few
    /// dozen rows, on the UI thread.
    pub(crate) fn recorder_takes_notes(&self) -> bool {
        let transport = &self.engine.transport;
        transport.is_recording()
            && transport.is_playing()
            && self.nav.tracks.iter().any(|t| t.armed && t.is_live())
    }

    /// Whether the track under the cursor is waiting to be played into.
    fn step_record_armed(&self) -> bool {
        self.nav
            .current_track()
            .and_then(|t| t.sequencer.as_deref())
            .is_some_and(SequencerState::is_step_recording)
    }

    pub(crate) fn step_record_note_on(&mut self, note: u8) {
        if !self.step_record_armed() {
            return;
        }
        if !self.held_notes.contains(&note) {
            self.held_notes.push(note);
        }
        if !self.recorded_notes.contains(&note) {
            self.recorded_notes.push(note);
        }
    }

    pub(crate) fn step_record_note_off(&mut self, note: u8) {
        self.held_notes.retain(|&held| held != note);
        if !self.held_notes.is_empty() || self.recorded_notes.is_empty() {
            return;
        }
        if !self.step_record_armed() {
            self.recorded_notes.clear();
            return;
        }
        let played = std::mem::take(&mut self.recorded_notes);
        self.sequencer_op(SeqOp::RecordNotes(HeldNotes::new(&played)));
    }
}
