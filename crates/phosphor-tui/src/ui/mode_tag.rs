//! UI rendering: the mode tag at the left of the bottom bar — `-- RULER --`,
//! `-- RAZOR --` — which says which grammar has the keys.

use super::*;

/// Where the keys are, as far as the bottom bar's tag and hints care.
pub(super) struct Where {
    pub(super) in_grid: bool,
    pub(super) in_pads: bool,
    pub(super) in_source: bool,
    pub(super) in_keys_mode: bool,
}

impl Where {
    pub(super) fn of(nav: &NavState) -> Self {
        let in_grid = nav.focused_pane == Pane::ClipView
            && nav.clip_view.clip_tab == ClipTab::Sequencer
            && nav.clip_view.focus == ClipViewFocus::PianoRoll;
        let in_pads = nav.focused_pane == Pane::ClipView
            && nav.clip_view.clip_tab == ClipTab::Pads
            && nav.clip_view.focus == ClipViewFocus::PianoRoll;
        let in_source = nav
            .sampler_source
            .as_deref()
            .is_some_and(|mode| mode.track_idx == nav.track_cursor);
        let in_keys_mode = nav
            .current_track()
            .and_then(|t| t.sampler.as_deref())
            .is_some_and(|s| s.mode == phosphor_app::sampler::MapMode::Keys);
        Self { in_grid, in_pads, in_source, in_keys_mode }
    }
}

/// The mode tag at the left of the bottom bar, and how it is drawn. Also
/// what the app compares before and after a key to tell that the player has
/// left a mode — see `App::handle_event`.
pub(crate) fn mode_tag(nav: &NavState) -> (&'static str, Style) {
    let Where { in_grid, in_pads, in_source, in_keys_mode } = Where::of(nav);
    // **Key listen takes the mode tag.** It is the one switch in the box that
    // changes what comes out of the speakers rather than what the mix does
    // with it, and a player who has forgotten it is on will spend the next
    // five minutes wondering why a track sounds like the kick. So it blinks,
    // it says which track, and it says how to put it back.
    let blinking = || {
        if super::meters::blink_on() {
            Style::default()
                .fg(theme::rec_active_val())
                .bg(theme::bg_val())
                .add_modifier(Modifier::BOLD)
        } else {
            theme::dim()
        }
    };
    // A learn waiting for a controller takes the tag first: until a knob
    // moves, the next one touched anywhere is an answer rather than a
    // performance, and that is the one thing the player has to know.
    if nav.tour.is_open() {
        // The tour's card has every key while it is up.
        ("-- TOUR --", theme::amber_bright())
    } else if nav.midi_learn.armed.is_some() {
        ("-- LEARN --", blinking())
    } else if nav.tune_learn.is_some() {
        // Tune listening for a scale: the keys played are its notes.
        ("-- LEARN --", theme::amber_bright())
    } else if nav.counting_in.is_some() {
        // The bars before a take: Esc calls them off from anywhere.
        ("-- COUNT-IN --", blinking())
    } else if nav.context_menu.is_some() {
        // The right-click menu has the keys while it is up.
        ("-- MENU --", theme::amber_bright())
    } else if nav.input_modal.open && matches!(nav.input_modal.kind, crate::state::InputModalKind::Pattern { .. }) {
        // Every letter types into the pattern until Enter or Esc.
        ("-- PATTERN --", theme::amber_bright())
    } else if let Some(open) = nav.note_card.as_ref() {
        // A note tool's card has the keys, and plays what it would do.
        (open.card.tag(), theme::amber_bright())
    } else if let Some(open) = nav.pitch.open.as_ref().filter(|_| nav.pitch_has_keys()) {
        // The take editor, a cut in it, or its correct card, over an audio
        // clip's panel.
        (open.tag(), theme::amber_bright())
    } else if nav.computer_keys_play() {
        // The letters are notes, whatever is on the screen behind them —
        // or, learning, the taps of a new map, in a name the tag's sixteen
        // columns hold whole.
        if nav.computer_keys.learning.is_some() {
            ("-- KEYMAP --", theme::amber_bright())
        } else {
            ("-- KEYS --", theme::amber_bright())
        }
    } else if nav.space_menu.open && nav.space_menu.topic.is_none() {
        if nav.space_menu.search.is_some() {
            ("-- SEARCH --", theme::amber_bright())
        } else {
            ("-- SPACE --", theme::amber_bright())
        }
    } else if nav.instrument_modal.open {
        match (nav.instrument_modal.target, nav.instrument_modal.filter.is_some()) {
            (crate::state::InstrumentPick::NewTrack, false) => ("-- ADD --", theme::amber_bright()),
            (crate::state::InstrumentPick::NewTrack, true) => ("-- ADD \u{b7} FILTER --", theme::amber_bright()),
            (crate::state::InstrumentPick::DreamLayer { .. }, false) => ("-- ADD \u{b7} LAYER --", theme::amber_bright()),
            (crate::state::InstrumentPick::DreamLayer { .. }, true) => ("-- LAYER \u{b7} FILTER --", theme::amber_bright()),
            (_, false) => ("-- PAD SOURCE --", theme::amber_bright()),
            (_, true) => ("-- PAD \u{b7} FILTER --", theme::amber_bright()),
        }
    } else if nav.fx_menu.open && nav.plugin_browser().is_none() {
        if nav.fx_menu.filter.is_some() {
            ("-- FX \u{b7} FILTER --", theme::amber_bright())
        } else {
            ("-- FX --", theme::amber_bright())
        }
    } else if nav.library.open {
        ("-- LIBRARY --", theme::amber_bright())
    } else if nav.favourites_view.open || (nav.preset_modal.open && nav.preset_modal.filter.is_some()) {
        // Typing narrows either list: the tag every find wears.
        if nav.favourites_view.filter.is_some() || nav.preset_modal.filter.is_some() {
            ("-- FIND --", theme::amber_bright())
        } else {
            ("-- FAVOURITES --", theme::amber_bright())
        }
    } else if nav.lfo.open.is_some() {
        ("-- LFO --", theme::amber_bright())
    } else if let Some(tag) = modulation_tag(nav) {
        (tag, theme::amber_bright())
    } else if nav.control_search.is_some() {
        ("-- FIND --", theme::amber_bright())
    } else if nav.export.open {
        ("-- EXPORT --", theme::amber_bright())
    } else if nav.audio_setup.computer.picker.is_some() {
        // The list of what `sys` records has the keys until a pick or Esc.
        ("-- SOURCE --", theme::amber_bright())
    } else if nav.audio_setup.open && nav.midi_out.setup_midi {
        ("-- SETUP \u{b7} MIDI --", theme::amber_bright())
    } else if let Some(picker) = nav.audio_setup.picker.as_ref().filter(|_| nav.audio_setup.open) {
        // The device list has the keys until a device is picked or Esc.
        // Short enough for the tag's own cell in a 60-column terminal.
        let tag = match picker.side {
            phosphor_app::audio_track::devices::Side::Input => "-- INPUT --",
            phosphor_app::audio_track::devices::Side::Output => "-- OUTPUT --",
        };
        (tag, theme::amber_bright())
    } else if nav.audio_setup.open {
        ("-- AUDIO --", theme::amber_bright())
    } else if nav.dream.learn.is_some() && nav.current_track().is_some_and(|t| t.dream_track().is_some()) {
        // A Dream layer listening to the keyboard for its zone.
        ("-- DREAM \u{b7} LEARN --", theme::amber_bright())
    } else if nav.dream.held && nav.panel_has_keys() && nav.current_track().is_some_and(|t| t.dream_track().is_some()) {
        ("-- HOLD --", theme::amber_bright())
    } else if nav.dream.stage && nav.panel_has_keys() && nav.current_track().is_some_and(|t| t.dream_track().is_some()) {
        ("-- STAGE --", theme::amber_bright())
    } else if nav.midi_out.chooser.is_some()
        && nav.current_track().is_some_and(|t| t.external_out().is_some() || (t.dream_track().is_some() && nav.dream.hardware.is_some()))
    {
        // The port list has the keys until a port is picked or Esc.
        ("-- MENU --", theme::amber_bright())
    } else if nav.layer_rack().is_some() && !nav.playground_screen.open {
        // A Dream layer's own effects and sends have the rack.
        (if nav.clip_view.fx.locked { "-- HOLD --" } else { "-- LAYER FX --" }, theme::amber_bright())
    } else if nav.versions.open {
        ("-- VERSIONS --", theme::amber_bright())
    } else if nav.history.open {
        ("-- HISTORY --", theme::amber_bright())
    } else if nav.playground_screen.open {
        use phosphor_app::playground::screen::Holding;
        let screen = &nav.playground_screen;
        match screen.held.as_ref().map(|h| &h.what) {
            _ if screen.linking.is_some() || screen.wiring.is_some() => ("-- LINK --", theme::amber_bright()),
            _ if nav.loop_fx().is_some() && nav.clip_view.fx.locked => ("-- HOLD --", theme::amber_bright()),
            _ if nav.loop_fx().is_some() => ("-- LOOP FX --", theme::amber_bright()),
            Some(Holding::Link) => ("-- TRANSITION --", theme::amber_bright()),
            Some(Holding::Downbeat { .. }) => ("-- GRID --", theme::amber_bright()),
            Some(Holding::Move) => ("-- MOVE --", theme::amber_bright()),
            None => ("-- PLAYGROUND --", theme::amber_bright()),
        }
    } else if nav.mixer.open {
        (if nav.mixer.held { "-- MIXER \u{b7} HOLD --" } else { "-- MIXER --" }, theme::amber_bright())
    } else if nav.key_listen.is_some() {
        (
            "-- KEY LISTEN --",
            if super::meters::blink_on() {
                Style::default()
                    .fg(theme::rec_active_val())
                    .bg(theme::bg_val())
                    .add_modifier(Modifier::BOLD)
            } else {
                theme::dim()
            },
        )
    } else if let Some(listen) = limiter_listen(nav) {
        // The limiter's listening changes what the speakers play, as key
        // listen does, and says so as plainly.
        (
            match listen {
                phosphor_dsp::fx::limiter::Listen::Delta => "-- LISTEN: DELTA --",
                _ => "-- LISTEN: MATCHED --",
            },
            Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()).add_modifier(Modifier::BOLD),
        )
    } else if gate_listen(nav) {
        // The gate's listen plays its key in place of the track: the
        // limiter's kind of switch, said the same way.
        ("-- LISTEN: KEY --", Style::default().fg(theme::rec_active_val()).bg(theme::bg_val()).add_modifier(Modifier::BOLD))
    } else if nav.master.mono {
        // The mono check is key listen's kind of switch — it changes what
        // the speakers play, not the song — and as easy to forget on.
        ("-- MONO --", theme::amber_bright())
    } else if nav.ruler.open {
        if nav.ruler.learn.is_some() {
            ("-- LISTEN --", theme::amber_bright())
        } else if nav.ruler.stamp.is_some() {
            ("-- PROG --", theme::amber_bright())
        } else if nav.ruler.held {
            ("-- HOLD --", theme::amber_bright())
        } else {
            ("-- RULER --", theme::amber_bright())
        }
    } else if nav.loop_editor.active {
        ("-- LOOP --", Style::default().fg(theme::glow().brace).bg(theme::bg_val()))
    } else if nav.fade_mode.is_some() && nav.element_locked {
        ("-- FADES --", theme::amber_bright())
    } else if nav.razor.on {
        ("-- RAZOR --", theme::amber_bright())
    } else if nav.take_lanes.is_open() && nav.take_lanes.swipe.is_some() {
        ("-- SWIPE --", theme::amber_bright())
    } else if nav.take_lanes.is_open() {
        // A comp's takes have the keys: one row each under the track.
        ("-- TAKES --", theme::amber_bright())
    } else if nav.lane_has_keys() {
        // A lane has the keys: h/l walk it, j/k draw, Esc hands them back.
        ("-- AUTOMATION --", theme::amber_bright())
    } else if nav.focused_pane == Pane::Transport && nav.transport_ui.editing {
        if nav.transport_ui.element == TransportElement::Key {
            ("-- KEY --", theme::amber_bright())
        } else {
            ("-- EDIT --", theme::amber_bright())
        }
    } else if nav.focused_pane == Pane::Transport {
        ("-- TRANSPORT --", theme::amber_bright())
    } else if in_source && nav.focused_pane == Pane::ClipView {
        // Source mode takes the tag for key listen's reason: the track is
        // playing a synth instead of its sampler, which is a change to what
        // comes out of the speakers rather than to what the keys do. So it
        // says so from any tab of the clip view, and not only from the pad
        // map where the keys for it live.
        if nav.sampler_source.as_deref().is_some_and(|m| m.is_armed()) {
            (
                "-- TAKE --",
                if super::meters::blink_on() {
                    Style::default()
                        .fg(theme::rec_active_val())
                        .bg(theme::bg_val())
                        .add_modifier(Modifier::BOLD)
                } else {
                    theme::dim()
                },
            )
        } else {
            ("-- SOURCE --", theme::amber_bright())
        }
    } else if nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.on_drawbars() {
        // The organ's drawbar pages: h/l pick a bar and j/k pull it, the
        // one face whose j and k are not the next knob.
        ("-- DRAWBARS --", theme::amber_bright())
    } else if nav.focused_pane == Pane::ClipView
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.face_here().is_some()
    {
        // On a face `j`/`k` turn and `h`/`l` pick, the other way round from
        // every panel: the tag is what says which grammar has the keys.
        ("-- FACE --", theme::amber_bright())
    } else if nav.focused_pane == Pane::ClipView
        && nav.clip_view.clip_tab == ClipTab::Fx
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
    {
        if nav.clip_view.fx.locked { ("-- HOLD --", theme::amber_bright()) } else { ("-- FX --", theme::amber_bright()) }
    } else if nav.focused_pane == Pane::ClipView
        && nav.clip_view.clip_tab == ClipTab::InstConfig
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.clip_view.synth_locked
    {
        ("-- HOLD --", theme::amber_bright())
    } else if in_grid {
        // The step grid is a mode of its own: saying SELECT over a drum
        // machine describes the track list underneath it, not the thing the
        // keys are actually driving.
        if nav.clip_view.sequencer.locked {
            ("-- HOLD --", theme::amber_bright())
        } else {
            ("-- STEP --", theme::amber_bright())
        }
    } else if in_pads {
        // And so is the pad map, for the same reason. The trim strip is its
        // own mode again: it takes every key the map takes and means
        // something else by all of them — and so, one level up, does keys
        // mode, where the same keys address zones instead of pads.
        if nav.chop_here().is_some_and(|c| c.held) {
            ("-- HOLD --", theme::amber_bright())
        } else if nav.chop_here().is_some() {
            ("-- CHOP --", theme::amber_bright())
        } else if nav.clip_view.sampler.trim.is_some() {
            ("-- TRIM --", theme::amber_bright())
        } else if nav.clip_view.sampler.root_learn {
            // Blinking, like every other tag that means "the box is
            // waiting for you to play something".
            (
                "-- ROOT? --",
                if super::meters::blink_on() {
                    Style::default()
                        .fg(theme::rec_active_val())
                        .bg(theme::bg_val())
                        .add_modifier(Modifier::BOLD)
                } else {
                    theme::dim()
                },
            )
        } else if nav.clip_view.sampler.locked {
            ("-- HOLD --", theme::amber_bright())
        } else if in_keys_mode {
            ("-- KEYS --", theme::amber_bright())
        } else {
            ("-- PADS --", theme::amber_bright())
        }
    } else if nav.track_selected {
        ("-- SELECT --", theme::amber())
    } else if nav.scope_open() {
        // The scope stands where the clip view was, and the clip view's
        // keys are gone with it until Space+= puts it away: the tag says
        // why. Any mode of the keys' own still names itself first.
        ("-- SCOPE --", theme::amber_bright())
    } else {
        ("-- NORMAL --", theme::normal())
    }
}

/// What the open limiter has the speakers listening to, when it is not
/// the limiter itself.
fn limiter_listen(nav: &NavState) -> Option<phosphor_dsp::fx::limiter::Listen> {
    let slot = nav.fx_chain_here().get(nav.clip_view.fx.slot?)?;
    let listen = (slot.fx_type == phosphor_app::state::FxType::Limiter).then(|| crate::ui::fx::limiter_listening(slot))?;
    (listen != phosphor_dsp::fx::limiter::Listen::Off).then_some(listen)
}

/// Whether the open gate is playing its key.
fn gate_listen(nav: &NavState) -> bool {
    nav.clip_view.fx.slot
        .and_then(|slot| nav.fx_chain_here().get(slot))
        .is_some_and(|slot| slot.fx_type == phosphor_app::state::FxType::Gate && crate::ui::fx::gate_listening(slot))
}

/// The wavetable synth's modulation gestures, each its own grammar: the
/// source list, a source carried (named by its chip, in the tag's sixteen
/// columns), a depth held, the routings list, the cursor on the chips.
fn modulation_tag(nav: &NavState) -> Option<&'static str> {
    use phosphor_app::wavetable::gesture::Mode;
    use phosphor_app::wavetable::routing::Source;
    nav.wavetable_panel()?;
    Some(match nav.wavetable_mod.mode {
        Mode::Choosing { .. } => "-- MOD --",
        Mode::Holding(_) => "-- DEPTH --",
        Mode::List(_) => "-- ROUTINGS --",
        Mode::Curve(_) => "-- CURVE --",
        Mode::Table(_) => "-- TABLE --",
        Mode::Carrying(source) => match source {
            Source::Env2 => "-- MOD \u{b7} E2 --",
            Source::Env3 => "-- MOD \u{b7} E3 --",
            Source::Lfo1 => "-- MOD \u{b7} L1 --",
            Source::Lfo2 => "-- MOD \u{b7} L2 --",
            Source::Lfo3 => "-- MOD \u{b7} L3 --",
            Source::Lfo4 => "-- MOD \u{b7} L4 --",
            Source::Macro1 => "-- MOD \u{b7} M1 --",
            Source::Macro2 => "-- MOD \u{b7} M2 --",
            Source::Macro3 => "-- MOD \u{b7} M3 --",
            Source::Macro4 => "-- MOD \u{b7} M4 --",
            _ => "-- MOD --",
        },
        Mode::Off if nav.wavetable_mod.chip.is_some() => "-- SOURCES --",
        Mode::Off => return None,
    })
}
