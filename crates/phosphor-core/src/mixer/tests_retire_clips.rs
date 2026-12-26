//! A clip's notes are never freed on the audio thread: a clip taken off a
//! track, a clip's events replaced by an edit, and an undo's rebuild of a
//! whole track's clips all hand what they replace back down the retire
//! channel, and a new clip finds the track's list already big enough.

use super::*;
use crate::clip::ClipEvent;

/// A dense recorded clip's worth of notes: ten thousand events, in play
/// order, as the front end sends them.
fn dense() -> Vec<ClipEvent> {
    (0..5_000)
        .flat_map(|i| [ClipEvent::new(i * 4, 0x90, 60 + (i % 24) as u8, 100), ClipEvent::new(i * 4 + 2, 0x80, 60 + (i % 24) as u8, 0)])
        .collect()
}

/// A mixer with one track holding `clips` dense clips, its retire channel
/// open, and that channel.
pub(super) fn rig(clips: usize) -> (Mixer, Receiver<Retired>) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 512, 1);
    let (retire_tx, retired) = crossbeam_channel::bounded(4 * CLIP_ROOM);
    mixer.retire_into(retire_tx);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    for clip_index in 0..clips {
        tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: clip_index as i64 * 20_000, length_ticks: 20_000 }).unwrap();
        tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index, events: dense() }).unwrap();
    }
    mixer.apply_pending();
    (mixer, retired)
}

/// What `commands` free on the thread that applies them, applied straight
/// to the mix as the callback applies what it drains.
/// The list itself is drained, not dropped, inside: it is the test's, not
/// the callback's, to free.
pub(super) fn frees_applying(mixer: &mut Mixer, mut commands: Vec<MixerCommand>) -> u64 {
    crate::alloc_count::frees_during(|| {
        for command in commands.drain(..) {
            mixer.apply_command(command);
        }
    })
}

/// What `commands` allocate and free on the thread that applies them.
pub(super) fn touched_applying(mixer: &mut Mixer, commands: Vec<MixerCommand>) -> (u64, u64) {
    let mut frees = 0;
    let allocations = crate::alloc_count::allocations_during(|| frees = frees_applying(mixer, commands));
    (allocations, frees)
}

#[test]
fn a_clip_taken_away_frees_nothing_on_the_audio_thread() {
    let (mut mixer, retired) = rig(1);
    let frees = frees_applying(&mut mixer, vec![MixerCommand::RemoveClip { track_id: 0, clip_index: 0 }]);
    assert_eq!(frees, 0, "the clip was freed in the callback");
    assert!(matches!(retired.try_recv(), Ok(Retired::Clip(clip)) if clip.events.len() == 10_000));
}

#[test]
fn an_edit_frees_the_events_it_replaces_off_the_audio_thread() {
    let (mut mixer, retired) = rig(1);
    let edit = MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events: dense() };
    assert_eq!(frees_applying(&mut mixer, vec![edit]), 0, "the old events were freed in the callback");
    assert!(matches!(retired.try_recv(), Ok(Retired::Events(events)) if events.len() == 10_000));
    // An edit for a clip that is not there hands its own events back.
    let stray = MixerCommand::UpdateClip { track_id: 0, clip_index: 9, events: dense() };
    assert_eq!(frees_applying(&mut mixer, vec![stray]), 0);
    assert!(matches!(retired.try_recv(), Ok(Retired::Events(_))));
}

/// A track arrives built — buffers, record list, spare lists — and goes
/// home whole: adding one and removing one allocate and free nothing on
/// the thread that applies them.
#[test]
fn a_track_added_and_removed_allocates_and_frees_nothing_there() {
    let (mut mixer, retired) = rig(0);
    let shape = mixer.track_shape();
    let handle = Arc::new(TrackHandle::new(7, TrackKind::Instrument));
    let install = shape.built(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle });
    assert!(matches!(install, MixerCommand::InstallTrack(_)), "the track was not built before it was sent");
    let spares = mixer.clip_tx.spares();
    assert_eq!(touched_applying(&mut mixer, vec![install]), (0, 0), "installing a track reached the allocator");
    assert_eq!(mixer.clip_tx.spares(), spares + 2, "the track's spare lists did not reach the pool");

    // Given an instrument and a clip, so there is all of a track to free.
    mixer.apply_command(MixerCommand::SetInstrument { track_id: 7, instrument: Box::new(crate::mixer::tests_pressure::silent()) });
    mixer.apply_command(MixerCommand::CreateClip { track_id: 7, start_tick: 0, length_ticks: 20_000 });
    mixer.apply_command(MixerCommand::UpdateClip { track_id: 7, clip_index: 0, events: dense() });
    let _ = retired.try_iter().count();
    let remove = vec![MixerCommand::RemoveTrack { track_id: 7 }];
    assert_eq!(touched_applying(&mut mixer, remove), (0, 0), "removing a track reached the allocator");
    assert!(
        matches!(retired.try_recv(), Ok(Retired::Track(track)) if track.id == 7 && track.instrument.is_some() && track.clips.len() == 1),
        "the track did not go home whole"
    );
}

/// An undo rebuilds a track's clips by taking every one away, top down,
/// and making them again — a busy track's worth in one block.
#[test]
fn an_undo_rebuilding_a_busy_track_frees_and_grows_nothing_there() {
    const CLIPS: usize = 64;
    let (mut mixer, retired) = rig(CLIPS);
    let mut commands: Vec<MixerCommand> =
        (0..CLIPS).rev().map(|clip_index| MixerCommand::RemoveClip { track_id: 0, clip_index }).collect();
    for clip_index in 0..CLIPS {
        commands.push(MixerCommand::CreateClip { track_id: 0, start_tick: clip_index as i64 * 20_000, length_ticks: 20_000 });
        commands.push(MixerCommand::UpdateClip { track_id: 0, clip_index, events: dense() });
    }
    let mut frees = 0;
    let allocations = crate::alloc_count::allocations_during(|| frees = frees_applying(&mut mixer, commands));
    assert_eq!(frees, 0, "the resync freed clips in the callback");
    assert_eq!(allocations, 0, "the resync grew the clip list in the callback");
    assert_eq!(retired.try_iter().filter(|r| matches!(r, Retired::Clip(_))).count(), CLIPS, "a clip fell back to being dropped there");
}
