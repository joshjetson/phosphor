//! The generator's gear train, as physical data: which gear turns each of the
//! 91 tonewheels, how many teeth the wheel has, and therefore its frequency.
//!
//! Nothing here is a table of frequencies. A 60 Hz organ's synchronous motor
//! turns the main shaft at 1200 rpm, 20 turns a second; twelve pairs of gears
//! step that speed up or down, one pair per note of the octave; and a wheel's
//! frequency is the speed of its shaft times the number of teeth (high points)
//! round its edge. Every frequency is that product, worked from the gear
//! counts, so the organ's own tuning — not twelve-tone equal temperament — is
//! what comes out.
//!
//! Sources: the gear counts and teeth are the Hammond service manual's,
//! tabulated wheel by wheel in the tonewheel specification at
//! goodeveca.net/RotorOrgan/ToneWheelSpec.html and on HammondWiki's ToneWheel
//! page. The bin pairs (which wheels share an unshielded compartment) are the
//! service manual's mechanism; which wheel pairs with which follows from the
//! assemblies, as the clone setBfree enumerates them.

/// How many tonewheels sound. The generator has 96 positions; five are blanks
/// that only balance the assemblies.
pub(crate) const WHEELS: usize = 91;

/// How many driving gears differ: one size per note of the octave.
pub(crate) const GEARS: usize = 12;

/// The main shaft's speed on a 60 Hz organ: 1200 rpm, in turns a second.
const SHAFT_HZ: f64 = 20.0;

/// Each note's gear pair as (driving teeth, driven teeth), C to B. A wheel on
/// gear `g` turns at `SHAFT_HZ × driving / driven`.
const RATIOS: [(u32, u32); GEARS] = [
    (85, 104),  // C
    (71, 82),   // C#
    (67, 73),   // D
    (105, 108), // D#
    (103, 100), // E
    (84, 77),   // F
    (74, 64),   // F#
    (98, 80),   // G
    (96, 74),   // G#
    (88, 64),   // A
    (67, 46),   // A#
    (108, 70),  // B
];

/// The first of the seven top wheels. Wheels 85-91 would need 256 teeth to
/// continue the octaves on their own gears, too fine to cut on a two-inch
/// wheel; instead they ride the F to B gears with 192 teeth, a fifth above
/// those gears' 128-tooth wheels, which lands them on C to F#.
const TOP_FIRST: usize = 85;

/// The gear the top wheels start on: F, a fifth below C.
const TOP_GEAR: usize = 5;

/// The teeth on each of the top seven wheels.
const TOP_TEETH: u32 = 192;

/// The gear wheel `n` (1-91) turns on, 0 = C to 11 = B.
#[must_use]
pub(crate) const fn gear_of(n: usize) -> usize {
    if n >= TOP_FIRST {
        TOP_GEAR + (n - TOP_FIRST)
    } else {
        (n - 1) % GEARS
    }
}

/// How many teeth wheel `n` (1-91) has: 2 on the lowest octave's wheels,
/// doubling each octave to 128, and 192 on the top seven.
#[must_use]
pub(crate) const fn teeth_of(n: usize) -> u32 {
    if n >= TOP_FIRST {
        TOP_TEETH
    } else {
        2 << ((n - 1) / GEARS)
    }
}

/// How fast gear `g`'s assemblies turn, in turns a second.
#[must_use]
pub(crate) const fn gear_hz(g: usize) -> f64 {
    let (driving, driven) = RATIOS[g];
    SHAFT_HZ * driving as f64 / driven as f64
}

/// Wheel `n`'s frequency (1-91), in hertz, on a 60 Hz organ in tune: the
/// law the tests hold the generator's rendered wheels to.
#[cfg(test)]
#[must_use]
pub(crate) const fn wheel_hz(n: usize) -> f64 {
    gear_hz(gear_of(n)) * teeth_of(n) as f64
}

/// The wheel that shares wheel `n`'s compartment on the generator, if any.
///
/// Each assembly carries two wheels four octaves apart, and the two
/// assemblies on a driving gear share one bin; the magnetic shielding is
/// round the bin, not between its wheels, so each picks up a faint copy of
/// its partner. Wheels 1-36 pair with 49-84, 42-48 with the top seven, and
/// 37-41 have no partner (theirs would be the 256-tooth wheels that were
/// never cut).
#[must_use]
pub(crate) const fn bin_partner(n: usize) -> Option<usize> {
    match n {
        1..=36 => Some(n + 48),
        49..=84 => Some(n - 48),
        42..=48 => Some(n + 43),
        85..=91 => Some(n - 43),
        _ => None,
    }
}

/// The lowest wheel the manuals use. Wheels 1-12 are the pedals' alone, and
/// are the generator's complex wheels (see `shapes`).
pub(crate) const MANUAL_FIRST: usize = 13;
