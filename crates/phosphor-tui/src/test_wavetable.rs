//! The wavetable synth's tables reach its engine by every road a player
//! moves them: the table knob, an undo, a rebuild — and only when they
//! change.
//!
//! Checked by what the front end sends, because a table that shows on the
//! panel and never reaches the audio thread is the failure that nothing on
//! the screen would reveal. The synth playing what it is sent is the DSP
//! crate's own tests.

#[cfg(test)]
mod tests {
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;
    use phosphor_dsp::wavetable::panel::{osc, osc_param, OSCS};
    use phosphor_dsp::wavetable::table::factory;

    use crate::app::App;
    use crate::state::*;

    fn wavetable_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.create_instrument_track(InstrumentType::Wavetable);
        app.after_input();
        app.drain_mixer_commands();
        app
    }

    /// The tables the front end sent, as (oscillator, table id).
    fn tables_sent(app: &App) -> Vec<(usize, u64)> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetWavetable { osc, table, .. } => Some((osc, table.id())),
                _ => None,
            })
            .collect()
    }

    /// One press on the table knob sends the next factory table, once; an
    /// undo sends the first one back; a pass with nothing changed sends
    /// nothing at all.
    #[test]
    fn the_table_knob_reaches_the_engine_once_per_change() {
        let mut app = wavetable_app();
        app.nav.clip_view.synth_param_cursor = osc_param(0, osc::TABLE);
        app.nav.adjust_synth_param(0.05);
        app.after_input();
        assert_eq!(tables_sent(&app), vec![(0, factory::table(1).id())]);
        app.after_input();
        assert!(tables_sent(&app).is_empty(), "an idle pass sent a table");
        app.perform_undo();
        app.after_input();
        assert_eq!(tables_sent(&app), vec![(0, factory::table(0).id())]);
    }

    /// A track rebuilt whole is handed its tables in the build, and the
    /// reconcile pass after it sends nothing more.
    #[test]
    fn a_rebuilt_track_is_not_sent_its_tables_twice() {
        let mut app = wavetable_app();
        let index = app.nav.track_cursor;
        app.install_track(index);
        let built: Vec<(usize, u64)> = (0..OSCS).map(|o| (o, factory::table(0).id())).collect();
        assert_eq!(tables_sent(&app), built, "the build did not carry every oscillator's table");
        app.after_input();
        assert!(tables_sent(&app).is_empty(), "the reconcile pass sent the table again");
    }
}
