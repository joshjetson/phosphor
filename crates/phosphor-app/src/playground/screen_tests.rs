//! The screen's rules, without a screen: where a launch lands, deck B
//! taking over from A, the edits and their undo snapshots, the add list,
//! the cursor.

use std::sync::Arc;

use phosphor_core::mixer::playground::{PlayerId, Quantum};
use phosphor_core::project::{TrackHandle, TrackKind};

use super::add::{add_rows, AddRow};
use super::decks::{mix_bars_held, Deck, DEFAULT_MIX_BARS};
use super::screen::{Focus, Screen};
use super::tests::{map, read_slot, tracks};
use super::*;

/// Into a quiet playground a launch takes deck A and brings the fader to
/// it; the next takes B; with both playing and the fader in the middle,
/// both are on air and a third is refused; a circle already on a deck
/// launches there again.
#[test]
fn a_launch_lands_where_nothing_heard_is_cut() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let (first, second, third) = (read_slot(&mut pg), read_slot(&mut pg), read_slot(&mut pg));
    let mut out = Commands::new();
    pg.set_crossfader(1.0, &mut out);
    assert_eq!(pg.launch_circle(first, song, &mut out), Ok(Deck::A));
    assert_eq!(pg.crossfader, 0.0, "a lone deck was left silent at the fader's far end");
    assert_eq!(pg.launch_circle(second, song, &mut out), Ok(Deck::B));
    pg.move_crossfader(0.5, &mut out);
    let refused = pg.launch_circle(third, song, &mut out).unwrap_err();
    assert!(refused.contains("on air"), "{refused}");
    assert_eq!(pg.launch_circle(first, song, &mut out), Ok(Deck::A), "a playing circle moved decks");
    pg.move_crossfader(0.0, &mut out);
    assert_eq!(pg.launch_circle(third, song, &mut out), Ok(Deck::B), "B is off air at the A end");
}

/// Deck A stopped with B playing: B is called A from then on, the fader
/// drawn from its side and brought to it, and the next launch is B.
#[test]
fn when_a_runs_out_b_becomes_a() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let (first, second, third) = (read_slot(&mut pg), read_slot(&mut pg), read_slot(&mut pg));
    let mut out = Commands::new();
    pg.launch_circle(first, song, &mut out).unwrap();
    pg.launch_circle(second, song, &mut out).unwrap();
    assert!(pg.tick(song, &mut out).is_none(), "B took over with A still playing");
    pg.stop_deck(Deck::A, &mut out);
    let said = pg.tick(song, &mut out).expect("B did not take over");
    assert!(said.contains("deck B is now deck A"), "{said}");
    assert_eq!(pg.player_of(Deck::A), PlayerId::B);
    assert_eq!(pg.on(PlayerId::B), Some(pg.slots[second].id));
    assert_eq!(pg.shown_crossfader(), 0.0, "the new A is not where the fader is");
    assert_eq!(pg.crossfader, 1.0, "the engine's fader is not at the deck playing");
    assert_eq!(pg.launch_circle(third, song, &mut out), Ok(Deck::B));
    assert_eq!(pg.player_of(Deck::B), PlayerId::A);
    // The crossfader moved from deck A's side moves the engine's the other way.
    pg.move_crossfader(0.25, &mut out);
    assert!((pg.crossfader - 0.75).abs() < 1e-6);
}

/// The automatic mix wants two decks, and says which one is missing.
#[test]
fn a_mix_wants_both_decks() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let first = read_slot(&mut pg);
    assert!(pg.toggle_mix(song, &mut Commands::new()).unwrap_err().contains("deck B is empty"));
    pg.launch_circle(first, song, &mut Commands::new()).unwrap();
    assert!(pg.toggle_mix(song, &mut Commands::new()).unwrap_err().contains("deck B is empty"));
}

/// What an undo step keeps of the playground comes back whole: a circle
/// taken away while playing stops its deck, and the settings return.
#[test]
fn the_circles_come_back_from_an_undo_step() {
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    read_slot(&mut pg);
    let before = pg.circles();
    let added = read_slot(&mut pg);
    pg.rename(added, "  the drop  ");
    assert_eq!(pg.slots[added].name, "the drop");
    pg.toggle_once(added);
    pg.step_mix_bars(true);
    pg.step_quantum(true, &mut Commands::new());
    let mut out = Commands::new();
    pg.launch_circle(added, song, &mut out).unwrap();
    let after = pg.circles();
    assert!(!before.same_as(&after));

    let mut undone = Commands::new();
    pg.put_circles(&before, song, &mut undone);
    assert!(pg.circles().same_as(&before));
    assert_eq!((pg.mix_bars, pg.quantum), (DEFAULT_MIX_BARS, Quantum::Bar));
    assert_eq!(pg.on(PlayerId::A), None, "a circle undone away kept playing");
    assert!(undone.iter().any(|c| matches!(c, MixerCommand::Playground(PlaygroundCommand::Cut { player: PlayerId::A }))));

    pg.put_circles(&after, song, &mut Commands::new());
    assert!(pg.circles().same_as(&after));
    assert!(pg.slots[added].once);
}

/// A circle added while its file loads, undone and redone after the load
/// landed, comes back with its sound and what the load guessed.
#[test]
fn a_circle_caught_loading_comes_back_loaded() {
    let dir = std::env::temp_dir().join(format!("phosphor-playground-undo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("loop.wav");
    let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(&path, spec).unwrap();
    for _ in 0..48_000 {
        wav.write_sample(1000i16).unwrap();
    }
    wav.finalize().unwrap();
    let (tracks, tempo) = (tracks(), map(120.0));
    let song = Song { tracks: &tracks, tempo: &tempo };
    let mut pg = PlaygroundState::default();
    let before = pg.circles();
    pg.load_file(path, song);
    let caught = pg.circles();
    pg.loader.wait();
    pg.collect_loads();
    let landed = pg.slots[0].clone();
    assert!(matches!(landed.source, SlotSource::File { pcm: Some(_), .. }), "the file did not land");
    pg.put_circles(&before, song, &mut Commands::new());
    pg.put_circles(&caught, song, &mut Commands::new());
    let back = &pg.slots[0];
    match (&back.source, &landed.source) {
        (SlotSource::File { pcm: Some(a), bpm, bars, .. }, SlotSource::File { pcm: Some(b), bpm: lb, bars: lbars, .. }) => {
            assert!(Arc::ptr_eq(a, b));
            assert_eq!((bpm, bars), (lb, lbars));
        }
        _ => panic!("the redone circle came back without its sound"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// A whole song is played once; a loop goes round.
#[test]
fn a_long_file_plays_once() {
    let pcm = |seconds: f64| SamplePcm { data: vec![0.0; (seconds * 48_000.0) as usize], channels: 1, sample_rate: 48_000.0 };
    assert!(!plays_through(&pcm(8.0), 4));
    assert!(plays_through(&pcm(8.0), 40));
    assert!(plays_through(&pcm(180.0), 16));
}

/// A tempo halved or doubled keeps the loop's length: its bars follow.
#[test]
fn a_tempo_put_right_keeps_the_length() {
    let mut pg = PlaygroundState::default();
    let index = read_slot(&mut pg); // a bar at 100 bpm
    assert_eq!(pg.scale_bpm(index, 2.0, 4.0), Ok(200.0));
    let SlotSource::File { bars, .. } = pg.slots[index].source else { panic!() };
    assert_eq!(bars, 2);
    assert_eq!(pg.scale_bpm(index, 0.5, 4.0), Ok(100.0));
    let SlotSource::File { bars, .. } = pg.slots[index].source else { panic!() };
    assert_eq!(bars, 1);
    let track = pg.add_track_slot(5, 0, "bass".into());
    assert!(pg.scale_bpm(track, 2.0, 4.0).unwrap_err().contains("song's tempo"));
}

/// The mix's length steps round its five, and a saved one off the list
/// comes back as the nearest; it is saved only when not the default.
#[test]
fn the_mix_length_steps_round_and_is_saved() {
    let mut pg = PlaygroundState::default();
    assert_eq!(pg.step_mix_bars(true), 16);
    assert_eq!(pg.step_mix_bars(true), 1);
    assert_eq!(pg.step_mix_bars(false), 16);
    assert_eq!(mix_bars_held(5), 4);
    let saved = pg.to_session(|_| None).expect("a changed mix length wrote nothing");
    assert_eq!(saved.mix_bars, Some(16));
    let mut back = PlaygroundState::default();
    back.restore(Some(&saved), (std::path::Path::new("/songs"), &[]), 120.0, &mut Commands::new());
    assert_eq!(back.mix_bars, 16);
    pg.step_mix_bars(false);
    assert_eq!(pg.mix_bars, DEFAULT_MIX_BARS);
    assert!(pg.to_session(|_| None).is_none(), "the default mix length was written");
}

/// The add list: a file first, then every instrument track's clips — not
/// an audio track's, not a frozen one's.
#[test]
fn the_add_list_offers_a_file_and_the_songs_clips() {
    let mut tracks = tracks();
    tracks[0].handle = Some(Arc::new(TrackHandle::new(5, TrackKind::Instrument)));
    let mut audio = TrackState::new("vox", 1, false, TrackKind::Audio, Vec::new());
    audio.mixer_id = Some(6);
    audio.handle = Some(Arc::new(TrackHandle::new(6, TrackKind::Audio)));
    audio.clips.push(crate::state::Clip::of_notes(0, Transport::PPQ * 4, Vec::new()));
    tracks.push(audio);
    let rows = add_rows(&tracks, Transport::PPQ * 4);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0], AddRow::File);
    match &rows[1] {
        AddRow::Clip { track, clip_start, bars, .. } => assert_eq!((*track, *clip_start, *bars), (5, 0, 1.0)),
        AddRow::File => panic!(),
    }
    assert_eq!(rows[1].words(), "bass 1 \u{b7} 1 bars");
}

/// The cursor walks the grid to the nearest circle each way, onto the add
/// circle at the end, down onto the mixer strip from the last row and back
/// up; it scrolls to stay on the screen. (It walked by the grid's order
/// before the circles could be moved; on a grid the nearest is the same.)
#[test]
fn the_cursor_walks_the_circles_and_the_mixer() {
    use super::canvas::{Grid, Place, Way, PITCH};
    let mut pg = PlaygroundState::default();
    let count = 4; // and the add circle: two rows of three
    for _ in 0..count {
        read_slot(&mut pg);
    }
    let mut screen = Screen::default();
    screen.view.grid = Grid { cols: 3, from: Place::default() };
    screen.view.size = Place::new(3 * PITCH.x, PITCH.y);
    screen.step(Way::Right, &pg);
    screen.step(Way::Down, &pg);
    assert_eq!((screen.cursor, screen.view.pan.y), (4, PITCH.y), "down a row, and scrolled to it");
    screen.step(Way::Down, &pg);
    assert_eq!(screen.focus, Focus::Mixer);
    screen.step(Way::Up, &pg);
    assert_eq!((screen.focus, screen.cursor), (Focus::Grid, 4));
    screen.step(Way::Up, &pg);
    assert_eq!((screen.cursor, screen.view.pan.y), (1, 0));
    // The short last row from the end of the row above: its nearest.
    screen.cursor = 2;
    screen.step(Way::Down, &pg);
    assert_eq!(screen.cursor, count, "the short last row");
    screen.step(Way::Right, &pg);
    assert_eq!(screen.cursor, count, "past the add circle");
    screen.step(Way::Left, &pg);
    screen.step(Way::Right, &pg);
    assert_eq!(screen.cursor, count, "l undoes h");
}

/// Links make chains, numbered in place; one back to the start goes round;
/// a circle cannot lead into itself; a link's transition steps and holds
/// to its ranges; deleting a circle takes the link into it, a paste
/// carries none.
#[test]
fn links_make_chains() {
    let mut pg = PlaygroundState::default();
    let [a, b, c, d] = [0; 4].map(|_| read_slot(&mut pg));
    assert!(pg.link(a, a).is_err());
    assert_eq!(pg.link(a, b), Ok(None));
    assert_eq!(pg.link(b, c), Ok(None));
    assert_eq!(pg.chain_marks(), vec![Some((1, 1)), Some((1, 2)), Some((1, 3)), None]);
    // Relinked: the new target, the transition kept.
    pg.step_link(a, chain::Part::Plays, 2);
    assert_eq!(pg.link(a, d), Ok(Some(pg.slots[b].id)));
    assert_eq!(pg.slots[a].link.unwrap().plays, chain::DEFAULT_PLAYS + 2);
    assert_eq!(pg.chain_marks(), vec![Some((1, 1)), Some((2, 1)), Some((2, 2)), Some((1, 2))]);
    // Round: c back to b.
    pg.link(c, b).unwrap();
    assert_eq!(pg.chain_marks()[b], Some((2, 1)));
    let link = pg.step_link(b, chain::Part::Mix, 9).unwrap();
    assert_eq!(link.mix, 16, "the mix went past its longest");
    let link = pg.step_link(b, chain::Part::Start, -99).unwrap();
    assert_eq!(link.start, 0);
    // The undo snapshot sees a link change.
    let before = pg.circles();
    pg.unlink(b);
    assert!(!before.same_as(&pg.circles()));
    pg.link(b, c).unwrap();
    let c_id = pg.slots[c].id;
    pg.remove(c, &mut Commands::new());
    assert!(pg.slots.iter().all(|s| s.link.is_none_or(|l| l.to != c_id)), "a link into a deleted circle stayed");
    let copy = pg.copy(a).unwrap();
    let pasted = pg.paste(&copy, 0);
    assert!(pg.slots[pasted].link.is_none(), "a paste carried a link");
}

/// Links and downbeats go into the song and come back, by place.
#[test]
fn links_and_downbeats_round_trip_through_a_session() {
    let mut pg = PlaygroundState::default();
    let [a, b] = [0; 2].map(|_| read_slot(&mut pg));
    pg.link(b, a).unwrap();
    pg.step_link(b, chain::Part::Start, -3);
    pg.slots[a].downbeat = 0.125;
    let saved = pg.to_session(|_| None).unwrap();
    let text = serde_json::to_string(&saved).unwrap();
    let back_saved: session::SessionPlayground = serde_json::from_str(&text).unwrap();
    let mut back = PlaygroundState::default();
    back.restore(Some(&back_saved), (std::path::Path::new("/songs"), &[]), 120.0, &mut Commands::new());
    assert_eq!(back.slots[a].downbeat, 0.125);
    let link = back.slots[b].link.expect("the link was lost");
    assert_eq!((link.to, link.start), (back.slots[a].id, chain::DEFAULT_START - 3));
    assert!(back.slots[a].link.is_none());
}
