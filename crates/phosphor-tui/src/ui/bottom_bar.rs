//! UI rendering: bottom bar.

use super::*;
use super::wavetable_hints::{gesture_hints, with_page_keys};

/// Whether the open panel is a Tonnetz playing the pads.
fn tonnetz_on_pads(nav: &NavState) -> bool {
    use phosphor_core::midi_fx::tonnetz::Mode;
    nav.clip_view.fx.midi_slot.and_then(|s| nav.current_track()?.midi_fx.get(s)).is_some_and(|i| {
        i.fx_type == crate::state::MidiFxType::Tonnetz && crate::state::tonnetz_mode(&i.params) == Mode::Pads
    })
}

/// The instrument panel's hints, said for a program or bank control under
/// the cursor: `h`/`l` step the program inside its bank and `H`/`L` the
/// bank (see `phosphor_app::program_bank`), so the hint names them rather
/// than "adjust" and "stride". Every other list passes through unchanged.
fn program_hints<'a>(nav: &NavState, mut keys: Vec<(&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
    let Some(view) = nav.panel().filter(|_| nav.panel_has_keys()) else { return keys };
    let at = nav.clip_view.synth_param_cursor;
    if phosphor_app::program_bank::turn(view.instrument, at, true, true).is_none() {
        return keys;
    }
    // On the bank row over a one-knob program control every turn is a
    // bank's; on the control under it a turn stays in the bank.
    let program = phosphor_app::program_bank::is_program(view.instrument, at) && !nav.on_bank_row();
    let one_bank = phosphor_app::program_bank::banks(view.instrument).is_some_and(|b| b.len() == 1);
    let stride = if one_bank { "by 10" } else { "bank" };
    let step = if nav.bank_row_here().is_some() { "patch in bank" } else { "program" };
    for hint in &mut keys {
        match hint.0 {
            "hl" => hint.1 = if program { step } else { "bank" },
            "H/L" => hint.1 = if program { stride } else { "bank" },
            _ => {}
        }
    }
    // The narrow column lists no stride; on a program control it is the
    // way to the next bank, so it is said there too.
    if program && !keys.iter().any(|hint| hint.0 == "H/L") {
        if let Some(at) = keys.iter().position(|hint| hint.0 == "hl") {
            keys.insert(at + 1, ("H/L", stride));
        }
    }
    keys
}

/// On a built-in effect's panel or face with the keys, not held: `i` the
/// signal through it, before the way out; on the EQ's, `o` a band's
/// switch beside its frequency. Every such panel answers both the same way,
/// so they are said here once rather than in each panel's list.
fn fx_signal_hints<'a>(nav: &NavState, mut keys: Vec<(&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
    let cv = &nav.clip_view;
    let on_panel = nav.focused_pane == Pane::ClipView && cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == ClipTab::Fx;
    let built_in = cv.fx.midi_slot.is_none() && nav.open_fx_type().is_some_and(|t| !matches!(t, FxType::Plugin(_)));
    if !on_panel || !built_in || cv.fx.locked {
        return keys;
    }
    let esc = keys.iter().position(|hint| hint.0 == "esc").unwrap_or(keys.len());
    keys.insert(esc, ("i", "signal"));
    if nav.open_fx_type() == Some(FxType::Eq) {
        let at = keys.iter().position(|hint| hint.0 == "hl").map_or(0, |at| at + 1);
        keys.insert(at, ("o", "on/off"));
    }
    keys
}

/// On a CS-80's panel or face: whether the cursor is on a channel page
/// (`Some(true)`) or a global one (`Some(false)`); `None` on any other
/// instrument.
fn cs80_page(nav: &NavState) -> Option<bool> {
    let cs80 = nav.panel().is_some_and(|view| view.instrument == InstrumentType::Cs80);
    cs80.then(|| phosphor_dsp::cs80::channel_of(nav.clip_view.synth_param_cursor).is_some())
}

/// A CS-80 page's hints: the other channel after the page keys, and on a
/// channel page, the channel's copy and paste.
fn cs80_keys<'a>(mut keys: Vec<(&'a str, &'a str)>, channel_page: bool) -> Vec<(&'a str, &'a str)> {
    let at = keys.iter().position(|hint| hint.0 == "[]").map_or(keys.len(), |at| at + 1);
    keys.insert(at, ("o", "other channel"));
    if channel_page {
        keys.insert(at + 1, ("y/p", "channel"));
    }
    keys
}

pub(super) fn render_bottom_bar(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    status: Option<&str>,
    hits: &mut HitMap,
) {
    // The tag's cell is sixteen wide, so the hints start in one place, and
    // wider for a tag that needs it — `-- TRANSPORT --` and `-- KEY
    // LISTEN --` ran into the first hint with no gap.
    let (mt, ms) = mode_tag(nav);
    let tag_w = (mt.chars().count() + 3).max(16) as u16;
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(tag_w), Constraint::Min(20), Constraint::Length(42)])
        .split(area);

    let Where { in_pads, in_source, in_keys_mode, .. } = Where::of(nav);
    frame.render_widget(Paragraph::new(Span::styled(format!(" {mt} "), ms)), cols[0]);

    // A status message takes the rest of the bar for as long as it lives —
    // the hints and the pane list, both of which are always the same for a
    // given mode and can be read again a moment later. A message saying a
    // preset was refused, or which file a session saved to, is only worth
    // anything at the moment it happens, and the hint column alone is 22
    // characters on an 80-wide terminal: not enough to say why.
    //
    // Except while a clip number is being typed: those digits are live input
    // feedback and the message is at most a few seconds old.
    // ...and it says the rest of it where the hints would be, because the one
    // thing a player needs at that moment is the way out.
    if let Some(target) = nav.midi_learn.armed {
        let rest = Rect::new(
            cols[1].x,
            area.y,
            area.right().saturating_sub(cols[1].x),
            area.height,
        );
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!("move a knob or press a pad on your controller for {}\u{2026}", nav.learn_label(target)),
                    theme::amber_bright(),
                ),
                Span::styled("  \u{00b7} esc cancels", theme::dim()),
            ])),
            rest,
        );
        return;
    }

    // A control search says what has been typed, and the way on and out.
    if let Some(search) = &nav.control_search {
        let rest = Rect::new(cols[1].x, area.y, area.right().saturating_sub(cols[1].x), area.height);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!("find: {}\u{2581}", search.text), theme::amber_bright()),
                Span::styled("  \u{00b7} \u{2191}/\u{2193} next \u{00b7} enter keeps \u{00b7} esc goes back", theme::dim()),
            ])),
            rest,
        );
        return;
    }

    if let Some(name) = nav.key_listen_track_name() {
        let rest = Rect::new(
            cols[1].x,
            area.y,
            area.right().saturating_sub(cols[1].x),
            area.height,
        );
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!("{name} is playing its sidechain key"),
                    if super::meters::blink_on() {
                        Style::default().fg(theme::rec_active_val()).bg(theme::bg_val())
                    } else {
                        theme::muted()
                    },
                ),
                Span::styled(
                    "  \u{00b7} esc puts it back \u{00b7} clears on stop",
                    theme::dim(),
                ),
            ])),
            rest,
        );
        return;
    }

    if let Some(msg) = status.filter(|_| nav.number_buf.display().is_empty()) {
        // The mode tag stays: it is how the player knows which keys are
        // live. A message too long for the room beside it ends in an
        // ellipsis, so a cut one says it was cut.
        let room = Rect::new(cols[1].x, area.y, area.right().saturating_sub(cols[1].x), area.height);
        frame.render_widget(
            Paragraph::new(Span::styled(
                phosphor_app::state::elide_right(msg, usize::from(room.width)),
                theme::amber_bright(),
            )),
            room,
        );
        return;
    }

    // What the pointer rests on, said where the hints go: the thing, what
    // a click does, and the key that does the same. Only once the mouse
    // has moved, and a key puts the hints back.
    if let Some(tip) = hits.hovered().and_then(|(_, target)| hit::tip(target, nav)) {
        let room = Rect::new(cols[1].x, area.y, area.right().saturating_sub(cols[1].x), area.height);
        frame.render_widget(
            Paragraph::new(Span::styled(phosphor_app::state::elide_right(&tip, usize::from(room.width)), theme::muted())),
            room,
        );
        return;
    }

    // A newer version is on crates.io. A courtesy, not an alarm: it names the
    // one command that updates and how to wave it away, and it yields the bar
    // to a live status message above and to a typed clip number, both of which
    // are the moment's business in a way a standing notice is not — and so
    // are the keys of a note tool's card or a menu while one is up.
    // The library's keys too: its line is all a narrow screen has for them.
    let own_keys = nav.note_card.is_some() || nav.context_menu.is_some() || nav.library.open || nav.tour.is_open();
    if let Some(newer) = nav.update_notice().filter(|_| nav.number_buf.display().is_empty() && !own_keys) {
        let rest = Rect::new(
            cols[1].x,
            area.y,
            area.right().saturating_sub(cols[1].x),
            area.height,
        );
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(crate::update::notice_line(newer), theme::amber_bright()),
                Span::styled("  \u{00b7} esc dismiss", theme::dim()),
            ])),
            rest,
        );
        return;
    }

    let d = "\u{00B7}";
    // The computer keyboard's hints name its keys — this keyboard's
    // own — and say where it is: the octave and the velocity.
    let computer_keys = nav.computer_keys_play().then(|| {
        use phosphor_app::computer_keys::NOTES;
        let k = &nav.computer_keys;
        let (first, last) = k.note_keys();
        let pair = |a: usize, b: usize| format!("{}{}", k.key(a), k.key(b));
        [
            format!("{first}\u{2013}{last}"),
            pair(NOTES, NOTES + 1),
            phosphor_midi::note::note_name(k.base),
            pair(NOTES + 2, NOTES + 3),
            format!("vel {}", k.velocity),
        ]
    });
    // A question or a typed field has every key while it is up, so the
    // bar says its keys and no others: a pane's hint left showing would be
    // a button that answers the question, or types its letter, unasked.
    // A box's own footer of keys, as hints: the same pairs, unpadded.
    let footer = |pairs: &[(&'static str, &'static str)]| pairs.iter().map(|(key, words)| (*key, words.trim())).collect();
    // A send cell says which return it feeds and how much, first, so the
    // cell's bare number is never a mystery: `send A→rvb 35%`.
    let send_here = matches!(nav.track_element, TrackElement::SendA | TrackElement::SendB)
        .then(|| nav.return_at_place(usize::from(nav.track_element == TrackElement::SendB)))
        .flatten()
        .filter(|_| nav.focused_pane == Pane::Tracks && nav.track_selected);
    let (send_key, send_amount) = send_here.map_or((String::new(), String::new()), |slot| {
        let gain = nav.current_track().map_or(0.0, |t| t.send(slot));
        (nav.send_label(slot), phosphor_app::sends::words(gain))
    });
    let keys: Vec<(&str, &str)> = if nav.tour.is_open() {
        footer(nav.tour.keys())
    } else if nav.context_menu.is_some() {
        vec![("jk","move"),("enter","run"),("esc","close"),("letter","its key runs it")]
    } else if nav.side_picker.is_some() {
        vec![("jk","move"),("enter","pick"),("esc","close")]
    } else if nav.audio_setup.computer.picker.is_some() {
        vec![("jk","move"),("type","narrow"),("enter","pick"),("esc","close")]
    } else if nav.automation.picker.is_some() {
        vec![("jk","move"),("/","find"),("enter","pick"),("esc","close")]
    } else if nav.confirm_modal.open {
        vec![("y","yes"),("n","no"),("esc","no")]
    } else if nav.input_modal.open {
        vec![("enter","ok"),("esc","cancel")]
    // A card of text takes the keys while it is up: the pane's hints left
    // under it would be buttons that do nothing.
    } else if nav.whats_new.open {
        vec![("jk","read"),("enter","close"),("esc","close")]
    } else if nav.space_menu.open && nav.space_menu.topic.is_some() {
        vec![("jk","read"),("esc","back"),("spc","close")]
    // So does a box over the panes: the pane's hints left under it would be
    // buttons typing into the box. A picker's keys are its own footer's.
    } else if nav.file_picker.open {
        footer(nav.file_picker.footer())
    } else if nav.preset_modal.open {
        footer(super::presets::keys(nav))
    } else if nav.favourites_view.open {
        footer(super::favourites::keys(nav))
    } else if nav.library.open {
        footer(super::library::KEYS)
    } else if let Some(open) = nav.note_card.as_ref() {
        // A note tool's card: the same keys on every one, and the
        // groove's print.
        // The way out early, so 60 columns keep it.
        let mut keys = vec![("esc","back"),("enter","keep"),("jk","row"),("hl","change"),("H/L","more"),("spc","play")];
        if open.card == phosphor_app::state::note_card::Card::Groove {
            keys.insert(2, ("c", "write in"));
        }
        keys
    } else if nav.practice.open && !nav.space_menu.open && !nav.export.open {
        // The room's own keys: the song's behind it would act out of sight.
        let mut keys = vec![("esc","back"),("enter", if nav.practice.run.is_some() { "stop" } else { "start" })];
        if nav.practice.run.is_none() {
            keys.push(("jk","drill"));
        }
        keys.extend([("[]","tempo"),("w","mode"),("c","click"),("<>","key"),("h","hands"),("spc","menu")]);
        keys
    } else if nav.prog_editor.open && !nav.space_menu.open {
        // The editor's own keys, each a button.
        vec![("esc","close"),("enter","use it"),("jk","chord"),("tab","column"),("hl","turn"),("a","add"),("d","remove"),("[]","library"),("n","name"),("s","save"),("r","learn")]
    } else if !nav.space_menu.open
        && (nav.midi_learn.list_open || nav.plugin_browser().is_some())
    {
        vec![("esc","close")]
    } else if nav.fx_menu.open && nav.fx_menu.filter.is_some() {
        // Every letter types into the search, as in the add browser.
        vec![("\u{2191}\u{2193}","move"),("enter","add"),("esc","clear"),("\u{2190}\u{2192}","column")]
    } else if nav.fx_menu.open {
        // The way out early, so 60 columns keep it to click.
        vec![("jk","move"),("enter","add"),("esc","close"),("hl","section"),("w","presets"),("/","filter"),
             ("*","favourite"),("1-4","recent")]
    } else if let Some([span, octave_keys, octave, velocity_keys, velocity]) = &computer_keys {
        if nav.computer_keys.learning.is_some() {
            vec![("tap","the next key"),("\u{232b}","back"),("esc","cancel")]
        } else {
            // "mono" where the terminal cannot say a key came up: one
            // note at a time. The way out early, so 60 columns keep it.
            let play = if nav.computer_keys.releases { "play" } else { "mono" };
            vec![(span, play),("esc","out"),(octave_keys,octave),(velocity_keys,velocity),
                 ("\u{232b}","undo"),("\u{2191}\u{2193}","track")]
        }
    } else if nav.space_menu.open && nav.space_menu.topic.is_none() && nav.space_menu.search.is_some() {
        vec![("letters","search"),("\u{2191}\u{2193}","move"),("enter","run"),("esc","clear"),("\u{232b}","back")]
    } else if nav.instrument_modal.open && nav.instrument_modal.filter.is_some() {
        // Every letter types into the search, so the keys that move are
        // the ones that are not letters.
        let mut keys = vec![("\u{2191}\u{2193}","move"),("enter","add"),("tab","patches"),("esc","clear"),("\u{2190}\u{2192}","column")];
        // The same line in the library, among every sound.
        if nav.instrument_modal.target == crate::state::InstrumentPick::NewTrack {
            keys.push(("^f","every sound"));
        }
        keys
    } else if nav.instrument_modal.open {
        let enter = if nav.instrument_modal.target == crate::state::InstrumentPick::NewTrack { "add" } else { "choose" };
        // The way out early, so 60 columns keep it to click.
        vec![("jk","move"),("enter",enter),("esc","close"),("hl","family\u{b7}patches"),("/","filter"),
             ("*","favourite"),("1-4","recent")]
    } else if nav.space_menu.open && nav.space_menu.topic.is_none() {
        vec![("letter","run it"),("jk","move"),("enter","run"),("/","search"),("esc","close"),("spc","play"),("tab","help")]
    } else if nav.export.open {
        use phosphor_app::state::export_panel::Phase;
        match nav.export.phase {
            Phase::Settings => {
                vec![("jk","row"),("hl","change"),("enter",nav.export.enter_word()),("esc","close")]
            }
            Phase::Running(_) => vec![("esc","cancel")],
            Phase::Done(_) => vec![("enter","back"),("esc","close")],
        }
    } else if nav.audio_setup.open && nav.midi_out.setup_midi {
        vec![("f","sync"),("jk","port"),("enter","clock"),("hl","offset"),("esc","close"),("F","internal"),("[]","delay"),("tab","audio")]
    } else if nav.audio_setup.open && nav.audio_setup.picker.is_some() {
        vec![("jk","move"),("enter","pick"),("esc","back")]
    } else if nav.audio_setup.open {
        vec![("jk","row"),("enter","pick"),("hl","nudge"),("esc","close"),("i","input"),("O","output"),("t","tone"),("o","cue"),("tab","midi")]
    } else if nav.lfo.open.is_some_and(|open| open.held) {
        vec![("hl","turn"),("H/L","stride"),("esc","let go")]
    } else if nav.lfo.open.is_some() {
        vec![("jk","pick"),("hl","turn"),("esc","back"),("H/L","stride"),("enter","hold"),
             ("m","mute"),("d","remove"),("y/p","copy")]
    } else if nav.versions.open && !nav.space_menu.open {
        vec![("jk","move"),("enter","go back"),("esc","close")]
    } else if nav.history.open && !nav.space_menu.open {
        // Undo and the way out before Enter, so 60 columns keep them to
        // click: a double click on a row is its Enter.
        vec![("jk","move"),("u/^R","step"),("esc","close"),("enter","go there")]
    } else if nav.mixer.open && !nav.space_menu.open && nav.mixer.held {
        vec![("kl","up"),("hj","down"),("K/L","stride"),("\u{232b}","reset"),("esc","let go")]
    } else if nav.mixer.open && !nav.space_menu.open {
        // Moving and the way out first, so 60 columns keep them to click.
        vec![("hl","strip"),("jk","control"),("enter","hold"),("esc","back"),("\u{232b}","reset"),
             ("m","mute"),("s","solo"),("r","arm"),("e","EQ in"),("y/p","copy EQ"),("H/L","page")]
    } else if nav.playground_screen.open && nav.loop_fx().is_some() && nav.clip_view.focus == ClipViewFocus::FxPanel {
        // A circle's rack: a track's keys, and the way back to the circles.
        vec![("jk","slot"),("enter","open"),("tab","circles"),("a","add"),("d","remove"),("b","byp"),
             ("[]","order"),("y/p","copy"),("B","all byp")]
    } else if nav.playground_screen.open && nav.loop_fx().is_none() {
        use phosphor_app::playground::screen::Focus;
        // Launch and the way out first, so 60 columns keep them to click.
        use phosphor_app::playground::screen::Holding;
        let held = nav.playground_screen.held.as_ref().map(|h| &h.what);
        if nav.playground_screen.adding.is_some() {
            vec![("jk","move"),("enter","add"),("esc","close")]
        } else if nav.playground_screen.wiring.is_some() {
            vec![("let go","on a circle links"),("esc","cancel")]
        } else if nav.playground_screen.linking.is_some() {
            vec![("hjkl","pick"),("enter","link"),("esc","cancel")]
        } else if held == Some(&Holding::Move) {
            vec![("hjkl","move"),("HJKL","by 4"),("enter","put down"),("esc","put back")]
        } else if held == Some(&Holding::Link) {
            vec![("hl","when"),("H/L","mix"),("jk","plays"),("enter","keep"),("esc","undo"),("E","hear"),("d","unlink")]
        } else if held.is_some() {
            vec![("hl","5 ms"),("H/L","a beat"),("enter","keep"),("esc","undo"),("G","guess"),("e","hear")]
        } else if nav.playground_screen.focus == Focus::Mixer {
            vec![("hl","fader"),("H/L","ends"),("enter","mix"),("k","circles"),("esc","back"),
                 ("1/2","cue A/B"),("X","stop all")]
        } else {
            vec![("enter","launch"),("esc","back"),("tab","fx"),("a","add"),("e","cue"),("x","stop"),("m","mix"),
                 ("B","fx byp"),
                 ("L","link"),("v","move"),("t","transition"),("E","hear link"),("b","rec set"),("g","downbeat"),
                 ("1/2","cue A/B"),("q","launch on"),("[]","mix len"),("d","delete"),("n","name"),
                 ("y/p","copy"),("o","once"),(",.","nudge")]
        }
    } else if nav.ruler.open && nav.ruler.learn.is_some() {
        vec![("play","a chord"),("enter","take it"),("esc","cancel")]
    } else if nav.ruler.open && nav.ruler.stamp.is_some() {
        let key = nav.ruler.stamp.as_ref().map_or("C", |p| phosphor_app::chords::key_name(p.key));
        vec![("jk","pick"),("hl",key),("enter","put in"),("esc","cancel")]
    } else if nav.ruler.open && nav.ruler.held {
        if nav.ruler.row == phosphor_app::state::ruler::RulerRow::Chords {
            vec![("hl","move it"),("H/L","its end"),("enter","put down"),("esc","put down")]
        } else {
            vec![("hl","move it"),("enter","put down"),("esc","put down")]
        }
    } else if nav.ruler.open && nav.ruler.row == phosphor_app::state::ruler::RulerRow::Section {
        vec![("hl","bar"),("jk","row"),("a","add"),("n","name"),("d","delete"),("esc","close"),
             ("enter","brace"),("J/K","move"),("v","hold start"),("y/p","copy/stamp"),("e","end")]
    } else if nav.ruler.open {
        use phosphor_app::state::ruler::RulerRow;
        // What `a` types on this row, and the way out early, so a narrow
        // terminal still shows both.
        let what = match nav.ruler.row {
            RulerRow::Tempo => "tempo",
            RulerRow::Chords => "chord",
            _ => "time sig",
        };
        let mut keys = vec![("hl","bar"),("jk","row"),("a",what),("d","delete"),("esc","close")];
        match nav.ruler.row {
            RulerRow::Tempo => keys.extend([("r","ramp"),("enter","move"),("g","beats")]),
            RulerRow::Chords => keys.extend([("f","follow"),("P","progression"),("r","learn"),("enter","move"),("g","beats")]),
            // The sections row has its own keys, above.
            RulerRow::Signature | RulerRow::Section => keys.push(("enter","move")),
        }
        keys.extend([("y/p","copy/paste"),("+/-","bpm")]);
        keys
    } else if nav.loop_editor.active {
        let toggle = if nav.loop_editor.enabled { "off" } else { "on" };
        // The switch, the way out and the copy and stamp early, so 60
        // columns keep them to click: the brace's ends are dragged on the
        // bar numbers anyway.
        vec![
            ("hl","start"),("H/L","end"),("enter", toggle),("esc","done"),("y","copy"),("p","stamp"),("D","repeat"),
            ("jk","slide"),("g","grid"),("x","cut"),("P","layer"),("c","clip"),("a","all"),("2-9","times"),("z","fit"),
        ]
    } else if nav.razor.on {
        vec![("hl","step"),("H/L","bar"),("jk","track"),("enter","cut"),("esc","done"),("z/Z","zoom")]
    } else {
        match nav.focused_pane {
            Pane::Transport if nav.transport_ui.editing && nav.transport_ui.element == TransportElement::Key =>
                vec![("hl","tonic"),("jk","scale"),("enter","done"),("esc","done")],
            Pane::Transport if nav.transport_ui.editing => vec![("hl","adjust"),("enter","done"),("esc","done")],
            Pane::Transport if matches!(nav.transport_ui.element,
                TransportElement::Record | TransportElement::Keep | TransportElement::Loop | TransportElement::Metronome) =>
                vec![("hl","nav"),("enter","sel"),("M","learn"),("+/-","bpm"),("tab","pane")],
            Pane::Transport if nav.transport_ui.element == TransportElement::Write =>
                vec![("hl","nav"),("enter","arm"),("spc W","touch/latch"),("tab","pane")],
            Pane::Transport if nav.transport_ui.element == TransportElement::Punch =>
                vec![("hl","nav"),("enter","punch off\u{b7}pre 1\u{b7}2\u{b7}0"),("brace","range"),("tab","pane")],
            Pane::Transport if nav.transport_ui.element == TransportElement::CountIn =>
                vec![("hl","nav"),("enter","count-in off\u{b7}1\u{b7}2\u{b7}4 bars"),("+/-","bpm"),("tab","pane")],
            Pane::Transport => vec![("hl","nav"),("enter","sel"),("+/-","bpm"),("tab","pane")],
            // The tracks pane's own list: see `track_hints`.
            Pane::Tracks => super::track_hints::track_hints(nav, send_here.map(|_| (send_key.as_str(), send_amount.as_str()))),
            // An audio track's clip view: its takes and its gain.
            // The master's page: its level held, or its controls.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.master_page_shown() && nav.master.held =>
                vec![("hl","level"),("H/L","fives"),("esc","let go")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.master_page_shown() =>
                vec![("jk","pick"),("enter","hold/switch"),("m","mute"),("a","add fx"),("h","rack")],
            // The take editor over it: its card, a cut, or its notes.
            Pane::ClipView if nav.pitch_has_keys() => match nav.pitch.open.as_ref() {
                Some(o) if o.card.is_some() => vec![("jk","row"),("hl","change"),("HL","more"),("enter","keep"),("esc","back")],
                Some(o) if o.cut.is_some() => vec![("hl","move cut"),("HL","a beat"),("enter","cut"),("esc","keep whole")],
                _ => vec![("hl","note"),("jk","move"),("Q","correct"),("~","drift"),("t","cut"),("g","join"),("HL","widen"),("{}","octave"),(",.","5c"),("o","formant"),("f","fold"),("F","fit"),("yp","copy"),("bksp","reset"),("r","key"),("esc","back")],
            },
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.clip_view_is_audio() =>
                vec![("[]","take"),("jk","gain"),("enter","pitch"),("w","sync"),("<>","bpm"),("r","arm"),("R","rec"),("i","monitor"),("esc","back")],
            // A send's row in the rack's sends block.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx
                && matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(RackSlot::Send(_))) =>
                vec![("hl","1%"),("H/L","10%"),("enter","type"),("d","off"),("y/p","copy sends"),("~","lfo"),("M","learn")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx
                && matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(RackSlot::NewReturn)) =>
                vec![("enter","new return"),("jk","row"),("p","paste sends"),("esc","back")],
            // An LFO's row in the chain.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx
                && matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(RackSlot::Lfo(_))) =>
                vec![("jk","slot"),("enter","shape"),("m","mute"),("d","remove"),("y/p","copy")],
            // A MIDI effect's row: it copies to another track's rack.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx
                && matches!(nav.rack_slot_at(nav.clip_view.fx_cursor), Some(RackSlot::Midi(_))) =>
                vec![("jk","slot"),("enter","open"),("b","byp"),("d","remove"),("y/p","copy"),("a","add")],
            // A Dream layer's rack: its effects, its sends, the way back.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel && nav.layer_rack().is_some() =>
                vec![("jk","slot"),("enter","open"),("esc","layers"),("a","add"),("b","byp"),("[]","order"),
                     ("d","remove"),("y/p","copy")],
            // The effect chain, and the panel behind a slot. A circle's
            // chain is the playground's, and copies nowhere.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx && nav.loop_fx().is_some() =>
                vec![("jk","slot"),("enter","open"),("b","byp"),("[]","order"),
                     ("d","remove"),("a","add")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx =>
                vec![("jk","slot"),("enter","open"),("b","byp"),("[]","order"),
                     ("d","remove"),("a","add"),("w","presets"),("y/p","copy"),("Y/P","chain")],
            // The organ's drawbar pages: the bars, the dial and the Leslie
            // first, so a narrow bar keeps them.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.on_drawbars() =>
                vec![("hl","bar"),("jk","out/in"),("0-8","dial"),("t","leslie"),("[]","page"),("enter","type"),
                     ("y/p","copy"),("J/K","full"),("v","panel"),("esc","back")],
            // The wavetable synth's modulation gestures, each its own keys,
            // on its panel and its face alike.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig
                && gesture_hints(nav).is_some() =>
                gesture_hints(nav).unwrap_or_default(),
            // A face: the panel's own keys, the everyday ones first. A
            // built-in effect's knobs are not learned, so only an
            // instrument's face offers `M`; the organ's adds its Leslie.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.face_here().is_some() =>
                if nav.clip_view.clip_tab == ClipTab::Fx {
                    vec![("jk","knob"),("hl","turn"),("w","presets"),("H/L","stride"),("[]","page"),("enter","type"),
                         ("b","byp"),("{}","device"),("v","panel"),("~","lfo"),("esc","back")]
                } else if nav.organ_face_here() {
                    vec![("jk","control"),("hl","turn"),("w","presets"),("t","leslie"),("[]","page"),("enter","type"),
                         ("{}","device"),("v","panel"),("M","learn"),("esc","back"),("*","star")]
                } else if let Some(channel_page) = cs80_page(nav) {
                    cs80_keys(vec![("jk","knob"),("hl","turn"),("w","presets"),("H/L","stride"),("[]","page"),("enter","type"),
                         ("{}","device"),("v","panel"),("~","lfo"),("M","learn"),("esc","back"),("*","star")], channel_page)
                } else if nav.wavetable_panel().is_some() {
                    with_page_keys(nav, vec![("jk","knob"),("hl","turn"),("w","presets"),("a","mod"),("A","routings"),("[]","page"),("enter","type"),
                         ("H/L","stride"),("{}","device"),("v","panel"),("~","lfo"),("M","learn"),("esc","back"),("*","star")])
                } else {
                    vec![("jk","knob"),("hl","turn"),("w","presets"),("H/L","stride"),("[]","page"),("enter","type"),
                         ("{}","device"),("v","panel"),("~","lfo"),("M","learn"),("esc","back"),("*","star")]
                },
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.locked =>
                if nav.open_fx_type() == Some(FxType::Eq) {
                    vec![("jk","control"),("hl","adjust"),("H/L","stride"),("esc","release")]
                } else {
                    vec![("hl","adjust"),("H/L","stride"),("esc","release")]
                },
            // The Tonnetz adds its own three: home, start here, stop.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.midi_slot.and_then(|s| nav.current_track()?.midi_fx.get(s).map(|i| i.fx_type))
                    == Some(crate::state::MidiFxType::Tonnetz) =>
                // Six, so the bar is whole at 60 columns: h/l turns a
                // knob as on every panel. On the pads, r learns the grid
                // in bypass's place (b still bypasses).
                if tonnetz_on_pads(nav) {
                    vec![("jk","knob"),("g","home"),("G","set"),("x","stop"),("r","learn"),("esc","back")]
                } else {
                    vec![("jk","knob"),("g","home"),("G","set"),("x","stop"),("b","byp"),("esc","back")]
                },
            // The wingman's panel has one row: the track it follows.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.midi_slot.and_then(|s| nav.current_track()?.midi_fx.get(s).map(|i| i.fx_type))
                    == Some(crate::state::MidiFxType::Wingman) =>
                vec![("hl","source"),("enter","list"),("m","off/on"),("esc","back")],
            // A MIDI effect's panel (chord, chordulator, arp) is a knob
            // list: j/k picks, h/l turns. Without this it fell through to
            // the EQ's band hints, which name keys that do nothing here.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.midi_slot.is_some() =>
                vec![("jk","knob"),("hl","adjust"),("H/L","stride"),
                     ("enter","hold"),("b","byp"),("esc","back")],
            // On the sidechain's source row: what the row is for, in a
            // word, and the list Enter opens.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Compressor)
                && nav.clip_view.fx.band == crate::ui::fx::COMP_ROW_KEY =>
                vec![("hl","what ducks this"),("enter","pick"),("jk","knob"),("v","face"),("b","byp"),("esc","back")],
            // The compressor's panel is a column of knobs with the
            // sidechain's rows under them, so `j`/`k` picks and `h`/`l` turns
            // — the opposite of what the EQ's grid wants out of the same keys.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Compressor) =>
                vec![("jk","knob"),("hl","adjust"),("w","presets"),("H/L","stride"),
                     ("enter","hold"),("v","face"),("~","lfo"),("b","byp"),("esc","back")],
            // The limiter: on its listen row Enter is the switch, as on the
            // compressor's key-listen row; on the master, A aims the song.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Limiter)
                && nav.clip_view.fx.band == crate::ui::fx::LIMITER_ROW_LISTEN =>
                vec![("enter","listen"),("hl","off/matched/delta"),("jk","knob"),("b","byp"),("esc","back")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Limiter) =>
                if nav.current_track().is_some_and(crate::state::TrackState::is_master) {
                    vec![("jk","knob"),("hl","turn"),("H/L","stride"),("A","aim -14"),("~","lfo"),("b","byp"),("esc","back")]
                } else {
                    vec![("jk","knob"),("hl","turn"),("H/L","stride"),("enter","hold"),("~","lfo"),("b","byp"),("esc","back")]
                },
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Vocoder) => crate::ui::fx::vocoder_hints(nav),
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Filter) => crate::ui::fx::filter_hints(nav),
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Gate) => crate::ui::fx::gate_hints(nav),
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Tune) => crate::ui::fx::tune_hints(nav),
            // The EQ: the same keys at every width.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Eq) =>
                vec![("jk","band"),("hl","freq"),("w","presets"),("H/L","stride"),("enter","hold"),
                     ("v","face"),("1-8","band"),("~","lfo"),("esc","back")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll =>
                vec![("jk","knob"),("hl","adjust"),("w","presets"),("H/L","stride"),("enter","hold"),
                     ("~","lfo"),("b","byp"),("esc","back")],

            // The step grid, band by band. A locked knob says only what it
            // can do, because it is the only thing that can be done.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Sequencer
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.sequencer.locked =>
                vec![("hl","turn"),("H/L","stride"),("esc","release")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Sequencer
                && nav.clip_view.focus == ClipViewFocus::PianoRoll =>
                match nav.clip_view.sequencer.band {
                    // The rows are sounds on a kit and voices on a keyboard,
                    // and j/k walks them either way.
                    // Trimmed to what fits beside the pane-jump hints on a
                    // 120-column terminal — a hint bar that runs into its
                    // neighbour reads as "b·boun", which hints at nothing.
                    SeqBand::Grid if nav.current_track()
                        .and_then(|t| t.sequencer.as_deref())
                        .is_some_and(|s| !s.pattern().lanes[0].is_pitched()) => vec![
                        ("hl","step"),("jk","sound"),("n","hit"),("enter","edit"),
                        ("a","acc"),("t","play"),("%","chance"),("<>","turn"),
                    ],
                    SeqBand::Grid => vec![
                        ("hl","step"),("jk","row"),("n","hit"),("enter","edit"),
                        ("a","acc"),("t","play"),("%","chance"),("<>","turn"),
                    ],
                    SeqBand::Step => vec![
                        ("hl","knob"),("enter","hold"),("jk","band"),("_","tie"),
                        ("n","hit"),("a","accent"),("%","chance"),
                    ],
                    SeqBand::Pattern => vec![
                        ("hl","knob"),("enter","hold"),("jk","band"),("[]","lane"),
                    ],
                    SeqBand::Slots => vec![
                        ("hl","slot"),("enter","queue"),("c","chain"),("y/p","copy"),
                        ("X","clear"),("jk","band"),
                    ],
                },
            // Source mode has three keys and that is the whole list, which
            // is the point: everything else is a performance. Only while
            // the pad map has the keys, though — the tag above says the
            // mode is on from any tab, but on the FX tab it is the FX
            // panel's keys that answer.
            Pane::ClipView if in_source && in_pads =>
                vec![("r", if nav.sampler_source.as_deref().is_some_and(|m| m.is_armed()) {
                    "end take"
                } else {
                    "record"
                }), ("i","instrument"), ("esc","sampler")],
            // The chop screen: rows and a way to land, or — holding a cut —
            // the brace's two edges and the unit.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.chop_here().is_some_and(|c| c.held) =>
                vec![("hl","cut"),("H/L","end"),("jk","unit"),("esc","let go")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.chop_here().is_some() =>
                vec![("jk","row"),("hl","change"),("enter","hold"),("a/d","add/del"),
                     ("p","play"),("c","land"),("esc","cancel")],
            // The trim strip. `h`/`l` take an edge rather than a pad, which
            // is the one thing about this mode a player has to know.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.sampler.trim.is_some() =>
                vec![("hl","start"),("H/L","end"),("jk","unit"),("z","snap"),
                     ("r","rev"),("t","loop"),("esc","back")],
            // A held span is the loop brace, so it says so: `H`/`L` are the
            // other edge here, not a stride, and a player who read the
            // knob's line would move the wrong end.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.sampler.locked
                && in_keys_mode
                && nav.clip_view.sampler.knob == 0 =>
                vec![("hl","low edge"),("H/L","high edge"),("esc","release")],
            // A held tempo: its stride is half and double, and a number
            // types straight in.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.sampler.locked
                && nav.clip_view.sampler.knob == phosphor_app::sampler::knobs::PadKnob::BPM_SLOT =>
                vec![("hl","\u{00b1}1"),("H/L","\u{00bd} \u{00d7}2"),("0-9","type"),("esc","release")],
            // The pad map. `h`/`l` walk the keyboard until a knob is held,
            // which is the one thing about this tab a player has to know.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.sampler.locked =>
                vec![("hl","turn"),("H/L","stride"),("esc","release")],
            // Keys mode: the four keys a pad map has no word for, and `K`
            // to put it back.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && in_keys_mode =>
                vec![("hl","key"),("jk","knob"),("w/o/s","zone"),("D","drop"),
                     ("a","load"),("R","root"),("K","pads")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Pads
                && nav.clip_view.focus == ClipViewFocus::PianoRoll =>
                vec![("hl","pad"),("jk","knob"),("[]","layer"),("i","source"),
                     ("a","load"),("t","trim"),("c","chop"),("y/p","copy"),("K","keys")],
            // Note editing: proximity nav, selection, and the velocity ride.
            // The everyday keys first, so a narrow bar keeps them: strides
            // and chance are the ones it can lose.
            Pane::ClipView if nav.clip_view.piano_roll.edit_mode =>
                vec![("hjkl","note"),("enter","sel"),(",.","vel"),("m","mute"),
                     ("d","del"),("esc","exit"),("%","chance"),("<>","vel\u{00b1}")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig
                && nav.current_track().is_some_and(|t| t.external_out().is_some() || (t.dream_track().is_some() && nav.dream.hardware.is_some())) =>
                if nav.midi_out.chooser.is_some() {
                    vec![("jk","move"),("enter","pick"),("esc","back")]
                } else {
                    vec![("jk","field"),("hl","change"),("H/L","by more"),("enter","port list"),("spc !","panic"),("esc","back")]
                },
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig
                && nav.current_track().is_some_and(|t| t.dream_track().is_some()) =>
            {
                let newer = nav
                    .current_track()
                    .and_then(|t| t.dream_track())
                    .is_some_and(|d| d.link(&nav.dream.library) == phosphor_app::dream::snapshot::Link::Newer);
                // A terminal this narrow draws the layer table with some of
                // its columns folded away (`ui::device::dream`): h/l brings
                // each into view.
                nav.dream.keys(newer, area.width < 74)
            }
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig
                && nav.clip_view.synth_locked =>
                vec![("hl","turn"),("H/L","stride"),("enter","type"),("esc","release")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig =>
                if let Some(channel_page) = cs80_page(nav) {
                    cs80_keys(vec![("jk","select"),("hl","adjust"),("w","presets"),("H/L","stride"),("[]","section"),("enter","hold"),
                         ("v","face"),("~","lfo"),("M","learn"),("esc","back"),("*","star")], channel_page)
                } else if nav.wavetable_panel().is_some() {
                    with_page_keys(nav, vec![("jk","select"),("hl","adjust"),("w","presets"),("a","mod"),("A","routings"),("[]","section"),
                         ("enter","hold"),("v","face"),("~","lfo"),("H/L","stride"),("M","learn"),("esc","back"),("*","star")])
                } else if nav.face_device_here().is_some() {
                    vec![("jk","select"),("hl","adjust"),("w","presets"),("H/L","stride"),("[]","section"),("enter","hold"),
                         ("v","face"),("~","lfo"),("M","learn"),("esc","back"),("*","star")]
                } else {
                    vec![("jk","select"),("hl","adjust"),("w","presets"),("H/L","stride"),("[]","section"),("enter","hold"),
                         ("~","lfo"),("M","learn"),("esc","back"),("*","star")]
                },
            // The roll's settings: a short list, its own keys — not the
            // roll's, which this tab shares a focus with.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::Settings =>
                vec![("jk","setting"),("hl","adjust"),("tab","tabs"),("esc","back")],
            // The narrow column as the panel's index.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.synth_column_is_index() =>
                vec![("jk","section"),("l","panel"),("tab","tabs"),("esc","back")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.piano_roll.focus == PianoRollFocus::Row =>
                vec![("hl","left\u{2194}"),("H/L","right\u{2194}"),("jk","note"),("n","draw"),("esc","col")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.piano_roll.focus == PianoRollFocus::Selected =>
                vec![("hl","left\u{2194}"),("H/L","right\u{2194}"),("jk","\u{2193}row"),("esc","nav")],
            // The lane under the notes has the keys: the same keys whatever
            // it shows, but for what d does to it.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::PianoRoll
                && nav.clip_view.piano_roll.automation_focus =>
                if nav.clip_view.piano_roll.lane_is_velocity() {
                    vec![("kj","vel"),("hl","col"),("esc","close"),("[]","lane"),("A","notes"),
                         ("K/J","stride"),("r","ramp"),("d","reset")]
                } else {
                    vec![("kj","draw"),("hl","col"),("esc","close"),("[]","lane"),("A","notes"),
                         ("K/J","stride"),("r","ramp"),("d","clear")]
                },
            // A highlight: the tools that act on it, the way out first.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.piano_roll.has_highlights() =>
                vec![("esc","drop"),("Q","quant"),(";","groove"),("D","dup"),("t","chop"),("F","fit"),
                     ("?","more"),("hjkl","move"),("enter","stretch"),("d","del")],
            // A pattern clip's roll reads, and its two keys are the text
            // and the print.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::PianoRoll
                && nav.active_clip().is_some_and(phosphor_app::state::Clip::is_pattern) =>
                vec![("\"","pattern"),("c","print to notes"),("hl","col"),("z/Z","zoom"),("w","whole"),("()","clip"),
                     ("tab","tabs"),("esc","back")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll => {
                // The fold early, so the smallest terminal still shows it —
                // a folded roll must always say how to unfold — and the
                // snap, when it is off, for the same reason.
                // The zoom next: a long clip is the reason to look down here.
                let mut keys = vec![("hl","col"),("z/Z","zoom"),("H/L","highlight"),
                     ("f", if nav.clip_view.piano_roll.folded { "unfold" } else { "fold" }),
                     ("F","fit"),("?","tools"),("w","whole"),("()","clip"),("G","bar"),
                     ("d","del hl"),("A","lane"),(",.","vel"),("1-9","jump"),("enter","sel")];
                if nav.clip_view.piano_roll.snap_enabled {
                    keys.push(("#", "snap off"));
                } else {
                    keys.insert(4, ("#", "snap on"));
                }
                keys
            }
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::Synth =>
                vec![("jk","nav"),("hl","panel"),("w","presets"),("~","lfo"),("M","learn"),("tab","tabs"),("esc","back"),
                     ("*","star")],
            Pane::ClipView => vec![("jk","nav"),("hl","panel"),("tab","tabs"),("esc","back")],
        }
    };
    let mut keys = fx_signal_hints(nav, program_hints(nav, keys));
    // While a count-in runs, Esc calls it off before anything else it
    // does, so the hints say so first and the rest of what is up keeps
    // its own keys.
    if nav.counting_in.is_some() {
        keys.retain(|hint| hint.0 != "esc");
        keys.insert(0, ("esc", "cancels count-in"));
    }
    // One hint's width: its key, the dot, its word, and the gap after it.
    let hint_width = |(k, v): &(&str, &str)| k.chars().count() + d.chars().count() + v.chars().count() + 2;
    // The keys of the mode at hand matter more than the pane jumps, which
    // Space+H also lists: when the keys do not fit their share of the bar —
    // a 60-column terminal, or a mode with many keys — they take the whole
    // bar. The ruler owns every key but Space, so it always does.
    let keys_width: usize = keys.iter().map(hint_width).sum();
    // So does the tour's card: it takes every key, and a pane named here
    // would be a key that does nothing while it is up.
    let whole_bar = nav.ruler.open || nav.tour.is_open() || keys_width > usize::from(cols[1].width);
    let room = if whole_bar {
        Rect::new(cols[1].x, area.y, area.right().saturating_sub(cols[1].x), area.height)
    } else {
        cols[1]
    };
    // Whole hints only, in the order they are listed — the way out comes
    // early in every list — so a narrow bar drops the last ones rather than
    // cutting one in half ("+/-·" with nothing after it).
    let mut used = 0;
    let ks: Vec<Span> = keys
        .iter()
        .take_while(|hint| {
            let fits = used + hint_width(hint) <= usize::from(room.width) + 2;
            // Each key of a hint is a button for that key, at the cells it
            // is drawn in: a pair's own letters, or a lone key's whole
            // hint, its word too.
            if fits {
                let x = room.x + used as u16;
                let whole = hint_width(hint) as u16 - 2;
                hit::hint_keys(hint.0, |offset, width, code, mods| {
                    let width = if hint.0.chars().count() as u16 == width { whole } else { width };
                    hits.add(Rect::new(x + offset, area.y, width, 1).intersection(room), Target::Key(code, mods));
                });
            }
            used += hint_width(hint);
            fits
        })
        // The Glow hint: the key in the accent, so the eye finds the keys
        // down the row, and its word a step quieter beside it.
        .flat_map(|(k, v)| {
            vec![
                Span::styled(*k, theme::key_hint()),
                Span::styled(format!("{d}{v}  "), theme::quiet()),
            ]
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(ks)), room);
    if whole_bar {
        return;
    }

    // The clip number being typed comes first: the pane list fills the
    // cell, and whatever followed it — the number, and a `:q` that was
    // never a key — was cut off the end and never seen.
    let mut right: Vec<Span> = Vec::new();
    let nb = nav.number_buf.display();
    if !nb.is_empty() {
        right.push(Span::styled("clip:", theme::quiet()));
        right.push(Span::styled(nb.to_string(), theme::amber_bright().add_modifier(Modifier::BOLD)));
        right.push(Span::styled("_ ", theme::amber()));
    }
    let mut panes = [(0, 0, Pane::Transport); 3];
    for (i, p) in [Pane::Transport, Pane::Tracks, Pane::ClipView].into_iter().enumerate() {
        let a = nav.focused_pane == p;
        let s = if a { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::quiet() };
        let gap = if p == Pane::ClipView { "" } else { "  " };
        let from = right.iter().map(Span::width).sum::<usize>();
        right.push(Span::styled(format!("spc+{}", p.number()), s));
        let word = if a { theme::amber() } else { theme::muted() };
        right.push(Span::styled(format!("{d}{}", p.label()), word));
        panes[i] = (from, right.iter().map(Span::width).sum::<usize>() - from, p);
        right.push(Span::styled(gap, word));
    }
    // Each pane's name focuses it, where the right-aligned line put it.
    let line = fit_line(Line::from(right), usize::from(cols[2].width));
    let start = cols[2].right().saturating_sub(line.width() as u16);
    for (from, width, p) in panes {
        let rect = Rect::new(start.saturating_add(from as u16), area.y, width as u16, 1).intersection(cols[2]);
        hits.add(rect, Target::Pane(p));
    }
    frame.render_widget(Paragraph::new(line).alignment(Alignment::Right), cols[2]);
}

