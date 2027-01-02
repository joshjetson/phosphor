//! The Dream Synth's follow-ups, driven as a player drives them: an undo
//! that finds its bank deleted elsewhere, a patch starred and played from
//! the favourites and the library, a layer's own effects and sends in the
//! track's rack, and a layer that holds.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::dream::column::Column;
    use phosphor_app::dream::library::Library;
    use phosphor_app::favourites::Favourites;
    use phosphor_app::sound_ref::SoundRef;
    use phosphor_app::state::dream_panel::Row;
    use phosphor_app::state::fx_browser::Entry;
    use phosphor_core::mixer::MixerCommand;

    use crate::app::App;
    use crate::state::*;
    use crate::test_dream::tests::{add_layer, bank_and_patch, dream_track, flash, patch, Computer};
    use crate::test_support::{pick_fx, press, screen};

    /// A run with a favourites file of the test's own beside its library.
    fn run(computer: &Computer) -> App {
        let mut app = computer.run();
        app.nav.instrument_modal.prefs.favourites = Favourites::load(Some(computer.dir.join("favourites.json")));
        app
    }

    /// A Dream track on a patch of one Juno-60 layer, the cursor on the
    /// layer's row.
    fn one_layer(app: &mut App) -> usize {
        let idx = dream_track(app);
        bank_and_patch(app);
        press(app, KeyCode::Char('j'));
        add_layer(app, InstrumentType::Juno60);
        app.nav.dream.row = Row::Layer(0);
        idx
    }

    /// The owner's case: a patch deleted here, then its whole bank deleted
    /// in another Phosphor. The undo puts the patch back — its bank made
    /// again for it — and says so plainly.
    #[test]
    fn undo_brings_back_the_bank_a_patch_was_in() {
        let computer = Computer::new("bank-gone");
        let mut app = run(&computer);
        let idx = one_layer(&mut app);
        let id = patch(&app, idx).id;
        app.nav.dream.row = Row::Patch;
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert!(Library::load(Some(computer.dir.join("dream.json"))).patch(&id).is_none());
        // Elsewhere: the bank goes.
        let mut other = Library::load(Some(computer.dir.join("dream.json")));
        other.edit(|banks| banks.clear());
        press(&mut app, KeyCode::Char('u'));
        let back = Library::load(Some(computer.dir.join("dream.json")));
        assert_eq!(back.banks().len(), 1, "the bank was not made again");
        assert_eq!(back.banks()[0].name, "bank 1");
        assert!(back.patch(&id).is_some(), "the patch was lost");
        assert!(flash(&app).contains("back in 'bank 1'") && flash(&app).contains("made again"), "{}", flash(&app));
        assert_eq!(patch(&app, idx).id, id, "the song's copy is not back");
    }

    /// `*` on the patch row stars it; the favourites list it under the
    /// Dream Synth; Enter there loads it onto the Dream track, and from
    /// another track adds a Dream track playing it. The library finds it.
    #[test]
    fn a_dream_patch_is_starred_and_played_from_the_favourites() {
        let computer = Computer::new("stars");
        let mut app = run(&computer);
        let idx = one_layer(&mut app);
        let starred = patch(&app, idx);
        app.nav.dream.row = Row::Patch;
        press(&mut app, KeyCode::Char('*'));
        assert!(app.nav.favourites().contains(&SoundRef::dream(&starred)), "{}", flash(&app));
        assert!(screen(&app, 140, 40).contains("\u{2605}"), "the patch row shows no star");
        // A second patch on the track, then the favourite brings the first.
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Enter);
        assert_ne!(patch(&app, idx).id, starred.id);
        app.open_favourites();
        let entry = app.nav.favourites_view.selected().cloned().expect("the star is listed");
        assert_eq!(entry.name, starred.name);
        assert!(!entry.missing);
        press(&mut app, KeyCode::Enter);
        assert_eq!(patch(&app, idx).id, starred.id, "Enter did not load the starred patch");
        press(&mut app, KeyCode::Esc);
        // From another track: a Dream track is added, playing it.
        app.add_pick(phosphor_app::state::add_browser::Pick::instrument(InstrumentType::Juno60));
        let before = app.nav.tracks.len();
        app.open_favourites();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks.len(), before + 1);
        let added = app.nav.track_cursor;
        assert_eq!(patch(&app, added).id, starred.id);
        // The library lists it, with its star.
        app.open_library("split");
        app.open_library(&starred.name);
        let found = app.nav.library.selected().cloned().expect("the library did not find the patch");
        assert_eq!(found.sound, Some(SoundRef::dream(&starred)));
        // A song-only patch cannot be starred, and says why.
        let mut copy = patch(&app, added);
        copy.id = "not-in-the-library".into();
        app.nav.tracks[added].dream.as_mut().unwrap().patch = Some(copy);
        app.nav.dream.row = Row::Patch;
        app.star_dream_patch(added);
        assert!(flash(&app).contains("not in the library"), "{}", flash(&app));
    }

    /// A layer's own rack: an effect from the browser, a knob, a bypass, a
    /// send — each an undo step, each told to the engine — and Esc back to
    /// the layer table. Some effects stay on the track, and say why.
    #[test]
    fn a_layer_has_its_own_effects_and_sends() {
        let computer = Computer::new("rack");
        let mut app = run(&computer);
        let idx = one_layer(&mut app);
        let _ = app.drain_mixer_commands();
        app.nav.dream.column = Column::Fx;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.layer_rack(), Some((idx, 0)));
        assert!(screen(&app, 140, 40).contains("-- LAYER FX --"));
        // A limiter is refused, a reverb goes on.
        press(&mut app, KeyCode::Char('a'));
        assert!(app.nav.fx_menu.open);
        pick_fx(&mut app, Entry::Fx(FxType::Limiter));
        press(&mut app, KeyCode::Enter);
        assert!(flash(&app).contains("holds its sound back"), "{}", flash(&app));
        assert!(patch(&app, idx).layers[0].fx.is_empty());
        if !app.nav.fx_menu.open {
            press(&mut app, KeyCode::Char('a'));
        }
        pick_fx(&mut app, Entry::Fx(FxType::Reverb));
        press(&mut app, KeyCode::Enter);
        assert_eq!(patch(&app, idx).layers[0].fx.len(), 1, "{}", flash(&app));
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::InstallSamplerChild { child: Some(_), .. })));
        // The library has it too: the song and the library are in step.
        let id = patch(&app, idx).id;
        assert_eq!(Library::load(Some(computer.dir.join("dream.json"))).patch(&id).unwrap().layers[0].fx.len(), 1);
        // A knob, through the panel's own door.
        app.set_fx_param_here(0, 0, 0.9);
        app.set_fx_param_here(0, 0, 0.8);
        assert_eq!(patch(&app, idx).layers[0].fx[0].params[0], 0.8);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetPartEffectParam { part: 0, slot: 0, param: 0, .. })));
        press(&mut app, KeyCode::Char('u'));
        assert_ne!(patch(&app, idx).layers[0].fx[0].params[0], 0.8, "a sweep was not one step");
        // Bypass.
        app.nav.layer_rack().expect("the rack let go");
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Char('b'));
        assert!(patch(&app, idx).layers[0].fx[0].bypass);
        // A send: the rows after the effects, a row a return.
        app.nav.clip_view.fx_cursor = 1;
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('L'));
        }
        let sent = phosphor_app::dream::fx::send(&patch(&app, idx).layers[0], 0);
        assert!((sent - phosphor_app::sends::gain(30.0)).abs() < 1e-6, "{sent}");
        let a = app.nav.return_at_place(0).unwrap();
        let params = &app.nav.tracks[idx].synth_params;
        assert!((params[phosphor_core::dream::send(0, a.index())] - sent).abs() < 1e-6, "the engine was not told the send");
        // The table reads it, and the rack draws at the smallest size.
        let small = screen(&app, 60, 16);
        assert!(small.contains("LAYER FX") || small.contains("layer 1"), "{small}");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.layer_rack(), None);
        assert_eq!(app.nav.clip_view.clip_tab, ClipTab::InstConfig);
        assert!(screen(&app, 140, 40).contains("1\u{b7}A"), "the fx cell does not read its effect and send");
        // Freezing with a layer send says why it can't.
        app.session_path = Some(computer.dir.join("song.phos"));
        app.freeze_or_unfreeze();
        assert!(flash(&app).contains("layer sends can't"), "{}", flash(&app));
        // Three undos — the send, the bypass, the reverb — take it all off.
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('u'));
        }
        let layer = &patch(&app, idx).layers[0];
        assert!(layer.fx.is_empty() && layer.sends.is_empty(), "{layer:?}");
    }

    /// Hold: Enter on the `hld` cell, a learned button and the stage's 1–4
    /// toggle it; the engine is told; the stage says HOLD; undo takes it.
    #[test]
    fn a_layer_holds() {
        let computer = Computer::new("hold");
        let mut app = run(&computer);
        let idx = one_layer(&mut app);
        // At the smallest size the table folds columns away, and says so.
        app.status_message = None;
        assert!(screen(&app, 60, 16).contains("more columns"), "{}", screen(&app, 60, 16));
        assert!(!screen(&app, 200, 50).contains("more columns"));
        app.nav.dream.column = Column::Hold;
        press(&mut app, KeyCode::Enter);
        assert!(patch(&app, idx).layers[0].mix.hold);
        assert_eq!(app.nav.tracks[idx].synth_params[phosphor_core::dream::hold(0)], 1.0);
        assert!(flash(&app).contains("hold on"), "{}", flash(&app));
        press(&mut app, KeyCode::Char('v'));
        assert!(screen(&app, 140, 40).contains("HOLD"), "the stage does not say the layer holds");
        press(&mut app, KeyCode::Char('1'));
        assert!(!patch(&app, idx).layers[0].mix.hold);
        app.hold_dream_live(0);
        assert!(patch(&app, idx).layers[0].mix.hold);
        app.hold_dream_live(3);
        assert!(flash(&app).contains("no layer"), "{}", flash(&app));
        press(&mut app, KeyCode::Char('v'));
        press(&mut app, KeyCode::Char('u'));
        assert!(!patch(&app, idx).layers[0].mix.hold);
        // A learned target names it.
        let target = phosphor_app::midi_learn::Target::Button(phosphor_app::midi_learn::Button::LayerHold(1));
        assert_eq!(phosphor_app::midi_learn::Target::from_key(&target.key()), Some(target));
        assert_eq!(target.label(), "Dream layer 2 hold");
    }

    /// A layer's effect panel has the signal too: the analyser listens at
    /// that layer of the track's patch.
    #[test]
    fn a_layers_effect_panel_taps_the_layer() {
        use phosphor_core::fx::tap::TapAt;
        let computer = Computer::new("layer-tap");
        let mut app = run(&computer);
        let idx = one_layer(&mut app);
        app.nav.dream.column = Column::Fx;
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('a'));
        pick_fx(&mut app, Entry::Fx(FxType::Reverb));
        press(&mut app, KeyCode::Enter);
        app.open_fx_panel(0);
        app.nav.clip_view_visible = true;
        let track = app.nav.tracks[idx].mixer_id.expect("a registered track");
        let _ = app.drain_mixer_commands();
        app.follow_analyser(0);
        let tapped = app.drain_mixer_commands().into_iter().any(|c| {
            matches!(c, MixerCommand::SetFxTap { at: TapAt::Layer { track: t, part: 0 }, tap: Some(ref tap) } if t == track && tap.slot() == 0)
        });
        assert!(tapped, "no tap at the layer's effect");
    }
}
