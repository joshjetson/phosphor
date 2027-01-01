//! The busy song through the real audio engine, kept sample for sample.
//!
//! What the engine produces for [`BusySong`] — every sample, every meter,
//! every recorded take — is its whole behaviour in one value, so two ways of
//! running the engine that must sound the same can be held to producing
//! exactly the same thing.

use phosphor_app::busy_song::{BusySong, FRAMES, SCRIPT_BLOCKS};
use phosphor_core::mixer::Mixer;

/// Everything the engine produced.
#[derive(Debug, PartialEq)]
struct Rendered {
    /// Interleaved output, as bits so that equality is exact.
    output: Vec<u32>,
    /// Every track's and the master's meter after every block.
    meters: Vec<(u32, u32)>,
    /// Every take the recorder committed, in the order it sent them.
    takes: Vec<String>,
}

fn render(configure: impl FnOnce(&mut Mixer)) -> Rendered {
    let mut song = BusySong::new(configure);
    let mut rendered = Rendered { output: Vec::with_capacity(FRAMES * 2 * SCRIPT_BLOCKS), meters: Vec::new(), takes: Vec::new() };
    for _ in 0..SCRIPT_BLOCKS {
        let out = song.next_block();
        rendered.output.extend(out.iter().map(|s| s.to_bits()));
        rendered.meters.extend(song.meters());
    }
    rendered.takes = song.finish().iter().map(|take| format!("{take:?}")).collect();
    rendered
}

/// The song is a song: something sounded, takes were committed, and the
/// meters moved. A harness that rendered silence would make every
/// comparison built on it pass.
#[test]
fn the_song_sounds_and_records() {
    let r = render(|_| {});
    let loud = r.output.iter().filter(|&&b| f32::from_bits(b).abs() > 0.01).count();
    assert!(loud > r.output.len() / 4, "the song is mostly silence: {loud} of {}", r.output.len());
    assert!(r.takes.len() >= 3, "the loop recorder committed {} takes", r.takes.len());
    assert!(r.meters.iter().any(|&(l, _)| f32::from_bits(l) > 0.0));
}

/// The comparisons are only worth anything if the song is the same song
/// every time it is rendered.
#[test]
fn the_song_renders_the_same_every_time() {
    assert!(render(|_| {}) == render(|_| {}), "two renders of the same song differ");
}

/// The engine spreads tracks over however many cores the machine has. How
/// many must never change a single sample, meter or take.
#[test]
fn every_thread_count_renders_the_same_song() {
    let one = render(|mixer| mixer.set_threads(1));
    assert_eq!(one.output.len(), FRAMES * 2 * SCRIPT_BLOCKS);
    for threads in [2, 3, 4, 8] {
        let many = render(|mixer| mixer.set_threads(threads));
        assert!(many == one, "{threads} threads rendered a different song from one");
    }
}

/// Resting changes nothing: the song rendered with every instrument and
/// effect run every block, as before resting existed, is the very song the
/// engine renders now, one thread or several — every sample, meter and
/// take. And something did rest, or the comparison would prove nothing.
#[test]
fn resting_renders_the_same_song_as_running_everything() {
    let awake = phosphor_core::rest::kept_awake(|| render(|mixer| mixer.set_threads(1)));
    let before = phosphor_core::rest::rests_taken();
    let resting = render(|mixer| mixer.set_threads(1));
    assert!(phosphor_core::rest::rests_taken() > before, "nothing rested in the busy song");
    assert!(resting == awake, "resting changed the busy song");
    assert!(render(|mixer| mixer.set_threads(4)) == awake, "resting on four threads changed the busy song");
}

/// Whether a block's work is shared out to the other cores is decided as
/// the block runs, from how long its jobs are taking, so it changes from
/// block to block — a block begun alone, help called in part-way, help from
/// the first job. That choice must never change a sample, meter or take
/// either: every batch shared from its first job, none ever shared, and a
/// line in between (the engine's own is the test above) all render what
/// one thread renders.
#[test]
fn sharing_a_block_or_not_renders_the_same_song() {
    use std::time::Duration;
    let one = render(|mixer| mixer.set_threads(1));
    for threads in [2, 4, 8] {
        for after in [Duration::ZERO, Duration::from_micros(40), Duration::MAX] {
            let many = render(|mixer| {
                mixer.set_threads(threads);
                mixer.set_help_after(after);
            });
            assert!(many == one, "{threads} threads asking for help after {after:?} rendered a different song from one");
        }
    }
}
