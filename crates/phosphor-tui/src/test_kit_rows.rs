//! A drum sequencer's rows following its kit knob, end to end: the rows the
//! kit names, the patterns that reach the audio thread, the words on the
//! screen, and one undo for the knob and the rows together.

#[cfg(test)]
mod tests {
    use phosphor_app::sequencer::kit_rows::drum_rows;
    use phosphor_app::sequencer::ops::SeqOp;
    use phosphor_app::sequencer::DEFAULT_DRUM_LANES;
    use phosphor_app::state::{InstrumentType, Pane};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::pattern::LANES;
    use phosphor_dsp::drum_rack::{DrumKit, DrumRole, P_KIT};

    use crate::app::App;

    fn seq_app() -> App {
        let mut app = App::new(
            phosphor_core::EngineConfig { buffer_size: 512, sample_rate: 44_100 },
            false,
            false,
        );
        app.create_instrument_track(InstrumentType::Sequencer);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.synth_param_cursor = P_KIT;
        let _ = app.drain_mixer_commands();
        app
    }

    /// One press of the kit knob and the send every key is followed by.
    fn turn(app: &mut App, up: bool) {
        app.nav.adjust_synth_param(if up { 0.05 } else { -0.05 });
        app.send_panel_param(P_KIT);
    }

    /// How many presses up from the 808 Platinum Era is: its place among
    /// the kits the knob reaches, the retired ones stepped past.
    fn presses_to_platinum() -> usize {
        phosphor_dsp::drum_rack::knob_kits().position(|k| k == DrumKit::KitPlatinum.index()).unwrap()
    }

    fn kit(app: &App) -> Option<DrumKit> {
        app.nav.current_track().and_then(|t| t.drum_kit())
    }

    /// Every slot's rows.
    fn rows(app: &App) -> Vec<[u8; LANES]> {
        let state = app.nav.current_track().unwrap().sequencer.as_deref().unwrap();
        (0..8).map(|slot| state.pattern_at(slot).lanes.map(|l| l.note)).collect()
    }

    fn flash(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// The kit knob turned to Platinum Era lands a new sequencer's rows on
    /// Platinum Era's kick, snare and hats, sends them, and one `u` puts
    /// back the 808 and its rows; Ctrl+R brings Platinum back.
    #[test]
    fn rows_follow_the_kit_knob_and_undo_with_it() {
        let mut app = seq_app();
        assert_eq!(rows(&app)[0], DEFAULT_DRUM_LANES);
        // 808 to 909: both laid out on General MIDI, so no row moves and no
        // pattern is sent.
        turn(&mut app, true);
        assert!(
            !app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetPattern { .. })),
            "a kit step that moved no row sent patterns",
        );
        for _ in 2..=presses_to_platinum() {
            turn(&mut app, true);
        }
        assert_eq!(kit(&app), Some(DrumKit::KitPlatinum));
        let platinum = drum_rows(DrumKit::KitPlatinum);
        assert!(rows(&app).iter().all(|r| *r == platinum));
        let state = app.nav.current_track().unwrap().sequencer.as_deref().unwrap();
        let names: Vec<String> = (0..LANES).map(|i| crate::ui::lane_label(state, kit(&app), i)).collect();
        assert_eq!(names, ["BD", "SD", "CH", "OH", "CP", "B2", "S2", "PH"]);
        assert_eq!(flash(&app), "", "every row followed: nothing to say");

        let sent: Vec<_> = app
            .drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetPattern { block, .. } => Some(block.lanes.map(|l| l.note)),
                _ => None,
            })
            .collect();
        assert_eq!(sent.last(), Some(&platinum), "the rows never reached the audio thread");

        app.perform_undo();
        assert_eq!(kit(&app), Some(DrumKit::Kit808), "the sweep is one step");
        assert!(rows(&app).iter().all(|r| *r == DEFAULT_DRUM_LANES));
        app.perform_redo();
        assert_eq!(kit(&app), Some(DrumKit::KitPlatinum));
        assert!(rows(&app).iter().all(|r| *r == platinum));
    }

    /// A row the player pointed at the rim keeps its note on a kit with no
    /// rim, and the screen says so once.
    #[test]
    fn a_row_with_no_sound_on_the_new_kit_stays_and_says_so() {
        let mut app = seq_app();
        app.sequencer_op(SeqOp::SelectLane(7));
        let rim = DrumRole::Rim.gm_note();
        app.sequencer_op(SeqOp::SetLaneNote(rim));
        for _ in 1..=presses_to_platinum() {
            turn(&mut app, true);
        }
        assert_eq!(rows(&app)[0][7], rim);
        assert_eq!(flash(&app), "platinum has no rim \u{00b7} its rows keep their note");
        assert!(flash(&app).chars().count() <= 60);
    }

    /// Two rows on two sounds the new kit lacks are counted as rows.
    #[test]
    fn rows_with_no_sound_are_counted() {
        let mut app = seq_app();
        for (row, role) in [(6, DrumRole::Rim), (7, DrumRole::Crash)] {
            app.sequencer_op(SeqOp::SelectLane(row));
            app.sequencer_op(SeqOp::SetLaneNote(role.gm_note()));
        }
        for _ in 1..=presses_to_platinum() {
            turn(&mut app, true);
        }
        assert_eq!(flash(&app), "2 rows keep their note: platinum lacks those sounds");
    }
}
