//! Tune, wearing the insert layer's trait.
//!
//! [`phosphor_dsp::fx::tune::Tune`] corrects the voice; what the notes are
//! is the song's, and the song lives here and in the engine, so this
//! adapter does the one thing the engine crate cannot: it reads the chord
//! track and the key from the block's context ([`follow_at`]) and cuts the
//! block where a chord changes, so a new chord is heard from its own
//! sample. It publishes every hop to a [`PitchMeter`] for the face.
//!
//! Tune delays its sound — half the range's longest period and a little —
//! so it reports that latency and takes its own bypass, keeping its delay
//! switched off, as the pitch shifter does.

use std::sync::Arc;

use phosphor_core::chord_map::ChordMap;
use phosphor_core::chord_vocab::{scale_mask, KEY_SCALES};
use phosphor_core::fx::{Effect, FxContext, FxParamInfo, PitchHop, PitchMeter, PitchNow};
use phosphor_dsp::fx::tune::{fixed_key, fixed_scale, notes_for, strip_masks, Follow, Hop, Notes, Tune as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// Every pitch class: what a song with no key and no chords snaps to.
pub const EVERY_NOTE: u16 = 0x0FFF;

/// Where Tune takes its notes from at `tick`, with `params`: its own key,
/// when it has one; else the chord in force — its implied scale, its tones
/// pulling harder — else the song's key; else every note.
#[must_use]
pub fn follow_at(params: &[f32], chords: &ChordMap, tick: i64) -> Follow {
    if let Some(tonic) = fixed_key(params) {
        let scale = fixed_scale(params).and_then(|i| KEY_SCALES.get(i)).map_or(EVERY_NOTE, |(_, steps)| scale_mask(tonic, steps));
        return Follow { scale, chord: 0 };
    }
    Follow { scale: chords.scale_at(tick), chord: chords.at(tick).map_or(0, |c| c.tones) }
}

/// What Tune follows at `tick`, in the player's words: its own key, the
/// chord in force and the scale it implies, the song's key, or every note
/// where the song has none — what its panel says beside the meter.
#[must_use]
pub fn following(params: &[f32], chords: &crate::chords::ChordTrack, tick: i64) -> String {
    use crate::chords::{key_name, SongKey};
    if let Some(tonic) = fixed_key(params) {
        return match fixed_scale(params).and_then(|i| KEY_SCALES.get(i)) {
            Some((word, _)) => format!("key {} {word}", key_name(tonic)),
            None => format!("key {} \u{00b7} every note", key_name(tonic)),
        };
    }
    match (chords.chord_at(tick), chords.key()) {
        (Some(chord), _) => format!("follows {} \u{00b7} {}", chord.name(), SongKey::of_chord(&chord).name()),
        (None, Some(key)) => format!("follows the song \u{00b7} {}", key.name()),
        (None, None) => "no key or chords \u{00b7} every note".to_string(),
    }
}

/// The range a new Tune starts at on a track of `kind`, beyond its
/// defaults: on a synth's track a lead line's, where the high voice's
/// floor would miss a synth's low notes; a voice's elsewhere.
#[must_use]
pub fn range_for(kind: phosphor_core::project::TrackKind) -> Vec<(usize, f32)> {
    use phosphor_dsp::fx::tune::{Range, PARAM_RANGE};
    match kind {
        phosphor_core::project::TrackKind::Instrument => {
            vec![(PARAM_RANGE, Range::ALL.iter().position(|&r| r == Range::Instrument).unwrap_or(0) as f32)]
        }
        _ => Vec::new(),
    }
}

/// The notes Tune may land on at `tick`, the strip over what it follows:
/// what the corrector lands on there, for a face to light.
#[must_use]
pub fn lit_notes(params: &[f32], chords: &ChordMap, tick: i64) -> Notes {
    notes_for(follow_at(params, chords, tick), strip_masks(params))
}

/// Whether Tune takes its notes from the chord track at `params` — what
/// makes a chord change a place to cut the block.
fn follows_chords(params: &[f32]) -> bool {
    fixed_key(params).is_none()
}

/// Tune in an insert slot, and the meter its face reads.
pub struct Tune {
    core: Core,
    meter: Arc<PitchMeter>,
}

impl Tune {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Tune`] answers `key()` with.
    pub const NAME: &'static str = "tune-1";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), meter: Arc::new(PitchMeter::new()) }
    }

    fn params(&self) -> [f32; PARAM_COUNT] {
        std::array::from_fn(|i| self.core.param_natural(i))
    }

    /// What the face shows now, from what the engine last decided.
    fn publish(&self) {
        let now = self.core.now();
        let notes = now.notes.unwrap_or(Notes { allowed: 0, chord: 0, free: 0 });
        self.meter.publish(PitchNow { target: now.note, cents: now.cents, allowed: notes.allowed, chord: notes.chord, polyphonic: now.polyphonic });
    }
}

impl Default for Tune {
    fn default() -> Self {
        Self::new()
    }
}

/// A hop of the engine's, as the meter keeps it.
fn hop(hop: Hop) -> PitchHop {
    PitchHop { input: hop.heard, output: hop.out }
}

/// The song tick the sound at frame `frame` of the block was heard at:
/// the corrected sound is `late` frames behind what comes in, and the
/// chord that matters is the one that sound was sung over. Stopped, the
/// playhead.
fn tick_at(ctx: &FxContext<'_>, frame: usize, late: usize) -> i64 {
    if !ctx.playing || ctx.ticks_per_sample <= 0.0 {
        return ctx.tick;
    }
    ctx.tick + ((frame as f64 - late as f64) * ctx.ticks_per_sample).floor() as i64
}

/// The first frame whose sound was heard at or after `tick`.
fn frame_of(ctx: &FxContext<'_>, tick: i64, late: usize) -> usize {
    let frames = (tick - ctx.tick) as f64 / ctx.ticks_per_sample + late as f64;
    frames.ceil().max(0.0) as usize
}

impl Effect for Tune {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved Tune.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.meter.reset();
    }

    /// The block cut where the chord changes, each part corrected to its
    /// own chord — at most a cut or two a block, one binary search each.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        let params = self.params();
        let frames = left.len().min(right.len());
        let late = self.core.latency();
        let cuts = ctx.playing && ctx.ticks_per_sample > 0.0 && follows_chords(&params);
        let mut start = 0;
        while start < frames {
            let tick = tick_at(ctx, start, late);
            let end = if cuts {
                ctx.chords.next_change(tick).map_or(frames, |change| frame_of(ctx, change, late)).clamp(start + 1, frames)
            } else {
                frames
            };
            let follow = follow_at(&params, ctx.chords, tick);
            let meter = &self.meter;
            self.core.process(&mut left[start..end], &mut right[start..end], follow, &mut |h| meter.push(hop(h)));
            start = end;
        }
        self.publish();
    }

    fn reset(&mut self) {
        self.core.reset();
        self.meter.reset();
    }

    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.core.at_rest()
    }

    fn rest(&mut self, frames: usize, ctx: &FxContext<'_>) {
        let follow = follow_at(&self.params(), ctx.chords, tick_at(ctx, 0, self.core.latency()));
        let meter = &self.meter;
        self.core.rest(frames, follow, &mut |h| meter.push(hop(h)));
        self.publish();
    }

    fn pitch_meter(&self) -> Option<Arc<PitchMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Tune, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }

    /// The range's delay: constant within a range, worked out from the
    /// settings alone, the same number [`super::latency_of`] gives the
    /// mixer without asking this thread.
    fn latency(&self) -> usize {
        self.core.latency()
    }

    fn bypass_inside(&mut self, bypassed: bool) -> bool {
        self.core.set_bypassed(bypassed);
        true
    }
}

#[cfg(test)]
mod tests;
