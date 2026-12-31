use super::*;
use crate::sampler::chop::testkit::{boom_bap, chords, frames_with, Drum, Voicing, SR};
use std::path::PathBuf;

fn plan() -> ChopPlan {
    let pcm = Arc::new(boom_bap(SR).0);
    ChopPlan::new(LayerState::from_wav(PathBuf::from("break.wav"), pcm)).unwrap()
}

#[test]
fn a_fresh_plan_cuts_at_the_big_hits_and_lands_from_c2() {
    let plan = plan();
    let (_, hits) = boom_bap(SR);
    let big = hits.iter().filter(|(_, d)| d.contains(&Drum::Kick) || d.contains(&Drum::Snare)).count();
    assert_eq!(plan.cuts().len(), big);
    assert_eq!(SamplerState::pad_label(plan.first), "C2");
    assert_eq!(plan.keys(), Some((plan.first, plan.first + big - 1)));
}

#[test]
fn a_sound_with_no_audio_cannot_be_planned() {
    let mut layer = LayerState::from_wav(PathBuf::from("gone.wav"), Arc::new(boom_bap(SR).0));
    layer.pcm = None;
    assert!(ChopPlan::new(layer).is_none());
}

/// The source's trim is the chop's region: the count-in trimmed off is
/// not chopped back on.
#[test]
fn the_chop_is_taken_from_the_trimmed_region() {
    let pcm = Arc::new(boom_bap(SR).0);
    let (_, hits) = boom_bap(SR);
    let mut layer = LayerState::from_wav(PathBuf::from("break.wav"), pcm);
    let snares = frames_with(&hits, Drum::Snare);
    layer.start_frame = snares[0] as u64 + 2_000;
    let plan = ChopPlan::new(layer).unwrap();
    assert!(plan.cuts().iter().all(|c| c.frame >= plan.region().0));
}

#[test]
fn switching_the_band_to_low_cuts_at_the_kicks() {
    let mut plan = plan();
    plan.band = Band::Low;
    plan.redetect();
    let (_, hits) = boom_bap(SR);
    assert_eq!(plan.cuts().len(), frames_with(&hits, Drum::Kick).len());
}

#[test]
fn a_fit_keeps_the_strongest_and_forgets_itself_when_lifted() {
    let mut plan = plan();
    let all = plan.cuts().len();
    plan.fit = Some(2);
    plan.redetect();
    assert_eq!(plan.cuts().len(), 2);
    assert_eq!(plan.proposed(), all, "the fit lost count of what it thinned");
    plan.fit = None;
    plan.redetect();
    assert_eq!(plan.cuts().len(), all, "lifting the fit did not bring the cuts back");
}

#[test]
fn grid_and_equal_cut_the_region_evenly() {
    let mut plan = plan();
    plan.mode = ChopMode::Grid;
    plan.bars = 1;
    plan.division = Division::Sixteenth;
    plan.redetect();
    assert_eq!(plan.cuts().len(), 16);
    plan.mode = ChopMode::Equal;
    plan.slices = 5;
    plan.redetect();
    assert_eq!(plan.cuts().len(), 5);
    assert_eq!(plan.cuts()[0].frame, plan.region().0);
}

/// The player's hand-work outlives every change of setting.
#[test]
fn a_moved_cut_survives_a_change_of_band_and_of_mode() {
    let mut plan = plan();
    plan.select(1);
    let moved = plan.nudge_cut(480, true).unwrap();
    for (mode, band) in [(ChopMode::Transient, Band::High), (ChopMode::Equal, Band::High)] {
        plan.mode = mode;
        plan.band = band;
        plan.redetect();
        assert!(plan.cuts().iter().any(|c| c.frame == moved && c.pinned), "{mode:?} lost it");
    }
}

#[test]
fn add_cuts_the_selected_slice_in_two_and_remove_joins_it_back() {
    let mut plan = plan();
    let before = plan.cuts().len();
    let (start, end) = plan.selected_slice().unwrap();
    assert!(plan.add_cut());
    assert_eq!(plan.cuts().len(), before + 1);
    let cut = plan.cuts()[plan.selected].frame;
    assert!(cut > start && cut < end && plan.cuts()[plan.selected].pinned);
    assert!(plan.remove_cut());
    assert_eq!(plan.cuts().len(), before);
    while plan.remove_cut() {}
    assert!(plan.cuts().is_empty() && plan.selected_slice().is_none());
    assert!(plan.add_cut(), "an empty plan could not be started by hand");
    assert_eq!(plan.cuts()[0].frame, plan.region().0);
}

#[test]
fn the_cursor_stays_on_a_slice_that_exists() {
    let mut plan = plan();
    plan.select(100);
    assert_eq!(plan.selected, plan.cuts().len() - 1);
    plan.select(-100);
    assert_eq!(plan.selected, 0);
    plan.select(100);
    plan.fit = Some(1);
    plan.redetect();
    assert_eq!(plan.selected, 0, "a fit left the cursor on a slice it removed");
}

/// Chopping a slice that sits on C2 must not start on top of it.
#[test]
fn placing_starts_at_c2_and_steps_past_whatever_is_in_the_way() {
    let mut plan = plan();
    let count = plan.cuts().len();
    let mut state = SamplerState::new();
    plan.place(&state);
    assert_eq!(SamplerState::pad_label(plan.first), "C2");
    state.add_wav_layer(plan.first + 1, PathBuf::from("x.wav"), Arc::clone(plan.pcm())).unwrap();
    plan.place(&state);
    assert_eq!(plan.first, SamplerState::pad_of_note(DEFAULT_FIRST_NOTE).unwrap() + 2);
    assert!(plan.refusal(&state).is_none());
    // Nowhere free for the run: it stays where it was and says why.
    for pad in (0..NUM_PADS).step_by(count.max(2) - 1) {
        let _ = state.add_wav_layer(pad, PathBuf::from("x.wav"), Arc::clone(plan.pcm()));
    }
    plan.place(&state);
    assert!(plan.refusal(&state).is_some());
}

#[test]
fn it_lands_what_it_shows_and_refuses_what_the_kit_will_not_take() {
    let plan = plan();
    let mut state = SamplerState::new();
    assert!(plan.refusal(&state).is_none());
    let landing = plan.land(&mut state).unwrap();
    assert_eq!(landing.count, plan.cuts().len());
    assert!(plan.refusal(&state).unwrap().contains("already hold sounds"));
}

/// The pitch listen hears a progression held legato, which the level
/// detector cannot: every chord a slice.
#[test]
fn the_pitch_listen_cuts_a_legato_progression_at_its_chords() {
    let (pcm, changes) = chords(SR, Voicing::Legato);
    let mut plan = ChopPlan::new(LayerState::from_wav(PathBuf::from("pads.wav"), Arc::new(pcm))).unwrap();
    plan.band = Band::Pitch;
    plan.redetect();
    assert_eq!(plan.cuts().len(), changes.len(), "{:?}", plan.cuts());
}

/// A shortest slice longer than the gap between hits folds the later hit
/// into the slice before; setting it back brings it out again.
#[test]
fn the_shortest_slice_folds_close_hits_into_the_one_before() {
    let mut plan = plan();
    plan.sensitivity = 1.0;
    plan.redetect();
    let all = plan.cuts().len();
    plan.shortest = Shortest::Beat;
    plan.set_tempo(90.0);
    plan.redetect();
    let beat = Shortest::Beat.frames(SR, 90.0);
    assert!(plan.cuts().len() < all, "a beat's shortest kept every sixteenth");
    assert!(plan.slices().iter().take(plan.cuts().len() - 1).all(|(a, b)| b - a >= beat));
    plan.shortest = Shortest::default();
    plan.redetect();
    assert_eq!(plan.cuts().len(), all);
}

/// A long recording is not read on the spot: the plan waits for its band,
/// keeps the cuts it had, and takes the band when it is handed over — or
/// goes back to the band it heard when the listening is stopped.
#[test]
fn a_long_recording_waits_for_its_band_to_be_read() {
    let (one, _) = boom_bap(SR);
    let mut data = Vec::new();
    while data.len() < (SR * (listen::LONG_SECONDS + 5.0)) as usize {
        data.extend_from_slice(&one.data);
    }
    let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: SR });
    let mut plan = ChopPlan::new(LayerState::from_wav(PathBuf::from("song.wav"), Arc::clone(&pcm))).unwrap();
    assert_eq!(plan.waiting(), Some(Band::Full), "a long recording was read on the spot");
    assert!(plan.cuts().is_empty());
    assert!(!plan.clone().stop_waiting(), "with nothing heard yet there is nothing to go back to");
    let full = Curve::read(&pcm, plan.region(), Band::Full, &mut |_| true).unwrap();
    plan.install(Band::Full, full);
    assert_eq!(plan.waiting(), None);
    let heard = plan.cuts().len();
    assert!(heard > 20, "{heard}");
    plan.band = Band::Low;
    plan.redetect();
    assert_eq!(plan.waiting(), Some(Band::Low));
    assert_eq!(plan.cuts().len(), heard, "waiting threw the cuts away");
    assert!(plan.stop_waiting());
    assert_eq!((plan.band, plan.waiting()), (Band::Full, None));
}
