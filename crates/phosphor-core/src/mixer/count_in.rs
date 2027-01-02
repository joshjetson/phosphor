//! The mixer's side of the count-in: the block it runs out in, cut at the
//! downbeat; its click; and the early downbeat a player strikes before it.
//!
//! The transport keeps the count (see [`crate::transport`]); here it is
//! heard and ended. The callback the count runs out in is rendered as two
//! blocks — the last of the count, up to the downbeat, and the first of
//! the take from it — on one reading of the clock and the tempo, so the
//! two parts meet exactly and everything placed in time (the cue, live
//! notes, the capture's anchor) is placed by where its part begins. A block
//! that goes round the loop is cut the same way, at the wrap — see
//! `loop_split`.

use super::*;

/// What the whole callback shares across its parts, read once at its top.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Callback {
    /// Where in the callback's output the part being rendered begins: 0,
    /// or the downbeat's frame for the take's part.
    pub(super) at: usize,
    /// The clock when the callback drained its live MIDI.
    pub(super) micros: u64,
    /// The tempo the count is measured and burned at, in BPM × 100.
    pub(super) centibpm: u32,
    /// When the callback's first frame is heard, in microseconds on the
    /// MIDI clock: what MIDI to hardware is stamped against. See
    /// [`super::midi_out`].
    pub(super) out_micros: f64,
}

impl Callback {
    /// The clock at the start of the part being rendered: what live notes
    /// and the capture's anchor are placed against.
    pub(super) fn clock(&self, sample_rate: u32) -> u64 {
        self.micros + self.at as u64 * 1_000_000 / u64::from(sample_rate.max(1))
    }
}

/// What happens between the two parts of a callback played as two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Between {
    /// The count-in ran out: the transport has rolled by itself.
    Count,
    /// A followed master's downbeat: the transport starts.
    Roll,
    /// The loop's end: the playhead moves to the wrap.
    Wrap,
}

impl Mixer {
    /// Process one buffer cycle.
    ///
    /// The block a count-in runs out in is two: the last of the count, up
    /// to the downbeat, and the first of the take from it — so the take
    /// starts on the frame after the last click and the bar it starts on
    /// is played whole, rather than the countdown overrunning to the
    /// block's end and the playhead skipping the block. Live MIDI goes in
    /// with the count, where it was played; the input is moved up for the
    /// take's part, so an audio take starts on the downbeat too.
    pub fn process(&mut self, output: &mut [f32], midi_messages: &[MidiMessage], transport: &Transport) {
        self.process_at(output, midi_messages, transport, phosphor_midi::clock::now_micros());
    }

    /// [`Mixer::process`] with the clock read given, `micros`: the tests'
    /// way of running blocks at a steady pace faster than real time.
    pub(super) fn process_at(&mut self, output: &mut [f32], midi_messages: &[MidiMessage], transport: &Transport, micros: u64) {
        let frames = output.len() / 2;
        // Heard no sooner than one block on: the device's word when it
        // gives one, and a block when it gives none — the silent clock
        // renders each block as it begins.
        let block = std::time::Duration::from_micros(frames as u64 * 1_000_000 / u64::from(self.sample_rate.max(1)));
        let heard = self.out_clock.block(micros, frames, self.sample_rate) as f64
            + self.heard_in.max(block).as_micros() as f64;
        // A followed clock moves the transport before anything reads it:
        // its Start, Stop and song position, the player's keys answered,
        // and the tempo that keeps the song on the master's beat.
        // A master's downbeat partway through the callback splits it there,
        // as a count-in's last block is split: stopped before, rolling from.
        let roll = if self.follow.on() {
            let block = clock_follow::FollowBlock { now: micros, heard, frames, rate: self.sample_rate, bars: &self.tempo_map };
            self.follow.block(midi_messages, transport, &block)
        } else {
            None
        };
        self.callback = Callback { at: 0, micros, centibpm: transport.tempo_centi(), out_micros: heard };
        let lead = transport
            .count_in_frames_left(self.sample_rate, self.callback.centibpm)
            .map_or(frames, |f| f.min(frames as u64) as usize);
        if let Some(downbeat) = roll {
            self.process_split(output, midi_messages, transport, downbeat, Between::Roll);
        } else if lead < frames {
            self.process_split(output, midi_messages, transport, lead, Between::Count);
        } else if let Some(wrap) = self.loop_wrap_in(transport, frames) {
            // A block that goes round the loop: two, the second from the
            // wrap's frame — see `loop_split`.
            self.process_split(output, midi_messages, transport, wrap, Between::Wrap);
        } else {
            self.process_block(output, midi_messages, transport);
        }
        // The callback's work is done: the worker threads sleep until the
        // next one, rather than spin through the gap. See `crate::parallel`.
        self.workers.rest(frames, self.sample_rate);
    }

    /// A callback as two parts, `lead` frames and the rest: the block a
    /// count-in runs out in; the one a followed master's downbeat falls in,
    /// the transport started between them; or one that goes round the
    /// loop, the playhead moved to the wrap between them.
    fn process_split(&mut self, output: &mut [f32], midi_messages: &[MidiMessage], transport: &Transport, lead: usize, between: Between) {
        let frames = output.len() / 2;
        let interface = self.input.first_part(frames, lead);
        let computer = self.computer.first_part(frames, lead);
        let (counted, rolled) = output.split_at_mut(lead * 2);
        // Live notes go in with the count; on a followed master's downbeat
        // they go in with the roll, so one struck as it comes is in the
        // take, on its downbeat — sounding a part later at most.
        let rolls = between == Between::Roll;
        let (first, second) = if rolls { (&[][..], midi_messages) } else { (midi_messages, &[][..]) };
        self.process_block(counted, first, transport);
        if interface {
            self.input.second_part(frames, lead);
        }
        if computer {
            self.computer.second_part(frames, lead);
        }
        match between {
            Between::Roll => transport.play(),
            Between::Wrap => transport.advance_ahead(lead as u32, self.sample_rate, &self.tempo_map),
            Between::Count => {}
        }
        self.callback.at += lead;
        // A loop shorter than what is left of the block goes round again
        // in it: cut there too. The parts shrink each time, so this goes no
        // deeper than the block holds loops, plus one; nothing allocates.
        match (between, self.loop_wrap_in(transport, frames - lead)) {
            (Between::Wrap, Some(again)) => self.process_split(rolled, second, transport, again, Between::Wrap),
            _ => self.process_block(rolled, second, transport),
        }
        self.callback.at -= lead;
    }

    /// The count's click over the stopped transport, and the count burned
    /// by this block. The count owns the metronome while it runs: no clips
    /// play, nothing records, only the countdown's click sounds. The block
    /// it reaches zero on fires the transport, on the audio thread, which
    /// is what lands the take's first downbeat exactly on the bar rather
    /// than a UI frame late.
    pub(super) fn count_in_click(&mut self, output: &mut [f32], transport: &Transport, tick: i64, ticks_per_sample: f64) {
        if !self.was_counting {
            self.metronome.reset();
        }
        let elapsed = transport.count_in_total_ticks() - transport.count_in_remaining();
        let sig = self.tempo_map.signature_at(tick);
        self.metronome.count_in(output, elapsed, sig, ticks_per_sample, self.pdc_total);
        let frames = (output.len() / 2) as u32;
        let fired = transport.consume_count_in(frames, self.sample_rate, self.callback.centibpm);
        self.was_counting = !fired;
        // The count's beat is on its own timeline; the song's first beat
        // is a new one, clicked if the metronome is on.
        if fired {
            self.metronome.reset();
        }
    }
}

/// What a player holds down in the count-in's last moments: the take's
/// first downbeat, led a hair early as a human leads every downbeat, and
/// the sustain pedal. The count-in records nothing, so without these the
/// note would sound and then be missing from the take. A note struck
/// within the window the loop's wrap carries an early downbeat by
/// ([`RecordBuffer::ANTICIPATION`]) and held until the take starts is
/// written on its first tick; one let go before then was a grace note and
/// is not. The pedal down when the take starts is written down there, as
/// it was held — at any point of the count. An array, not a `Vec`: the
/// audio thread fills it.
#[derive(Default)]
pub(super) struct EarlyNotes {
    notes: [(u8, u8); RecordBuffer::MAX_ANTICIPATED],
    count: usize,
    /// The pedal's message that put it down, while it is down.
    pedal: Option<(u8, u8, u8)>,
}

impl EarlyNotes {
    /// A live event during the count: a note-on struck within the window
    /// joins (once per key), any note's release lets it go, and the pedal
    /// is followed down and up.
    pub(super) fn hear(&mut self, status: u8, data1: u8, data2: u8, in_window: bool) {
        if let Some(down) = RecordBuffer::sustain(status, data1, data2) {
            self.pedal = down.then_some((status, data1, data2));
            return;
        }
        let at = self.notes[..self.count].iter().position(|&(n, _)| n == data1);
        let on = status & 0xF0 == 0x90 && data2 > 0;
        let off = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && data2 == 0);
        match at {
            Some(i) if off => {
                self.notes.copy_within(i + 1..self.count, i);
                self.count -= 1;
            }
            None if on && in_window && self.count < self.notes.len() => {
                self.notes[self.count] = (data1, data2);
                self.count += 1;
            }
            _ => {}
        }
    }

    /// Forget them: every block the count is not running, once the take's
    /// start has written them, so nothing held from one count reaches a
    /// later take.
    pub(super) fn clear(&mut self) {
        self.count = 0;
        self.pedal = None;
    }

    /// Write them at the take's first tick, and forget them.
    pub(super) fn strike(&mut self, buf: &mut RecordBuffer, at: i64) {
        if let Some((status, controller, value)) = self.pedal {
            buf.record(at, status, controller, value);
        }
        for &(note, velocity) in &self.notes[..self.count] {
            buf.record(at, 0x90, note, velocity);
        }
        self.clear();
    }
}
