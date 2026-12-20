//! UI rendering: bottom bar.

use super::*;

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
                    format!("move a knob or press a pad on your controller for {}\u{2026}", target.label()),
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
    // are the moment's business in a way a standing notice is not.
    if let Some(newer) = nav.update_notice().filter(|_| nav.number_buf.display().is_empty()) {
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
    // The computer keyboard's hints name its keys — a learned layout's
    // own — and say where it is: the octave and the velocity.
    let computer_keys = nav.computer_keys_play().then(|| {
        use phosphor_app::computer_keys::NOTES;
        let k = &nav.computer_keys;
        let pair = |a: usize, b: usize| format!("{}{}", k.key(a), k.key(b));
        [
            format!("{}\u{2013}{}", k.key(0), k.key(NOTES - 1)),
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
    let keys: Vec<(&str, &str)> = if nav.confirm_modal.open {
        vec![("y","yes"),("n","no"),("esc","no")]
    } else if nav.input_modal.open {
        vec![("enter","ok"),("esc","cancel")]
    // So does a box over the panes: the pane's hints left under it would be
    // buttons typing into the box. A picker's keys are its own footer's.
    } else if nav.file_picker.open {
        footer(nav.file_picker.footer())
    } else if nav.preset_modal.open {
        footer(super::overlays::PRESET_KEYS)
    } else if !nav.space_menu.open
        && (nav.quantize_modal.open || nav.prog_editor.open || nav.midi_learn.list_open
            || nav.fx_menu.open || nav.plugin_browser().is_some())
    {
        vec![("esc","close")]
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
        vec![("\u{2191}\u{2193}","move"),("enter","add"),("tab","patches"),("esc","clear"),("\u{2190}\u{2192}","column")]
    } else if nav.instrument_modal.open {
        let enter = if nav.instrument_modal.target == crate::state::InstrumentPick::NewTrack { "add" } else { "choose" };
        // The way out early, so 60 columns keep it to click.
        vec![("jk","move"),("enter",enter),("esc","close"),("hl","family\u{b7}patches"),("/","filter"),
             ("f","favourite"),("1-4","recent")]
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
    } else if nav.audio_setup.open {
        vec![("hl","nudge"),("H/L","by 10"),("t","tone"),("esc","close"),("o","cue")]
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
             ("enter","brace"),("J/K","move"),("y/p","copy/stamp"),("e","end")]
    } else if nav.ruler.open {
        use phosphor_app::state::ruler::RulerRow;
        // The way out early, so a narrow terminal still shows it.
        let mut keys = vec![("hl","move"),("jk","row"),("a","add"),("d","delete"),("esc","close"),("enter","hold")];
        match nav.ruler.row {
            RulerRow::Tempo => keys.extend([("r","ramp"),("g","beats")]),
            RulerRow::Chords => keys.extend([("r","learn"),("P","progression"),("g","beats")]),
            // The sections row has its own keys, above.
            RulerRow::Signature | RulerRow::Section => {}
        }
        keys.extend([("y/p","copy/paste"),("+/-","bpm")]);
        keys
    } else if nav.loop_editor.active {
        let toggle = if nav.loop_editor.enabled { "off" } else { "on" };
        // The switch and the way out early, so 60 columns keep them to
        // click: the brace's ends are dragged on the bar numbers anyway.
        vec![
            ("hl","start"),("H/L","end"),("enter", toggle),("esc","done"),("jk","slide"),("g","grid"),
            ("c","clip"),("a","all"),("y","lift"),("x","cut"),("p/P","stamp/layer"),("2-9","times"),("z","fit"),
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
            Pane::Transport => vec![("hl","nav"),("enter","sel"),("+/-","bpm"),("tab","pane")],
            // A held fader, pan or send: a press and a stride.
            Pane::Tracks if nav.element_locked && matches!(nav.track_element,
                TrackElement::Volume | TrackElement::Pan | TrackElement::SendA | TrackElement::SendB) =>
                vec![("hl","turn"),("H/L","stride"),("esc","release")],
            // On a fader, pan or send, `M` teaches a controller's knob to
            // move it.
            Pane::Tracks if nav.track_selected && matches!(nav.track_element,
                TrackElement::Volume | TrackElement::Pan | TrackElement::SendA | TrackElement::SendB) =>
                vec![("hl","clip"),("~","lfo"),("M","learn knob"),("m","mute"),("s","solo"),("r","arm"),("esc","back")],
            // An audio clip held: its own keys, not a roll's.
            Pane::Tracks if nav.element_locked && nav.active_clip().is_some_and(|c| c.audio.is_some()) =>
                vec![("hl","move"),("[]","take"),("jk","gain"),("w","sync"),("<>","bpm"),("y/p","copy"),("esc","release")],
            // A MIDI clip held: the keys that move, trim, copy and double it —
            // not the row's mute, solo and arm, which a held clip ignores.
            // A linked one: the way out of its group is one key.
            Pane::Tracks if nav.element_locked && matches!(nav.track_element, TrackElement::Clip(_))
                && nav.clip_view_target.is_some_and(|(t, c)| !nav.link_copies(t, c).is_empty()) =>
                vec![("hl","move"),("H/L","end"),("c","own"),("esc","release"),("ctrl hl","start"),("o","loop"),("y/p","copy"),("D","link")],
            Pane::Tracks if nav.element_locked && matches!(nav.track_element, TrackElement::Clip(_)) =>
                vec![("hl","move"),("H/L","end"),("ctrl hl","start"),("esc","release"),("o","loop"),("y/p","copy"),("d","dup"),("D","link"),("S","split")],
            Pane::Tracks if nav.track_selected && nav.track_element == TrackElement::Input =>
                vec![("enter","input"),("i","monitor"),("r","arm"),("R","rec"),("esc","back")],
            Pane::Tracks if nav.track_selected && nav.track_element == TrackElement::Follow =>
                vec![("enter","follow"),("spc t","chords"),("hl","cell"),("esc","back")],
            Pane::Tracks if nav.track_selected => vec![("hl","clip"),("m","mute"),("s","solo"),("r","arm"),("R","rec"),("esc","back"),
                                                        ("S","split"),("t","razor")],
            Pane::Tracks if nav.track_anchor.is_some() => vec![("J/K","widen"),("g","group"),("esc","clear")],
            Pane::Tracks => vec![("jk","track"),("enter","sel"),("m","mute"),("s","solo"),("r","arm"),("R","rec"),
                                 ("g","group"),("f","fold"),("F","freeze"),("z/Z","zoom"),("[]","scroll"),("t","razor")],
            // An audio track's clip view: its takes and its gain.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll && nav.clip_view_is_audio() =>
                vec![("[]","take"),("jk","gain"),("w","sync"),("<>","bpm"),("r","arm"),("R","rec"),("i","monitor"),("esc","back")],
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
            // The effect chain, and the panel behind a slot.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::TrackFx =>
                vec![("jk","slot"),("enter","open"),("b","byp"),("[]","order"),
                     ("d","remove"),("a","add")],
            // A face: the panel's own keys, the everyday ones first. A
            // built-in effect's knobs are not learned, so only an
            // instrument's face offers `M`.
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.face_here().is_some() =>
                if nav.clip_view.clip_tab == ClipTab::Fx {
                    vec![("jk","knob"),("hl","turn"),("H/L","stride"),("[]","page"),("enter","type"),
                         ("b","byp"),("{}","device"),("v","panel"),("~","lfo"),("esc","back")]
                } else {
                    vec![("jk","knob"),("hl","turn"),("H/L","stride"),("[]","page"),("enter","type"),
                         ("{}","device"),("v","panel"),("~","lfo"),("M","learn"),("esc","back")]
                },
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.locked =>
                if nav.open_fx_type() == Some(FxType::Eq) {
                    vec![("jk","control"),("hl","adjust"),("H/L","stride"),("esc","release")]
                } else {
                    vec![("hl","adjust"),("H/L","stride"),("esc","release")]
                },
            // A MIDI effect's panel (chord, chordulator, arp) is a knob
            // list: j/k picks, h/l turns. Without this it fell through to
            // the EQ's band hints, which name keys that do nothing here.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.fx.midi_slot.is_some() =>
                vec![("jk","knob"),("hl","adjust"),("H/L","stride"),
                     ("enter","hold"),("b","byp"),("esc","back")],
            // The compressor's panel is a column of knobs with two routing
            // rows under them, so `j`/`k` picks and `h`/`l` turns — which is
            // the opposite of what the EQ's grid wants out of the same keys.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Compressor) =>
                vec![("jk","knob"),("hl","adjust"),("H/L","stride"),
                     ("enter","hold"),("v","face"),("~","lfo"),("b","byp"),("esc","back")],
            // The EQ: the same keys at every width.
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.open_fx_type() == Some(FxType::Eq) =>
                vec![("jk","band"),("hl","freq"),("H/L","stride"),("enter","hold"),
                     ("v","face"),("1-8","band"),("~","lfo"),("esc","back")],
            Pane::ClipView if nav.clip_view.clip_tab == ClipTab::Fx
                && nav.clip_view.focus == ClipViewFocus::PianoRoll =>
                vec![("jk","knob"),("hl","adjust"),("H/L","stride"),("enter","hold"),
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
                && nav.clip_view.synth_locked =>
                vec![("hl","turn"),("H/L","stride"),("enter","type"),("esc","release")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll
                && nav.clip_view.clip_tab == ClipTab::InstConfig =>
                if nav.face_device_here().is_some() {
                    vec![("jk","select"),("hl","adjust"),("H/L","stride"),("[]","section"),("enter","hold"),
                         ("v","face"),("~","lfo"),("M","learn"),("esc","back")]
                } else {
                    vec![("jk","select"),("hl","adjust"),("H/L","stride"),("[]","section"),("enter","hold"),
                         ("~","lfo"),("M","learn"),("esc","back")]
                },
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
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::PianoRoll =>
                // The fold early, so the smallest terminal still shows it —
                // a folded roll must always say how to unfold.
                vec![("hl","col"),("H/L","highlight"),
                     ("f", if nav.clip_view.piano_roll.folded { "unfold" } else { "fold" }),
                     ("d","del hl"),("A","lane"),(",.","vel"),("1-9","jump"),("enter","sel")],
            Pane::ClipView if nav.clip_view.focus == ClipViewFocus::FxPanel
                && nav.clip_view.fx_panel_tab == FxPanelTab::Synth =>
                vec![("jk","nav"),("hl","panel"),("~","lfo"),("M","learn"),("tab","tabs"),("esc","back")],
            Pane::ClipView => vec![("jk","nav"),("hl","panel"),("tab","tabs"),("esc","back")],
        }
    };
    // One hint's width: its key, the dot, its word, and the gap after it.
    let hint_width = |(k, v): &(&str, &str)| k.chars().count() + d.chars().count() + v.chars().count() + 2;
    // The keys of the mode at hand matter more than the pane jumps, which
    // Space+H also lists: when the keys do not fit their share of the bar —
    // a 60-column terminal, or a mode with many keys — they take the whole
    // bar. The ruler owns every key but Space, so it always does.
    let keys_width: usize = keys.iter().map(hint_width).sum();
    let whole_bar = nav.ruler.open || keys_width > usize::from(cols[1].width);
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

pub(super) fn grid_to_lines(grid: Vec<Vec<(char, Style)>>) -> Vec<Line<'static>> {
    grid.into_iter().map(|row| {
        let mut spans: Vec<Span> = Vec::new();
        let mut text = String::new();
        let mut cs = theme::bg();
        for (ch, s) in row {
            if s == cs { text.push(ch); }
            else {
                if !text.is_empty() { spans.push(Span::styled(std::mem::take(&mut text), cs)); }
                cs = s; text.push(ch);
            }
        }
        if !text.is_empty() { spans.push(Span::styled(text, cs)); }
        Line::from(spans)
    }).collect()
}

pub(super) fn is_black_key(n: u8) -> bool { matches!(n%12, 1|3|6|8|10) }

/// Where the keys are, as far as the bottom bar's tag and hints care.
struct Where {
    in_grid: bool,
    in_pads: bool,
    in_source: bool,
    in_keys_mode: bool,
}

impl Where {
    fn of(nav: &NavState) -> Self {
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
    if nav.midi_learn.armed.is_some() {
        ("-- LEARN --", blinking())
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
            (_, false) => ("-- PAD SOURCE --", theme::amber_bright()),
            (_, true) => ("-- PAD \u{b7} FILTER --", theme::amber_bright()),
        }
    } else if nav.lfo.open.is_some() {
        ("-- LFO --", theme::amber_bright())
    } else if nav.control_search.is_some() {
        ("-- FIND --", theme::amber_bright())
    } else if nav.export.open {
        ("-- EXPORT --", theme::amber_bright())
    } else if nav.audio_setup.open {
        ("-- AUDIO --", theme::amber_bright())
    } else if nav.versions.open {
        ("-- VERSIONS --", theme::amber_bright())
    } else if nav.history.open {
        ("-- HISTORY --", theme::amber_bright())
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
        ("-- LOOP --", Style::default().fg(Color::Rgb(80, 180, 80)).bg(theme::bg_val()))
    } else if nav.razor.on {
        ("-- RAZOR --", theme::amber_bright())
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
    } else {
        ("-- NORMAL --", theme::normal())
    }
}
