//! Whole songs, rendered as an export renders them: kept awake, as before
//! resting existed, and resting — the same samples, with something rested.

use std::path::Path;
use std::sync::Arc;

use phosphor_app::render::{render, Progress, Song, Span};
use phosphor_app::{session, session_load};

/// The fixture `name` from start to end and its tail, on one thread — so
/// the whole render is on this one, where the test can keep it awake.
fn rendered(name: &str) -> Vec<u32> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    let file = session::load(&path).expect("the fixture loads");
    let restored = session_load::restore(&file, &session_load::session_dir(&path));
    let song = Song {
        tracks: session_load::song_tracks(&file, restored),
        tempo: Arc::new(file.transport.tempo_map()),
        chords: Arc::new(phosphor_app::chords::ChordTrack::from_saved(&file.chords, file.key.as_ref()).to_engine()),
    };
    let end = song.tracks.iter().flat_map(|t| &t.clips).map(|c| c.start_tick + c.length_ticks).max().unwrap_or(0);
    let mut out = Vec::new();
    render(&song, Span { start: 0, end, tail: true }, 44_100, 1, &Progress::default(), |block| {
        out.extend(block.iter().map(|s| s.to_bits()));
        Ok(())
    })
    .expect("the fixture renders");
    out
}

/// The old songs the export tests keep — two with sends and returns, one of
/// three CS-80s — render to the bit resting or kept awake.
#[test]
fn old_songs_render_the_same_resting_or_kept_awake() {
    for name in ["v0_3_155_sends.phos", "v0_3_155_no_buses.phos", "v0_3_177_cs80.phos"] {
        let awake = phosphor_core::rest::kept_awake(|| rendered(name));
        let before = phosphor_core::rest::rests_taken();
        let resting = rendered(name);
        assert!(phosphor_core::rest::rests_taken() > before, "nothing rested in {name}");
        assert!(awake == resting, "resting changed {name}");
    }
}
