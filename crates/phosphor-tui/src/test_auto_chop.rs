//! Auto chop's three ways in, driven through the real App: an audio clip,
//! a clip of notes played through its synth, and a recording picked from a
//! Drum Rack or a sampler — each landing on a sampler's keys, with a clip
//! that replays the part over the clip it came from. One undo takes it all
//! back; the replay sounds as the part did; a save keeps it.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::bounce::{Purpose, Render};
    use phosphor_app::render::Progress;
    use phosphor_app::sampler::chop::plan::ChopMode;
    use phosphor_app::sampler::chop::played::SameChord;
    use phosphor_app::sampler::SamplerState;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_chop::tests::{chop, scratch, to_row};
    use crate::test_support::{press, press_ctrl, press_shift};

    pub(crate) const RATE: u32 = 48_000;

    /// A bar at 120: four beats, two seconds, 96,000 frames.
    pub(crate) const BAR: usize = RATE as usize * 2;

    pub(crate) fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false)
    }

    /// A hit: a 1 kHz tone over a 60 Hz thump, dying away.
    fn hit(t: f32, gain: f32) -> f32 {
        let tone = (std::f32::consts::TAU * 1_000.0 * t).sin() * (-t / 0.04).exp();
        let thump = (std::f32::consts::TAU * 60.0 * t).sin() * (-t / 0.12).exp();
        gain * (0.5 * tone + 0.5 * thump)
    }

    /// Two bars of a loop: a hit on every beat, the backbeats softer.
    pub(crate) fn loop_pcm() -> Arc<SamplePcm> {
        let beat = BAR / 4;
        let data = (0..2 * BAR)
            .map(|i| {
                let at = i % beat;
                let gain = if (i / beat) % 2 == 1 { 0.4 } else { 0.8 };
                hit(at as f32 / RATE as f32, gain)
            })
            .collect();
        Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 })
    }

    /// An audio track called drums with the loop as a clip at bar 2, the
    /// clip under the cursor.
    pub(crate) fn audio_song() -> (App, usize) {
        let mut app = app();
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.is_audio()).unwrap();
        app.nav.tracks[index].name = "drums".into();
        let take = AudioTake { path: "loop.wav".into(), pcm: Some(loop_pcm()), skip: 0 };
        app.nav.tracks[index].clips = vec![Clip::of_audio(3840, 2 * 3840, AudioClip::of_take(take))];
        app.resync_track_clips_to_audio(index, 1);
        on_clip(&mut app, index);
        (app, index)
    }

    pub(crate) fn on_clip(app: &mut App, index: usize) {
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = index;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
    }

    /// Track `index` rendered alone from its first clip, as a bounce
    /// renders it.
    pub(crate) fn alone(app: &App, index: usize) -> Arc<SamplePcm> {
        let render = Render::new(&app.nav.tracks, index, None, (&app.nav.tempo, &app.nav.chord_map), RATE, Purpose::Bounce).unwrap();
        render.audio(&Progress::default(), "").unwrap().0
    }

    /// A tick at 120 BPM, in frames: where a replayed note can sit.
    pub(crate) const TICK: usize = RATE as usize / 2 / 960 + 1;

    /// How closely `b` replays `a`, hit by hit: 150 ms of each hit starting
    /// at `hits` (frames from the first clip), matched at the best offset
    /// within a tick — the worst likeness (1.0 is the same shape), the
    /// worst offset in frames, and the level of `b` over `a` in dB.
    pub(crate) fn replays(a: &SamplePcm, b: &SamplePcm, hits: &[usize]) -> (f32, usize, f32) {
        let mono = |p: &SamplePcm| -> Vec<f32> {
            let ch = usize::from(p.channels.max(1));
            p.data.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect()
        };
        let (x, y) = (mono(a), mono(b));
        let span = RATE as usize * 3 / 20;
        let (mut worst, mut off, mut px, mut py) = (1.0f32, 0usize, 0.0f32, 0.0f32);
        for &hit in hits {
            let from = hit + 2 * TICK;
            let window = |v: &[f32], at: usize| -> Vec<f32> { v[at.min(v.len())..(at + span).min(v.len())].to_vec() };
            let reference = window(&x, from);
            let best = (0..=2 * TICK)
                .map(|shift| {
                    let other = window(&y, from + shift - TICK);
                    let n = reference.len().min(other.len());
                    let dot: f32 = reference[..n].iter().zip(&other[..n]).map(|(p, q)| p * q).sum();
                    let norm = |v: &[f32]| v[..n].iter().map(|s| s * s).sum::<f32>();
                    (shift.abs_diff(TICK), dot / (norm(&reference) * norm(&other)).sqrt().max(1e-12), norm(&other))
                })
                .max_by(|p, q| p.1.total_cmp(&q.1))
                .unwrap_or((0, 0.0, 0.0));
            worst = worst.min(best.1);
            off = off.max(best.0);
            px += reference.iter().map(|s| s * s).sum::<f32>();
            py += best.2;
        }
        (worst, off, 10.0 * (py / px.max(1e-12)).log10())
    }

    /// `C` on an audio clip, Enter on a setting: the slices on a new
    /// sampler from C2, a clip over the audio clip replaying them, the
    /// chopped clip off the drums — one undo step, which takes it all back
    /// and puts the clip back. The replay sounds as the clip did.
    #[test]
    fn an_audio_clip_is_chopped_and_replayed_over_itself() {
        let (mut app, index) = audio_song();
        let (tracks, steps) = (app.nav.tracks.len(), app.nav.undo_stack.done().len());
        let clip = app.nav.tracks[index].clips[0].clone();
        let part = alone(&app, index);
        press_shift(&mut app, 'C');
        // The cursor starts on the cuts row, where Enter holds a cut.
        assert!(app.live_status().unwrap_or_default().ends_with("c lands it"), "{:?}", app.live_status());
        assert!(chop(&app).plan.clip, "the replay clip is not on by default from the timeline");
        assert_eq!(chop(&app).plan.cuts().len(), 8, "a loop of eight hits");
        to_row(&mut app, "mode");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.chop_here().is_none(), "enter on a setting did not land it");
        assert_eq!(app.nav.tracks.len(), tracks + 1);
        let made = &app.nav.tracks[index + 1];
        assert_eq!(made.name, "drums-ch");
        let sampler = made.sampler.as_deref().unwrap();
        let c2 = SamplerState::pad_of_note(36).unwrap();
        assert!((c2..c2 + 8).all(|p| !sampler.pads[p].layers.is_empty()), "the slices are not on C2 up");
        assert_eq!(made.clips.len(), 1, "no replay clip");
        let replay = &made.clips[0];
        assert_eq!((replay.start_tick, replay.length_ticks), (3840, 2 * 3840), "the replay is not over the clip");
        assert_eq!(replay.notes.len(), 8);
        assert!(!app.nav.tracks[index].muted, "the drums were muted whole");
        assert!(app.nav.tracks[index].clips.is_empty(), "the chopped clip still plays");
        assert!(app.live_status().unwrap_or_default().contains("came off drums"), "{:?}", app.live_status());
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "not one undo step");

        // Render equals the part: hit by hit, the sampler replaying the
        // slices over the clip is the clip — to within a tick, where the
        // replay's notes sit, and the slices' 2 ms edge fades.
        let hits: Vec<usize> = (0..8).map(|k| k * BAR / 4).collect();
        let (shape, lag, level) = replays(&part, &alone(&app, index + 1), &hits);
        assert!(shape > 0.98, "the replay is not the clip: likeness {shape}");
        assert!(lag <= TICK, "a hit replays {lag} frames off");
        assert!(level.abs() < 0.5, "the replay is {level:.2} dB off the clip");

        app.perform_undo();
        assert_eq!(app.nav.tracks.len(), tracks, "u left the sampler");
        let back = &app.nav.tracks[index].clips;
        assert_eq!(back.len(), 1, "u did not put the clip back");
        assert_eq!((back[0].start_tick, back[0].length_ticks), (clip.start_tick, clip.length_ticks));
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tracks.len(), tracks + 1, "redo did not bring the chop back");
        assert!(app.nav.tracks[index].clips.is_empty());
        assert_eq!(app.nav.tracks[index + 1].clips[0].notes.len(), 8);
    }

    /// The song as the speakers hear it, sends and returns and all.
    fn mix(app: &App) -> Vec<f32> {
        use phosphor_app::render::{self, Song, Span};
        let end = app.nav.tracks.iter().flat_map(|t| t.clips.iter().map(Clip::end_tick)).max().unwrap_or(0);
        let mut out = Vec::new();
        render::render(&Song::of(&app.nav), Span { start: 0, end, tail: false }, RATE, 1, &Progress::default(), |b| {
            out.extend(b.chunks(2).map(|f| 0.5 * (f[0] + f[1])));
            Ok(())
        })
        .unwrap();
        out
    }

    /// The level of `a..b` of `mix` in dB.
    fn level(mix: &[f32], (a, b): (usize, usize)) -> f32 {
        let part = &mix[a.min(mix.len())..b.min(mix.len())];
        10.0 * (part.iter().map(|s| s * s).sum::<f32>() / part.len().max(1) as f32).max(1e-12).log10()
    }

    /// The drums with a second clip later on, a saturator in their chain
    /// and send A up: chopping the first clip leaves the second playing, and
    /// the song sounds as it did — the chopped bars through the same chain
    /// and send, the rest untouched — within a quarter of a dB.
    #[test]
    fn a_chop_sounds_as_the_part_did_through_its_effects_and_sends() {
        let (mut app, index) = audio_song();
        let take = AudioTake { path: "loop.wav".into(), pcm: Some(loop_pcm()), skip: 0 };
        app.nav.tracks[index].clips.push(Clip::of_audio(6 * 3840, 2 * 3840, AudioClip::of_take(take)));
        app.resync_track_clips_to_audio(index, 1);
        let mut drive = FxInstance::new(FxType::Saturator, phosphor_app::fx::default_params(FxType::Saturator));
        drive.params[phosphor_dsp::fx::saturator::PARAM_DRIVE] = 1.0;
        app.apply_fx_slice(index, &[drive]);
        app.nav.tracks[index].sends[0] = 0.5;
        app.nav.tracks[index].volume = 0.7;
        app.sync_routing(index);
        app.nav.tracks[index].sync_to_audio();
        let before = mix(&app);
        press_shift(&mut app, 'C');
        to_row(&mut app, "mode");
        press(&mut app, KeyCode::Enter);
        let made = &app.nav.tracks[index + 1];
        assert_eq!(made.fx_chain.len(), 1, "the sampler did not take the drums' chain");
        assert_eq!((made.sends[0], made.volume), (0.5, 0.7), "the sampler did not take the drums' strip");
        assert_eq!(app.nav.tracks[index].clips.len(), 1, "the drums' other clip went too");
        let after = mix(&app);
        let (chopped, kept) = ((BAR, 3 * BAR), (6 * BAR, 8 * BAR));
        for (what, span) in [("the chopped bars", chopped), ("the drums' other clip", kept)] {
            let (was, is) = (level(&before, span), level(&after, span));
            assert!((was - is).abs() < 0.25, "{what}: {was:.2} dB before, {is:.2} dB after");
        }
    }

    /// A save while the chop screen is still open leaves the sampler made
    /// for it out of the file: it is nothing yet.
    #[test]
    fn a_save_mid_chop_writes_no_empty_sampler() {
        let dir = scratch("auto-mid-save");
        let (mut app, _) = audio_song();
        press_shift(&mut app, 'C');
        assert!(app.nav.tracks.iter().any(|t| t.name == "drums-ch"));
        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        let mut again = self::app();
        again.do_load(&path.display().to_string());
        assert!(again.nav.tracks.iter().all(|t| t.name != "drums-ch"), "an empty sampler was saved");
        assert!(again.nav.tracks.iter().any(|t| t.name == "drums"));
        // Landed, it is saved like any track.
        to_row(&mut app, "mode");
        press(&mut app, KeyCode::Enter);
        assert!(app.do_save(&path.display().to_string()));
        let mut third = self::app();
        third.do_load(&path.display().to_string());
        assert!(third.nav.tracks.iter().any(|t| t.name == "drums-ch"), "the landed chop was not saved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The chop and its replay outlive a save and an open.
    #[test]
    fn a_chop_of_a_clip_survives_a_save() {
        let dir = scratch("auto-save");
        let (mut app, index) = audio_song();
        press_shift(&mut app, 'C');
        to_row(&mut app, "mode");
        press(&mut app, KeyCode::Enter);
        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        let mut again = self::app();
        again.do_load(&path.display().to_string());
        let made = again.nav.tracks.iter().find(|t| t.name == "drums-ch").expect("the chop did not survive a save");
        let sampler = made.sampler.as_deref().unwrap();
        let held = sampler.pads.iter().filter(|p| p.layers.iter().any(|l| l.pcm.is_some())).count();
        assert_eq!(held, 8, "the slices did not load");
        assert_eq!(made.clips[0].notes.len(), 8, "the replay lost notes");
        assert!(again.nav.tracks[index].clips.is_empty(), "the chopped clip came back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A synth with C, F, C, G held a bar each, the clip under the cursor.
    fn chord_song() -> (App, usize) {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let index = app.nav.track_cursor;
        app.nav.tracks[index].name = "keys".into();
        let chords: [[u8; 3]; 4] = [[60, 64, 67], [60, 65, 69], [60, 64, 67], [59, 62, 67]];
        let notes = chords
            .iter()
            .enumerate()
            .flat_map(|(bar, chord)| chord.iter().map(move |&n| NoteSnapshot::new(n, 100, bar as i64 * 3840, 3600)))
            .collect();
        app.nav.tracks[index].clips = vec![Clip::of_notes(0, 4 * 3840, notes)];
        app.resync_track_clips_to_audio(index, 0);
        on_clip(&mut app, index);
        (app, index)
    }

    /// As the main loop would: poll until the clip has been played.
    fn wait_render(app: &mut App) {
        for _ in 0..8_000 {
            app.poll_note_render();
            if app.note_render.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the clip was never played");
    }

    /// `C` on a clip of notes plays it through the synth, then cuts it
    /// where its chords began: four chords, the C played twice on one key.
    /// The replay strikes C, F, C, G on three keys over the clip, and the
    /// sampler playing it sounds as the synth did.
    #[test]
    fn a_clip_of_chords_is_played_and_chopped_where_its_chords_begin() {
        let (mut app, index) = chord_song();
        let synth = alone(&app, index);
        press_shift(&mut app, 'C');
        assert!(app.note_render.is_some(), "C on a clip of notes did not play it");
        assert!(app.live_status().unwrap_or_default().starts_with("playing keys through"), "{:?}", app.live_status());
        wait_render(&mut app);
        let plan = &chop(&app).plan;
        assert_eq!(plan.mode, ChopMode::AsPlayed);
        assert_eq!(plan.cuts().len(), 4, "{:?}", plan.cuts());
        assert_eq!(plan.slice_keys(), vec![0, 1, 0, 2], "the second C is not on the first's key");
        assert_eq!(plan.keys_label(), "C2\u{2013}D2");
        to_row(&mut app, "feel");
        press(&mut app, KeyCode::Enter);
        let made = &app.nav.tracks[index + 1];
        assert_eq!(made.name, "keys-ch");
        let keys: Vec<u8> = made.clips[0].notes.iter().map(|n| n.note).collect();
        assert_eq!(keys, vec![36, 37, 36, 38]);
        assert!(app.nav.tracks[index].clips.is_empty(), "the chords still play on the synth");
        // F and G are their own takes, replayed exactly. The two Cs share a
        // key holding the longer of their takes: one C is its own take, the
        // other the same chord from the other bar — not the same waves, nor
        // quite the same level, as the synth's oscillators and envelopes
        // run on between the bars.
        let sampler = alone(&app, index + 1);
        let (shape, lag, level) = replays(&synth, &sampler, &[BAR, 3 * BAR]);
        assert!(shape > 0.98 && lag <= TICK, "F and G are not their takes: likeness {shape}, {lag} frames off");
        assert!(level.abs() < 0.5, "{level:.2} dB off");
        let cs: Vec<(f32, f32)> = [0, 2 * BAR].iter().map(|&c| { let (s, _, l) = replays(&synth, &sampler, &[c]); (s, l) }).collect();
        assert!(cs.iter().any(|&(s, _)| s > 0.98), "neither C is its own take: {cs:?}");
        assert!(cs.iter().all(|&(_, l)| l.abs() < 6.0), "a C did not sound: {cs:?}");
    }

    /// Each chord its own key: the replay is the render, slice for slice —
    /// with a delay in the synth's chain, which the slices are cut before
    /// and the sampler plays live, as the synth did.
    #[test]
    fn each_chord_its_own_key_replays_the_render_exactly() {
        let (mut app, index) = chord_song();
        let echo = FxInstance::new(FxType::Delay, phosphor_app::fx::default_params(FxType::Delay));
        app.apply_fx_slice(index, &[echo]);
        let part = alone(&app, index);
        press_shift(&mut app, 'C');
        wait_render(&mut app);
        to_row(&mut app, "same chord");
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(chop(&app).plan.same, SameChord::EachOwn);
        assert_eq!(chop(&app).plan.keys_label(), "C2\u{2013}D#2");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[index + 1].fx_chain.len(), 1, "the sampler did not take the delay");
        let hits: Vec<usize> = (0..4).map(|bar| bar * BAR).collect();
        let (shape, lag, level) = replays(&part, &alone(&app, index + 1), &hits);
        // Each replayed note sits on the nearest tick, up to half a
        // millisecond from where its slice was cut, and a later chord's
        // window holds the echoes of the earlier ones, each off by its own
        // fraction of a tick: the shape is a little less alike as the
        // echoes pile up. The level, chord by chord, is the same.
        let sampler = alone(&app, index + 1);
        assert!(shape > 0.94, "the replay is not the render: likeness {shape}");
        assert!(lag <= TICK, "a chord replays {lag} frames off");
        for &hit in &hits {
            let (_, _, level) = replays(&part, &sampler, &[hit]);
            assert!(level.abs() < 0.5, "the chord at {hit} is {level:.2} dB off");
        }
        assert!(level.abs() < 0.25, "{level:.2} dB off");
    }

    /// A clip pushed 40 ms late by its groove is cut where its chords are
    /// heard, not where they are drawn: each cut a pre-roll ahead of the
    /// chord as it sounds.
    #[test]
    fn a_grooved_clip_is_cut_where_its_chords_are_heard() {
        let (mut app, index) = chord_song();
        app.nav.tracks[index].clips[0].groove = Some(phosphor_core::groove::Groove { swing: 50, step: 480, push_ms: 40 });
        app.resync_track_clips_to_audio(index, 1);
        press_shift(&mut app, 'C');
        wait_render(&mut app);
        let plan = &chop(&app).plan;
        assert_eq!(plan.mode, ChopMode::AsPlayed);
        let late = RATE as u64 * 40 / 1000;
        for (bar, cut) in plan.cuts().iter().enumerate() {
            let heard = bar as u64 * BAR as u64 + late;
            assert!(cut.frame <= heard && heard - cut.frame < RATE as u64 / 200, "chord {bar} heard at {heard}, cut at {}", cut.frame);
        }
    }

    /// An arp plays other notes at other times than the clip holds: the
    /// render is listened to for its cuts instead of read from the clip.
    #[test]
    fn a_clip_through_an_arp_is_listened_to() {
        let (mut app, index) = chord_song();
        app.nav.tracks[index].midi_fx.push(MidiFxInstance::new(MidiFxType::Arp));
        press_shift(&mut app, 'C');
        wait_render(&mut app);
        assert_ne!(chop(&app).plan.mode, ChopMode::AsPlayed, "the arp's notes were taken as the clip's");
    }

    /// Esc while the clip plays stops it, with nothing made.
    #[test]
    fn esc_stops_the_render_and_nothing_is_made() {
        let (mut app, _) = chord_song();
        let (tracks, steps) = (app.nav.tracks.len(), app.nav.undo_stack.done().len());
        press_shift(&mut app, 'C');
        press(&mut app, KeyCode::Esc);
        wait_render(&mut app);
        assert!(app.nav.sampler_chop.is_none(), "the chop opened after esc");
        assert_eq!((app.nav.tracks.len(), app.nav.undo_stack.done().len()), (tracks, steps));
    }

    /// `seconds` of a hit every quarter second, written as a wav.
    pub(crate) fn write_hits(path: &Path, hits: usize) {
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let every = RATE as usize / 4;
        for i in 0..every * hits {
            w.write_sample(hit((i % every) as f32 / RATE as f32, 0.8)).unwrap();
        }
        w.finalize().unwrap();
    }

    /// A Drum Rack with no clip: auto chop picks a recording, and lands it
    /// on a new sampler's pads under the rack.
    #[test]
    fn a_drum_rack_chops_a_recording_onto_a_new_sampler() {
        let dir = scratch("auto-rack");
        let wav = dir.join("hits.wav");
        write_hits(&wav, 6);
        let mut app = app();
        app.create_instrument_track(InstrumentType::DrumRack);
        let rack = app.nav.track_cursor;
        app.nav.fx_menu.point_at(phosphor_app::state::fx_browser::Entry::Process(phosphor_app::state::fx_browser::Process::AutoChop));
        app.fx_menu_choose();
        assert!(app.nav.file_picker.open, "auto chop on a rack did not open the picker");
        app.nav.file_picker.close();
        app.do_chop_file(&wav.display().to_string());
        assert_eq!(app.nav.tracks[rack + 1].instrument_type, Some(InstrumentType::Sampler));
        assert_eq!(chop(&app).plan.cuts().len(), 6);
        to_row(&mut app, "mode");
        press(&mut app, KeyCode::Enter);
        let held = app.nav.tracks[rack + 1].sampler.as_deref().unwrap().sounding_pads().len();
        assert_eq!(held, 6);
        app.perform_undo();
        assert_eq!(app.nav.tracks[rack + 1..].iter().filter(|t| t.sampler.is_some()).count(), 0, "u left the sampler");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a sampler, twenty hits fitted to sixteen land on the sixteen pads
    /// C2 to D#3 — an MPC's and the Deck's.
    #[test]
    fn a_sampler_chop_fits_sixteen_pads() {
        let dir = scratch("auto-pads");
        let wav = dir.join("hits.wav");
        write_hits(&wav, 20);
        let mut app = app();
        app.create_instrument_track(InstrumentType::Sampler);
        app.nav.focused_pane = Pane::ClipView;
        app.do_chop_file(&wav.display().to_string());
        assert_eq!(chop(&app).plan.cuts().len(), 20);
        to_row(&mut app, "fit");
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('h'));
        }
        assert_eq!(chop(&app).plan.keys_label(), "C2\u{2013}D#3");
        assert!(crate::test_support::screen(&app, 120, 40).contains("16 pads"));
        press(&mut app, KeyCode::Enter);
        let pads = app.nav.tracks[app.nav.track_cursor].sampler.as_deref().unwrap().sounding_pads();
        let c2 = SamplerState::pad_of_note(36).unwrap();
        assert_eq!(pads, (c2..c2 + 16).collect::<Vec<_>>());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
