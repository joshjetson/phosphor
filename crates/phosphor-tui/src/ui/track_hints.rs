//! UI rendering: the bottom bar's keys for the tracks pane — the row, its
//! cells, a held clip, a selection — one concern apart from the rest of
//! `bottom_bar`, which picks this list when the keys are on the tracks.

use super::*;

/// The keys for where the cursor stands on the tracks pane. `send` is the
/// send under it, as the hint bar names it — `send A → rvb`, `35%` — when
/// it is on one.
pub(super) fn track_hints<'a>(nav: &NavState, send: Option<(&'a str, &'a str)>) -> Vec<(&'a str, &'a str)> {
    let on = |cell: TrackElement| nav.track_selected && nav.track_element == cell;
    let on_mix = matches!(nav.track_element, TrackElement::Volume | TrackElement::Pan | TrackElement::SendA | TrackElement::SendB);
    let held_clip = nav.element_locked && matches!(nav.track_element, TrackElement::Clip(_));
    // F toggles: on a frozen track it is the way back.
    let freeze = if nav.current_track().is_some_and(|t| t.frozen.is_some()) { "unfreeze" } else { "freeze" };
    match send {
        // A held send: its amount, a press, a stride and a typed value.
        Some(named) if nav.element_locked => return vec![named, ("hl", "1%"), ("H/L", "10%"), ("0-9", "type"), ("esc", "release")],
        // On a send: what it feeds, then how to turn it — and, where a
        // song has more returns than the row's two cells, where the rest
        // are.
        // A hardware synth's send holds nothing: no keys to turn it.
        Some(named) if nav.current_track().is_some_and(|t| t.external_out().is_some()) => {
            return vec![named, ("sends", "need audio"), ("hl", "cell"), ("esc", "back")];
        }
        Some(named) => {
            let mut keys = vec![named, ("enter", "hold"), ("hl", "cell")];
            if nav.returns().count() > 2 {
                keys.push(("fx cell", "every send"));
            }
            keys.extend([("~", "lfo"), ("M", "learn knob"), ("dbl-click", "type"), ("esc", "back")]);
            return keys;
        }
        None => {}
    }
    if nav.take_lanes.is_open() && nav.take_lanes.swipe.is_some() {
        // A swipe running: stretch it, then the take plays there.
        vec![("hl", "stretch"), ("H/L", "bar"), ("enter", "take plays here"), ("esc", "cancel")]
    } else if nav.take_lanes.is_open() {
        // A comp's take lanes.
        vec![
            ("jk", "take"), ("hl", "walk"), ("enter", "swipe"), ("t", "brace"), ("s", "hear"), ("c", "print"),
            ("[]", "whole"), ("d", "delete"), ("esc", "close"),
        ]
    } else if nav.lane_has_keys() && nav.automation.held.is_some() {
        // A point held on a lane.
        vec![("hl", "move"), ("jk", "value"), ("JK", "big"), (",.", "bend"), ("d", "delete"), ("esc", "let go")]
    } else if nav.lane_has_keys() {
        // A lane with the keys.
        vec![
            ("hl", "walk"), ("jk", "draw"), ("a", "point"), ("enter", "hold"), ("H/L", "next pt"), (",.", "bend"),
            ("|", "step"), ("d", "delete"), ("y/p", "copy"), ("c", "pick"), ("[]", "lane"), ("\u{232b}", "re-enable"), ("esc", "back"),
        ]
    } else if nav.cursor_on_lane() {
        // On a lane row.
        vec![("enter", "draw"), ("jk", "rows"), ("c", "pick"), ("[]", "lane"), ("\u{232b}", "re-enable"), ("A", "hide"), ("esc", "track")]
    } else if nav.element_locked && on_mix {
        // A held fader, pan or send: a press and a stride.
        vec![("hl", "turn"), ("H/L", "stride"), ("esc", "release")]
    } else if on(TrackElement::PrePost) {
        // A return's pre/post switch.
        vec![("enter", "pre\u{b7}post"), ("hl", "cell"), ("m", "mute"), ("a", "add return"), ("d", "delete"), ("esc", "back")]
    } else if on(TrackElement::MoreSends) {
        // A track's `+n`: its sends past B.
        vec![("enter", "every send"), ("hl", "cell"), ("esc", "back")]
    } else if on(TrackElement::Mono) {
        // The master's mono check.
        vec![("enter", "mono check"), ("hl", "cell"), ("m", "mute"), ("a", "add return"), ("esc", "back")]
    } else if nav.current_track().is_some_and(TrackState::is_bus) && !nav.tracks.iter().any(|t| !t.is_bus()) {
        // A new song's cursor starts on return A, where `a` adds a return:
        // the way to a first track is said first. A walk of the rows, a
        // handful in a song this empty.
        vec![("spc a", "add a track"), ("a", "add return here"), ("enter", "open"), ("m", "mute"), ("?", "menu")]
    } else if nav.track_selected && nav.current_track().is_some_and(TrackState::is_bus) {
        // A return's row or the master's: no solo, no arm.
        vec![("hl", "cell"), ("jk", "track"), ("enter", "open"), ("m", "mute"), ("a", "add return"), ("n", "name"), ("d", "delete"), ("?", "menu"), ("esc", "back")]
    } else if nav.track_selected && on_mix {
        // On a fader, pan or send, `M` teaches a controller's knob to
        // move it.
        vec![("hl", "clip"), ("jk", "track"), ("~", "lfo"), ("M", "learn knob"), ("m", "mute"), ("s", "solo"), ("r", "arm"), ("esc", "back")]
    } else if let Some(mode) = nav.fade_mode.filter(|_| nav.element_locked) {
        // The fades mode: first what the shape in focus is for — on a
        // crossfade, the material its law suits — then the handles.
        let mut keys = Vec::new();
        if let (TrackElement::Clip(idx), Some(track)) = (nav.track_element, nav.current_track()) {
            let slot = phosphor_app::state::audio_fade::slot(&track.clips, idx, mode.end);
            let fade = phosphor_app::state::audio_fade::fade_of(&track.clips, slot);
            if fade.is_on() {
                keys.push((fade.shape.name(), fade.shape.use_words(slot.cross)));
            }
        }
        keys.extend([("hl", "fade in"), ("H/L", "fade out"), ("jk", "shape"), ("x", "cross"), ("\u{232b}", "clear"), ("esc", "done")]);
        keys
    } else if nav.element_locked && nav.active_clip().is_some_and(|c| c.audio.is_some()) {
        // An audio clip held: its own keys, not a roll's.
        vec![
            ("hl", "move"), ("f", "fades"), ("[]", "take"), ("jk", "gain"), ("w", "sync"), ("e", "comp"), ("C", "chop"), ("y/p", "copy"),
            ("esc", "release"), ("F", "fade to \u{25b6}"), ("g", "join next"), ("<>", "bpm"),
        ]
    } else if held_clip && nav.clip_view_target.is_some_and(|(t, c)| !nav.link_copies(t, c).is_empty()) {
        // A MIDI clip held: the keys that move, trim, copy and double it —
        // not the row's mute, solo and arm, which a held clip ignores. A
        // linked one: the way out of its group is one key.
        vec![("hl", "move"), ("H/L", "end"), ("c", "own"), ("esc", "release"), ("ctrl hl", "start"), ("o", "loop"), ("y/p", "copy"), ("D", "link")]
    } else if nav.element_locked && nav.several_selected() {
        // Several held: they move together, and that is all.
        vec![("hl", "move"), ("JK", "track"), ("g", "join"), ("y", "copy"), ("d", "dup"), ("esc", "release")]
    } else if held_clip && nav.active_clip().is_some_and(phosphor_app::state::Clip::is_pattern) {
        // A pattern clip held: its text and its print, beside the moves.
        vec![
            ("hl", "move"), ("H/L", "end"), ("\"", "pattern"), ("c", "print"), ("esc", "release"), ("JK", "track"), ("y/p", "copy"),
            ("d", "dup"), ("D", "link"), ("S", "split"),
        ]
    } else if held_clip {
        vec![
            ("hl", "move"), ("H/L", "end"), ("ctrl hl", "start"), ("esc", "release"), ("JK", "track"), ("o", "loop"), ("y/p", "copy"),
            ("d", "dup"), ("D", "link"), ("g", "join next"), ("\"", "pattern"), ("S", "split"), ("C", "chop"),
        ]
    } else if nav.several_selected() {
        vec![("hl", "clip"), ("?", "menu"), ("H/L", "widen"), ("g", "join"), ("enter", "hold"), ("y", "copy"), ("d", "dup"), ("spc d", "delete"), ("esc", "clear"), ("J/K", "tracks")]
    } else if on(TrackElement::Input) {
        // On `sys` on a Mac, what it records is picked here too.
        let picks = nav.current_track().is_some_and(|t| t.input.is_computer()) && nav.audio_setup.computer.picks_apps();
        let mut keys = vec![("enter", "next input")];
        if picks {
            keys.push(("o", "pick app"));
        }
        keys.extend([("i", "monitor"), ("r", "arm"), ("R", "rec"), ("esc", "back")]);
        keys
    } else if on(TrackElement::Follow) {
        vec![("enter", "follow"), ("spc t", "chords"), ("hl", "cell"), ("esc", "back")]
    } else if nav.track_selected && matches!(nav.track_element, TrackElement::Clip(_)) {
        vec![
            ("hl", "clip"), ("jk", "track"), ("?", "menu"), ("m", "mute"), ("s", "solo"), ("r", "arm"), ("R", "rec"), ("esc", "back"),
            ("\"", "pattern"), ("H/L", "widen"), ("J/K", "tracks"), ("F", freeze), ("S", "split"), ("t", "razor"), ("#", "snap"), ("`", "grid"),
        ]
    } else if nav.track_selected {
        vec![
            ("hl", "clip"), ("jk", "track"), ("?", "menu"), ("m", "mute"), ("s", "solo"), ("r", "arm"), ("R", "rec"), ("esc", "back"),
            ("p", "paste"), ("\"", "pattern"), ("F", freeze),
            ("I", "import"), ("S", "split"), ("t", "razor"), ("#", "snap"), ("`", "grid"),
        ]
    } else if nav.track_anchor.is_some() {
        vec![("J/K", "widen"), ("g", "group"), ("esc", "clear")]
    } else if nav.scope_open() {
        // The scope up: the way to put it away first.
        vec![("esc", "close scope"), ("jk", "track"), ("enter", "sel"), ("m", "mute"), ("s", "solo"), ("r", "arm"), ("?", "menu")]
    } else {
        vec![
            // Bounce and freeze early: they are what a track row is for
            // once its part is done, and the bar keeps only what fits.
            ("jk", "track"), ("enter", "sel"), ("m", "mute"), ("s", "solo"), ("r", "arm"), ("b", "bounce"), ("F", freeze), ("R", "rec"),
            ("I", "import"), ("A", "automation"), ("g", "group"), ("f", "fold"), ("z/Z", "zoom"), ("[]", "scroll"), ("t", "razor"),
            ("?", "menu"), ("#", "snap"),
        ]
    }
}
