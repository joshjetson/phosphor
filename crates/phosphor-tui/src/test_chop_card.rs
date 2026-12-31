//! The chop screen as auto chop's settings card: Enter lands from any
//! setting, the pitch listen and the shortest slice are rows, a long
//! recording is listened to off the screen's thread with Esc to stop it,
//! and the card scrolls to keep its cursor in a 60x16 terminal.

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crossterm::event::KeyCode;
    use phosphor_app::sampler::chop::Band;

    use crate::app::App;
    use crate::test_chop::tests::{chop, flash, load_typed, loaded, pad_of, sampler, scratch, to_row};
    use crate::test_support::{press, screen};

    /// On a setting, Enter lands the chop as one undo step; on the cuts
    /// row it holds the cut, as before.
    #[test]
    fn enter_on_a_setting_lands_and_on_the_cuts_row_holds() {
        let dir = scratch("card-enter");
        let mut app = loaded(&dir);
        press(&mut app, KeyCode::Char('c'));
        press(&mut app, KeyCode::Enter);
        assert!(chop(&app).held, "enter on the cuts row did not hold the cut");
        press(&mut app, KeyCode::Esc);
        to_row(&mut app, "feel");
        assert!(screen(&app, 120, 40).contains("enter lands them on C2"), "the landing line does not say enter lands");
        let steps = app.nav.undo_stack.done().len();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.chop_here().is_none(), "enter on a setting did not land the chop");
        assert!(!sampler(&app).pads[pad_of(36)].layers.is_empty(), "nothing landed on C2");
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1);
    }

    /// The listen row walks to the pitch listen, and the shortest row
    /// folds hits closer than it into the slice before.
    #[test]
    fn the_pitch_listen_and_the_shortest_slice_are_rows() {
        let dir = scratch("card-rows");
        let mut app = loaded(&dir);
        press(&mut app, KeyCode::Char('c'));
        to_row(&mut app, "listen");
        for _ in 0..4 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(chop(&app).plan.band, Band::Pitch);
        assert!(screen(&app, 120, 40).contains("pitch \u{b7} chord changes"));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        let all = chop(&app).plan.cuts().len();
        to_row(&mut app, "shortest");
        // A beat at 120: half a second, more than the hits' 250 ms apart.
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Char('L'));
        assert!(flash(&app).starts_with("shortest a beat"), "{}", flash(&app));
        assert!(chop(&app).plan.cuts().len() < all, "a beat's shortest kept every hit");
    }

    /// A recording too long to read between two key presses: the screen
    /// waits on it while a thread reads it, says how far it has got, and
    /// the cuts arrive when it is done. On a first listening Esc leaves
    /// with nothing changed.
    #[test]
    fn a_long_recording_is_listened_to_off_the_screen() {
        let dir = scratch("card-long");
        let wav = dir.join("song.wav");
        write_long(&wav, 40);
        let mut app = loaded(&dir);
        load_typed(&mut app, &wav.display().to_string());
        app.nav.clip_view.sampler.layer = 1;
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(chop(&app).plan.waiting(), Some(Band::Full), "a long recording was read on the screen's thread");
        assert!(app.chop_listening.is_some(), "no listening was started");
        // Enter refuses while it listens: there is nothing to land yet.
        to_row(&mut app, "feel");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.chop_here().is_some() && flash(&app).contains("still listening"), "{}", flash(&app));
        settle(&mut app);
        assert_eq!(chop(&app).plan.waiting(), None);
        assert!(chop(&app).plan.cuts().len() > 20, "the cuts did not arrive: {}", chop(&app).plan.cuts().len());

        // Again, stopped this time: nothing heard, nothing changed.
        press(&mut app, KeyCode::Esc);
        let layers = |app: &App| sampler(app).pads.iter().map(|p| p.layers.len()).sum::<usize>();
        let (before, steps) = (layers(&app), app.nav.undo_stack.done().len());
        press(&mut app, KeyCode::Char('c'));
        assert!(app.chop_listening.is_some());
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.chop_here().is_none(), "esc on a first listening did not leave");
        assert!(app.chop_listening.is_none());
        assert_eq!((layers(&app), app.nav.undo_stack.done().len()), (before, steps), "esc changed something");
    }

    /// The card on the smallest terminal: the cursor's row is always on it.
    #[test]
    fn the_card_scrolls_to_keep_its_cursor_at_sixty_by_sixteen() {
        let dir = scratch("card-small");
        let mut app = loaded(&dir);
        press(&mut app, KeyCode::Char('c'));
        for label in ["cuts", "listen", "shortest", "feel", "clip"] {
            to_row(&mut app, label);
            let shown = screen(&app, 60, 16);
            assert!(shown.contains(&format!("\u{25B8} {label}")), "{label} is not on the 60x16 card:\n{shown}");
        }
    }

    /// The listening's thread, waited on: polled as the frame loop polls it
    /// until the band is handed over.
    fn settle(app: &mut App) {
        for _ in 0..4_000 {
            if app.chop_listening.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll_chop_listening();
        }
        panic!("the listening never finished");
    }

    /// `seconds` of a hit every quarter second — far past what is read on
    /// the screen's thread.
    fn write_long(path: &Path, seconds: usize) {
        let rate = 48_000;
        let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let every = rate as usize / 4;
        for i in 0..rate as usize * seconds {
            let t = (i % every) as f32 / rate as f32;
            w.write_sample(0.8 * (std::f32::consts::TAU * 1_000.0 * t).sin() * (-t / 0.05).exp()).unwrap();
        }
        w.finalize().unwrap();
    }
}
