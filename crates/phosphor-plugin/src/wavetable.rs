//! A wavetable, built and ready to play: every frame as its true cycle, and
//! again at every octave of band limit, laid out so an oscillator reads any
//! of them in constant time.
//!
//! The type lives here rather than in the DSP crate for the reason
//! [`crate::sample`] does: it is the *interface*. The DSP crate builds one
//! from frames (and its factory recipes), the app imports, edits and saves
//! them, the mixer carries them to a track, and the synth plays them. A
//! table travels behind an [`Arc`](std::sync::Arc) and is never changed once
//! built, so handing one to the audio thread is a refcount, and the one it
//! replaces goes home down the mixer's retire channel to be freed where
//! freeing is allowed.
//!
//! # Cycles and levels
//!
//! A frame is one cycle of [`FRAME`] points: what is imported, drawn,
//! pictured and saved ([`Wavetable::cycle`]). It carries harmonics up to
//! [`HARMONICS`], and played an octave up its top octave would fold back
//! from Nyquist, so each frame is also kept at [`LEVELS`] octaves of band
//! limit: level `k` holds harmonics `1..=top_harmonic(k)` and nothing above,
//! and the oscillator reads the level whose top harmonic its pitch keeps
//! clear of Nyquist ([`Wavetable::level`]).
//!
//! The levels are prepared for the DSP crate's reader, not for the eye: a
//! cubic B-spline read, each level's harmonics divided beforehand by the
//! spline's own response so what it plays is the true cycle (see the DSP
//! crate's `wavetable::table::read`). The level lengths follow from how
//! cleanly that read reproduces a level's top harmonic ([`LEVEL_LEN`]).

/// Points in one frame as it is imported, edited and saved: the size Serum's
/// and every compatible synth's files use.
pub const FRAME: usize = 2048;

/// The highest harmonic a frame carries.
pub const HARMONICS: usize = FRAME / 2;

/// The most frames a table holds, the most any common format carries.
pub const MAX_FRAMES: usize = 256;

/// The most harmonics a note is ever played with: the first level's.
///
/// A frame's harmonics past this are kept in its cycle but not played.
/// They would only be heard on a note below A0 (27.5 Hz), whose 512th
/// harmonic is already at 14 kHz, and playing them would need a level of
/// sixteen thousand points a frame.
pub const PLAYED_HARMONICS: usize = HARMONICS / 2;

/// Octaves of band limit, from [`PLAYED_HARMONICS`] (level 0) to the
/// fundamental alone (the last).
pub const LEVELS: usize = 10;

/// The top harmonic level `level` holds.
#[must_use]
pub const fn top_harmonic(level: usize) -> usize {
    PLAYED_HARMONICS >> level
}

/// Points a cycle of each level's top harmonic has.
///
/// The read's error is an image of each harmonic `n` a level of length `L`
/// holds at `L − n` harmonics, about `(n/L)⁴` of it; played where the
/// level's top harmonic sits near Nyquist, those images fold back into the
/// audio band. Eight points a cycle put the top harmonic's image 72 dB
/// under it, and a saw's whole alias under −90 dB.
pub const POINTS_PER_TOP_HARMONIC: usize = 8;

/// The shortest level: the plain sines of the top levels stay as clean as
/// the rest.
pub const MIN_LEN: usize = 256;

/// The length of each level, in points: a power of two, so the phase
/// accumulator's top bits index it with a shift and no division.
pub const LEVEL_LEN: [usize; LEVELS] = level_lengths();

const fn level_lengths() -> [usize; LEVELS] {
    let mut lengths = [0; LEVELS];
    let mut level = 0;
    while level < LEVELS {
        let wanted = top_harmonic(level) * POINTS_PER_TOP_HARMONIC;
        lengths[level] = if wanted > MIN_LEN { wanted } else { MIN_LEN };
        level += 1;
    }
    lengths
}

/// `log2` of each level's length: the shift that turns a 32-bit phase into
/// an index of that level.
pub const LEVEL_BITS: [u32; LEVELS] = level_bits();

const fn level_bits() -> [u32; LEVELS] {
    let mut bits = [0; LEVELS];
    let mut level = 0;
    while level < LEVELS {
        bits[level] = LEVEL_LEN[level].trailing_zeros();
        level += 1;
    }
    bits
}

/// Points stored around each level's cycle: the cycle's last point before
/// its first, and its first two after its last, so a four-point read
/// anywhere in the cycle is one run of points and never wraps.
pub const GUARD: usize = 3;

/// Points one level of one frame is stored in: its cycle and its guard.
pub const LEVEL_STRIDE: [usize; LEVELS] = level_strides();

const fn level_strides() -> [usize; LEVELS] {
    let mut strides = [0; LEVELS];
    let mut level = 0;
    while level < LEVELS {
        strides[level] = LEVEL_LEN[level] + GUARD;
        level += 1;
    }
    strides
}

/// Points one frame takes at every level together.
pub const PYRAMID_POINTS: usize = pyramid_points();

const fn pyramid_points() -> usize {
    let mut sum = 0;
    let mut level = 0;
    while level < LEVELS {
        sum += LEVEL_STRIDE[level];
        level += 1;
    }
    sum
}

/// Where each level's block starts, in frames' worth of the levels before
/// it: level `k` of frame `f` starts at `LEVEL_START[k] * frames + f *
/// LEVEL_STRIDE[k]`.
const LEVEL_START: [usize; LEVELS] = level_starts();

const fn level_starts() -> [usize; LEVELS] {
    let mut starts = [0; LEVELS];
    let mut level = 1;
    while level < LEVELS {
        starts[level] = starts[level - 1] + LEVEL_STRIDE[level - 1];
        level += 1;
    }
    starts
}

/// A table that will not do: what [`Wavetable::new`] refuses, in words a
/// message can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// No frames at all, or more than [`MAX_FRAMES`].
    FrameCount(usize),
    /// The cycles or the pyramid are not `frames` whole ones.
    Length { frames: usize, points: usize },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrameCount(n) => write!(f, "a wavetable holds 1 to {MAX_FRAMES} frames, not {n}"),
            Self::Length { frames, points } => write!(f, "{points} points are not {frames} whole frames"),
        }
    }
}

/// One wavetable: its name, how many frames, whether its frames blend into
/// each other or step, every frame's cycle, and every frame at every level.
///
/// Immutable once built. The levels are laid out level by level — every
/// frame of level 0, then every frame of level 1 — so the two frames a
/// position sits between are one level's length apart.
#[derive(Debug, Clone, PartialEq)]
pub struct Wavetable {
    name: String,
    frames: usize,
    smooth: bool,
    id: u64,
    cycles: Box<[f32]>,
    pyramid: Box<[f32]>,
}

impl Wavetable {
    /// A table from its cycles and its pyramid, as the DSP crate's builder
    /// lays them out.
    ///
    /// # Errors
    ///
    /// When there are no frames or too many, or the cycles or the pyramid
    /// are not that many frames' worth.
    pub fn new(
        name: impl Into<String>,
        frames: usize,
        smooth: bool,
        cycles: Vec<f32>,
        pyramid: Vec<f32>,
    ) -> Result<Self, Refused> {
        if frames == 0 || frames > MAX_FRAMES {
            return Err(Refused::FrameCount(frames));
        }
        if cycles.len() != frames * FRAME {
            return Err(Refused::Length { frames, points: cycles.len() });
        }
        if pyramid.len() != frames * PYRAMID_POINTS {
            return Err(Refused::Length { frames, points: pyramid.len() });
        }
        let id = content_hash(frames, &cycles);
        Ok(Self {
            name: name.into(),
            frames,
            smooth,
            id,
            cycles: cycles.into_boxed_slice(),
            pyramid: pyramid.into_boxed_slice(),
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Whether a position between two frames blends them (`true`) or plays
    /// the nearer one — the frame-blend wish a Serum-style file carries.
    #[must_use]
    pub fn smooth(&self) -> bool {
        self.smooth
    }

    /// A hash of the cycles: two tables with the same frames have the same
    /// id whatever they are called, which is how a song names a table it
    /// can check it found.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// One frame's true cycle, [`FRAME`] points, no DC. Clamped to the last
    /// frame: total, so a reader never panics on a stale index.
    #[must_use]
    pub fn cycle(&self, frame: usize) -> &[f32] {
        let frame = frame.min(self.frames - 1);
        &self.cycles[frame * FRAME..(frame + 1) * FRAME]
    }

    /// One frame at one level, prepared for the reader, with its guard:
    /// [`LEVEL_STRIDE`] points, point `i` of the cycle at `i + 1`.
    /// Out-of-range numbers are clamped to the last frame and level.
    #[inline]
    #[must_use]
    pub fn level(&self, frame: usize, level: usize) -> &[f32] {
        let level = level.min(LEVELS - 1);
        let start = self.level_start(level) + frame.min(self.frames - 1) * LEVEL_STRIDE[level];
        &self.pyramid[start..start + LEVEL_STRIDE[level]]
    }

    /// Where level `level`'s first frame starts in [`Wavetable::pyramid`];
    /// frame `f` of it is `f * LEVEL_STRIDE[level]` further on. For a
    /// reader that works its offsets once and adds to them.
    #[inline]
    #[must_use]
    pub fn level_start(&self, level: usize) -> usize {
        LEVEL_START[level.min(LEVELS - 1)] * self.frames
    }

    /// Every level of every frame, as laid out.
    #[inline]
    #[must_use]
    pub fn pyramid(&self) -> &[f32] {
        &self.pyramid
    }

    /// Every frame's cycle, end to end: what a table is saved as.
    #[must_use]
    pub fn cycles(&self) -> &[f32] {
        &self.cycles
    }
}

/// A content hash of a table's cycles: FNV-1a over the frame count and
/// every point's bits. Stable across builds and machines, since a song
/// stores it.
#[must_use]
pub fn content_hash(frames: usize, cycles: &[f32]) -> u64 {
    let mut hash = crate::fnv::Fnv1a::new();
    hash.eat(&(frames as u32).to_le_bytes());
    for point in cycles {
        hash.eat(&point.to_bits().to_le_bytes());
    }
    hash.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout the reader and the builder share: every level a power of
    /// two, the top harmonic of each with its points a cycle, the last level
    /// the fundamental alone.
    #[test]
    fn pyramid_layout() {
        assert_eq!(LEVEL_LEN, [4096, 2048, 1024, 512, 256, 256, 256, 256, 256, 256]);
        for level in 0..LEVELS {
            let len = LEVEL_LEN[level];
            assert!(len.is_power_of_two(), "level {level}: {len}");
            assert_eq!(1usize << LEVEL_BITS[level], len);
            assert!(len >= POINTS_PER_TOP_HARMONIC * top_harmonic(level));
        }
        assert_eq!(top_harmonic(LEVELS - 1), 1, "the last level is the fundamental alone");
        assert_eq!(PYRAMID_POINTS, 9_216 + LEVELS * GUARD);
    }

    fn table(frames: usize) -> Wavetable {
        let mut pyramid = vec![0.0; frames * PYRAMID_POINTS];
        for level in 0..LEVELS {
            for frame in 0..frames {
                pyramid[LEVEL_START[level] * frames + frame * LEVEL_STRIDE[level]] = (level * 10 + frame) as f32;
            }
        }
        let cycles = (0..frames * FRAME).map(|i| (i / FRAME) as f32).collect();
        Wavetable::new("t", frames, true, cycles, pyramid).unwrap()
    }

    #[test]
    fn a_table_is_found_where_the_layout_says() {
        let frames = 3;
        let table = table(frames);
        for frame in 0..frames {
            assert_eq!(table.cycle(frame).len(), FRAME);
            assert_eq!(table.cycle(frame)[0], frame as f32);
            for (level, &stride) in LEVEL_STRIDE.iter().enumerate() {
                let slice = table.level(frame, level);
                assert_eq!(slice.len(), stride);
                assert_eq!(slice[0], (level * 10 + frame) as f32);
            }
        }
        // Past the ends: the last frame and level, never a panic.
        assert_eq!(table.level(99, 99)[0], ((LEVELS - 1) * 10 + frames - 1) as f32);
        assert_eq!(table.cycle(99)[0], (frames - 1) as f32);
    }

    #[test]
    fn a_table_that_does_not_fit_is_refused() {
        assert_eq!(Wavetable::new("t", 0, true, vec![], vec![]), Err(Refused::FrameCount(0)));
        assert_eq!(
            Wavetable::new("t", MAX_FRAMES + 1, true, vec![], vec![]),
            Err(Refused::FrameCount(MAX_FRAMES + 1))
        );
        let short = Wavetable::new("t", 2, true, vec![0.0; FRAME], vec![0.0; 2 * PYRAMID_POINTS]);
        assert_eq!(short, Err(Refused::Length { frames: 2, points: FRAME }));
        let thin = Wavetable::new("t", 2, true, vec![0.0; 2 * FRAME], vec![0.0; PYRAMID_POINTS]);
        assert_eq!(thin, Err(Refused::Length { frames: 2, points: PYRAMID_POINTS }));
    }

    /// The id follows the cycles and nothing else: the name does not move
    /// it, and one point does.
    #[test]
    fn the_id_is_the_content() {
        let cycles = vec![0.25; FRAME];
        let pyramid = vec![0.0; PYRAMID_POINTS];
        let a = Wavetable::new("a", 1, true, cycles.clone(), pyramid.clone()).unwrap();
        let b = Wavetable::new("b", 1, false, cycles.clone(), pyramid.clone()).unwrap();
        assert_eq!(a.id(), b.id());
        let mut moved = cycles;
        moved[7] = 0.5;
        assert_ne!(Wavetable::new("a", 1, true, moved, pyramid).unwrap().id(), a.id());
    }
}
