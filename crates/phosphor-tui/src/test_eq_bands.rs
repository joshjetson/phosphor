//! The EQ's bands that start off — the high-pass at 30 Hz and the
//! low-pass at 18 kHz — answer a player who reaches for them: a turn of a
//! band's shape switches it on in the same undo step, `o` switches it
//! either way, and a control the band's type does not have says so in
//! words. An EQ put in, or loaded from an old song, still changes nothing
//! until a band is touched.

use crossterm::event::KeyCode;

use phosphor_app::state::{FxType, FxView};
use phosphor_dsp::fx::eq::default_natural_params;

use crate::app::App;
use crate::test_mouse::frame;
use crate::test_mouse_controls::fx_app;
use crate::test_support::{press, press_shift};

/// Band `band`'s on switch and frequency, as the open EQ holds them.
fn band(app: &App, band: usize) -> (bool, f32) {
    let params = &app.nav.current_track().unwrap().fx_chain[0].params;
    (params[band * FxView::CONTROLS + 5] >= 0.5, params[band * FxView::CONTROLS + 1])
}

fn steps(app: &App) -> usize {
    app.nav.undo_stack.done().len()
}

fn said(app: &App) -> String {
    app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

/// The panel opens on band 1, the high-pass, off. The first `l` moves its
/// frequency and switches it on — one undo step for both — and `u` puts
/// it back off at 30 Hz.
#[test]
fn turning_an_off_band_switches_it_on_in_one_undo_step() {
    let mut app = fx_app(&[FxType::Eq], false);
    assert_eq!(app.nav.clip_view.fx.band, 0);
    assert_eq!(band(&app, 0), (false, 30.0));
    let before = steps(&app);
    press(&mut app, KeyCode::Char('l'));
    let (on, hz) = band(&app, 0);
    assert!(on && hz > 30.0, "band 1 after l: on {on}, {hz} Hz");
    assert_eq!(steps(&app), before + 1, "the switch and the turn are one step");
    assert!(said(&app).contains("band 1 on"), "said {:?}", said(&app));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(band(&app, 0), (false, 30.0), "undo puts the band back off where it was");
}

/// The same on the face: the frequency knob of the band under the cursor.
#[test]
fn the_face_wakes_the_band_its_knobs_turn() {
    let mut app = fx_app(&[FxType::Eq], true);
    assert!(app.nav.face_here().is_some());
    app.nav.clip_view.fx.band = 7;
    app.nav.clip_view.fx.face_knob = 2;
    press_shift(&mut app, 'H');
    let (on, hz) = band(&app, 7);
    assert!(on && hz < 18_000.0, "band 8 after H on its freq knob: on {on}, {hz} Hz");
}

/// `o` switches the band under the cursor, held or not, on the panel and
/// the face, and on the trim says there is no switch there.
#[test]
fn o_switches_the_band_under_the_cursor() {
    for face in [false, true] {
        let mut app = fx_app(&[FxType::Eq], face);
        press(&mut app, KeyCode::Char('o'));
        assert!(band(&app, 0).0, "o switched band 1 on (face {face})");
        press(&mut app, KeyCode::Char('o'));
        assert!(!band(&app, 0).0, "o switched band 1 off again (face {face})");
    }
    let mut app = fx_app(&[FxType::Eq], false);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('o'));
    assert!(band(&app, 0).0, "o works with the band held");
    app.nav.clip_view.fx.locked = false;
    app.nav.clip_view.fx.band = FxView::TRIM;
    press(&mut app, KeyCode::Char('o'));
    assert!(said(&app).contains("trim has no switch"), "said {:?}", said(&app));
}

/// A high-pass has no gain: turning it changes nothing, wakes nothing and
/// says what shapes the band instead. A shelf's Q the same.
#[test]
fn a_control_the_type_lacks_refuses_with_words() {
    let mut app = fx_app(&[FxType::Eq], false);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.nav.clip_view.fx.control, 2, "on the gain");
    let params = app.nav.current_track().unwrap().fx_chain[0].params.clone();
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.nav.current_track().unwrap().fx_chain[0].params, params, "a high-pass's gain moved");
    assert_eq!(said(&app), "a high-pass has no gain \u{00b7} its freq, Q and slope shape it");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(said(&app), "a low shelf has no Q \u{00b7} its freq, gain and slope shape it");
}

/// Walking the bands, opening the panel and drawing it touch nothing: an
/// EQ as an old song saved it — its high-pass off — stays exactly so until
/// a band is turned.
#[test]
fn looking_at_an_off_band_leaves_it_off() {
    let mut app = fx_app(&[FxType::Eq], false);
    for key in ['j', 'j', 'k', 'k', '8', '1'] {
        press(&mut app, KeyCode::Char(key));
        frame(&mut app);
    }
    press(&mut app, KeyCode::Char('v'));
    frame(&mut app);
    let params = &app.nav.current_track().unwrap().fx_chain[0].params;
    assert_eq!(params.as_slice(), default_natural_params().as_slice(), "looking changed the EQ");
}
