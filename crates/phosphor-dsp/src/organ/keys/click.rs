//! Key click: the nine contacts under a key closing one after another, and
//! each one bouncing as it lands.
//!
//! The wheels turn whether a key is down or not, so a contact connects a
//! wheel at whatever point of its cycle it happens to be, and it bounces a
//! few times before it settles. Present even on clean contacts, and part of
//! the sound (HammondWiki, KeyClick; service manual). How hard the key is
//! struck changes the timing (Moro, McPherson and Sandler, JASA 2017), so
//! the spread here follows the velocity.
//!
//! Each contact a key moves is one entry in a bounded pool, for the few
//! milliseconds until it settles. The busbars already have the key's final
//! state (`busses`), so an entry adds only how far its contact is from that
//! state this sample, in two parts:
//!
//! - **clean**: a straight ramp from open to closed across the contact's
//!   whole travel. With the CLICK knob at nothing this is all there is, and
//!   a key fades in over its contacts' few milliseconds without a click.
//! - **click**: the bouncing contact's difference from that ramp, scaled by
//!   the CLICK knob and passed through a treble cut (the preamp's key-click
//!   filter capacitors).
//!
//! The cut is on the click part alone, so no wheel is heard before its own
//! contact touches. Timings are estimates (E): contacts spread over 0.3 ms
//! (struck hard) to 3 ms (pressed slowly); each bounces for 0.6 to 2.9 ms
//! (setBfree's published burst lengths); a release does the same, bouncing
//! a quarter as hard ([`BREAK_DEPTH`]).
//!
//! An upper key's contacts feed the percussion's source busbar as well as
//! the manual's, so the percussion arrives and leaves with them: struck in
//! one sample onto a wheel caught mid-cycle, and cut off in one when its
//! key came up, it was a tick at both ends of every short note.

use super::super::tonewheel::Wheels;
use super::contacts::MANUAL_KEYS;
use super::Key;
use crate::filter::OnePole;
use crate::noise::white_noise;

/// How many contacts can be bouncing at once. Both hands and the pedals
/// coming down together are 9 + 9 + 7 contacts a key over 21 keys, about
/// two hundred; a chord let go as the next lands is twice that. Past this
/// the oldest contact settles at once, so a glissando with the whole
/// forearm cannot make the work unbounded.
pub(crate) const POOL: usize = 512;

/// The contacts' spread under a key, struck hard to pressed slowly, and the
/// bounce lengths, in seconds (E).
const SPREAD_HARD: f64 = 0.000_3;
const SPREAD_SOFT: f64 = 0.003;
const BOUNCE_SHORTEST: f64 = 0.000_6;
const BOUNCE_LONGEST: f64 = 0.002_9;

/// How long a bouncing contact stays open or closed before it moves again.
const CHATTER: f64 = 0.000_1;

/// A release bounces a quarter as hard as a press. setBfree's break
/// attenuation is half its make's (E), and at half the release measured
/// only 4 to 5 dB under the press; but a press's click is covered by the
/// note arriving and a release's is heard into the silence after it, and
/// at half it was heard as a squeak on every key let go. A quarter puts it
/// about 10 dB under the press: there, as on the instrument, and not a
/// sound of its own.
const BREAK_DEPTH: f32 = 0.25;

/// The lane of [`Click::play`]'s sums that is the percussion's source.
const PERCUSSION_LANE: usize = 3;

/// The treble cut on the click, from the bottom of the CLICK knob's travel
/// to the top (E: the key-click filter's capacitors; brighter as the knob
/// rises, a darker thud at the bottom).
///
/// Two poles, not one. The click leaves through the key-click capacitors
/// and then through a Leslie's compression driver, which has little left
/// above 6 kHz (E: setBfree's horn low-pass sits at 4.5 kHz); one pole
/// left a fizz to 20 kHz on every key, heard as a high whistle at the start
/// of each note. The second pole keeps the tick in the low kilohertz, where
/// the click is described, and takes the fizz down 5 dB at 10 kHz and 8 at
/// 15 kHz.
const CUT_LOW_HZ: f64 = 3_000.0;
const CUT_HIGH_HZ: f64 = 10_000.0;
const CUT_POLES: usize = 2;

#[derive(Debug, Clone, Copy, Default)]
struct Contact {
    manual: usize,
    /// The key it is under, so the key's next move can settle it.
    key: u8,
    wheel: usize,
    /// Closing (a key going down) or opening.
    closing: bool,
    /// The contact's gain on its busbar, and on the percussion's source:
    /// the percussion takes its signal off a busbar ahead of the drawbar,
    /// through the same contacts, so it arrives and leaves with them.
    weight: f32,
    percussion: f32,
    /// Samples since the key moved.
    age: u32,
    /// Samples until the contact first touches (or first parts).
    touch: u32,
    /// Samples until it has settled, and one over that.
    settled: u32,
    per_sample: f32,
    seed: u64,
    /// The bouncing contact this chatter step: 1 closed, 0 open.
    bounce: f32,
}

impl Contact {
    /// Where the contact is this sample, 0 open to 1 closed: the clean ramp
    /// and the bouncing one.
    fn shape(&mut self, chatter: u32) -> (f32, f32) {
        let along = (self.age + 1) as f32 * self.per_sample;
        let ramp = if self.closing { along } else { 1.0 - along };
        let real = if self.age < self.touch {
            if self.closing { 0.0 } else { 1.0 }
        } else {
            let into = self.age - self.touch;
            if into.is_multiple_of(chatter) {
                // Settling: a closing contact is more and more often closed
                // as it lands, an opening one less and less.
                let progress = into as f32 / (self.settled - self.touch).max(1) as f32;
                let closed = if self.closing { 0.4 + 0.6 * progress } else { 0.6 * (1.0 - progress) };
                let draw = 0.5 * (white_noise(self.seed.wrapping_add(u64::from(into / chatter))) as f32 + 1.0);
                self.bounce = if draw < closed { 1.0 } else { 0.0 };
            }
            self.bounce
        };
        (ramp, real)
    }
}

/// What the moving contacts add this sample: to each manual's busbars, and
/// to the percussion's source.
pub(crate) struct Moving {
    pub manuals: [f32; 3],
    pub percussion: f32,
}

pub(crate) struct Click {
    pool: [Contact; POOL],
    active: usize,
    /// The treble cut on each manual's click and on the percussion's (the
    /// percussion output has a key-click capacitor of its own, V), and the
    /// cut's coefficient.
    cuts: [[OnePole; CUT_POLES]; 4],
    cut: f64,
    /// The CLICK knob the cut was worked from.
    depth: f32,
    sample_rate: f64,
    chatter: u32,
    /// How many times each key has moved, for its contacts' seeds: the
    /// same playing is the same click, and a key in a chord clicks as it
    /// would alone.
    moves: [[u32; MANUAL_KEYS + 1]; 3],
}

impl Click {
    pub(crate) fn new() -> Self {
        let mut click = Self {
            pool: [Contact::default(); POOL],
            active: 0,
            cuts: [[OnePole::default(); CUT_POLES]; 4],
            cut: 0.0,
            depth: f32::NAN,
            sample_rate: 44_100.0,
            chatter: 1,
            moves: [[0; MANUAL_KEYS + 1]; 3],
        };
        click.set_rate(44_100.0);
        click
    }

    pub(crate) fn set_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        self.chatter = ((CHATTER * sample_rate).round() as u32).max(1);
        self.depth = f32::NAN;
    }

    /// The CLICK knob, 0-1, for this block.
    pub(crate) fn set_depth(&mut self, depth: f32) {
        if depth.to_bits() == self.depth.to_bits() {
            return;
        }
        self.depth = depth;
        self.cut = OnePole::coefficient(CUT_LOW_HZ + (CUT_HIGH_HZ - CUT_LOW_HZ) * f64::from(depth), self.sample_rate);
    }

    fn seconds(&self, seconds: f64) -> u32 {
        (seconds * self.sample_rate).round() as u32
    }

    /// A key moved: its contacts onto `wheels`, each at the gain `weight`
    /// gives it on its manual and `percussion` on the percussion's source,
    /// closing (`down`) or opening, struck at `velocity`.
    ///
    /// Whatever its contacts were still doing from the key's last move
    /// settles first: each entry adds its distance from the busbars' state,
    /// and the busbars have just moved on.
    pub(crate) fn key(
        &mut self,
        key: Key,
        wheels: &[u8],
        weight: impl Fn(usize) -> f32,
        percussion: impl Fn(usize) -> f32,
        down: bool,
        velocity: u8,
    ) {
        self.settle(key);
        let moves = &mut self.moves[key.manual as usize][usize::from(key.number)];
        *moves = moves.wrapping_add(1);
        let key_seed = (u64::from(*moves) << 16) | ((key.manual as u64) << 12) | (u64::from(key.number) << 4);
        let hardness = f64::from(velocity.clamp(1, 127) - 1) / 126.0;
        let spread = SPREAD_SOFT + (SPREAD_HARD - SPREAD_SOFT) * hardness;
        for (bus, &wheel) in wheels.iter().enumerate() {
            let seed = key_seed | bus as u64;
            let draw = |salt: u64| 0.5 * (white_noise(seed ^ salt) + 1.0);
            let touch = self.seconds(spread * draw(0x51));
            let bounce = self.seconds(BOUNCE_SHORTEST + (BOUNCE_LONGEST - BOUNCE_SHORTEST) * draw(0xb0));
            let settled = touch + bounce.max(1);
            self.push(Contact {
                manual: key.manual as usize,
                key: key.number,
                wheel: usize::from(wheel),
                closing: down,
                weight: weight(bus),
                percussion: percussion(bus),
                age: 0,
                touch,
                settled,
                per_sample: 1.0 / settled as f32,
                seed: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15),
                bounce: if down { 0.0 } else { 1.0 },
            });
        }
    }

    /// Into the pool; when it is full the contact furthest on settles at
    /// once to make room. A scan of the pool, only ever when it is full.
    fn push(&mut self, contact: Contact) {
        if self.active == POOL {
            let oldest = (0..POOL).max_by_key(|&i| self.pool[i].age).unwrap_or(0);
            self.pool[oldest] = contact;
            return;
        }
        self.pool[self.active] = contact;
        self.active += 1;
    }

    /// `key`'s contacts settle at once. A scan of the contacts moving, only
    /// when there are any.
    fn settle(&mut self, key: Key) {
        let mut i = 0;
        while i < self.active {
            let contact = &self.pool[i];
            if contact.manual == key.manual as usize && contact.key == key.number {
                self.active -= 1;
                self.pool[i] = self.pool[self.active];
            } else {
                i += 1;
            }
        }
    }

    /// Every contact settles at once: every key let go together.
    pub(crate) fn clear(&mut self) {
        self.active = 0;
        self.cuts = [[OnePole::default(); CUT_POLES]; 4];
    }

    /// Back to the first key ever pressed, for a render that repeats.
    pub(crate) fn reset(&mut self) {
        self.clear();
        self.moves = [[0; MANUAL_KEYS + 1]; 3];
    }

    /// Whether no contact is moving and the click's filters are empty: it
    /// plays nothing and stays so.
    pub(crate) fn is_silent(&self) -> bool {
        self.active == 0 && self.cuts.iter().flatten().all(OnePole::is_silent)
    }

    /// This sample's contacts: what they add to each manual's busbars and
    /// to the percussion's source. One pass over the contacts moving, none
    /// when none are.
    #[inline]
    pub(crate) fn play(&mut self, wheels: &Wheels) -> Moving {
        // Lanes 0-2 the manuals, 3 the percussion's source.
        let mut clean = [0.0f32; 4];
        let mut click = [0.0f32; 4];
        let mut i = 0;
        while i < self.active {
            let contact = &mut self.pool[i];
            let (ramp, real) = contact.shape(self.chatter);
            let wheel = wheels[contact.wheel];
            let at_rest = if contact.closing { 1.0 } else { 0.0 };
            let depth = if contact.closing { self.depth } else { self.depth * BREAK_DEPTH };
            for (lane, gain) in [(contact.manual, contact.weight), (PERCUSSION_LANE, contact.percussion)] {
                let signal = gain * wheel;
                clean[lane] += (ramp - at_rest) * signal;
                click[lane] += depth * (real - ramp) * signal;
            }
            contact.age += 1;
            if contact.age >= contact.settled {
                self.active -= 1;
                self.pool[i] = self.pool[self.active];
            } else {
                i += 1;
            }
        }
        if self.active == 0 {
            // The treble cut's tail, once nothing is moving, is let die out
            // and then stopped, rather than left to fall into subnormals.
            for cut in self.cuts.iter_mut().flatten() {
                cut.flush_below(1.0e-12);
            }
        }
        let a = self.cut;
        let lanes: [f32; 4] = std::array::from_fn(|m| {
            let cut = self.cuts[m].iter_mut().fold(f64::from(click[m]), |signal, pole| pole.low(signal, a));
            clean[m] + cut as f32
        });
        Moving { manuals: [lanes[0], lanes[1], lanes[2]], percussion: lanes[PERCUSSION_LANE] }
    }
}
