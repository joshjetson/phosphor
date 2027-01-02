//! The hint bar's line about what the pointer rests on: the thing, what a
//! click does, and the key that does the same — the key is the lesson.

use crossterm::event::KeyCode;
use phosphor_midi::note::note_name;

use super::{BracePart, Edge, KeyRoom, Target, ViewTab};
use crate::state::{NavState, SpaceAction, TrackElement, TransportElement};

/// The line for `target`; `None` where the thing says itself: a hint, a
/// menu row, a cover.
pub(crate) fn tip(target: Target, nav: &NavState) -> Option<String> {
    let d = "\u{00b7}";
    let select = |what: &str, double: &str, key: &str| format!("{what} {d} click selects {d} dbl-click {double} {d} key {key}");
    let toggle = |what: &str, key: &str| format!("{what} {d} click toggles {d} key {key}");
    let turn = |what: &str| format!("{what} {d} drag turns {d} dbl-click holds {d} key enter");
    Some(match target {
        Target::Cover
        | Target::Dismiss
        | Target::Sheet
        | Target::Pane(_)
        | Target::Key(..)
        | Target::TabKey(..)
        | Target::MenuRow(_)
        | Target::ContextRow(_)
        | Target::SideRow(_)
        | Target::PickRow(_)
        | Target::SourceRow(_) => {
            return None;
        }
        Target::Control(_)
        | Target::Handle(_)
        | Target::Nudge(..)
        | Target::Row(..)
        | Target::RowKey(..)
        | Target::Page(_)
        | Target::Answer(_)
        | Target::Drawbar { .. }
        | Target::CurvePlot
        | Target::TablePlot
        | Target::Envelope(_)
        | Target::EnvelopeHead(_)
        | Target::TakeLane(..)
        | Target::TakeHead(..)
        | Target::Action(SpaceAction::ReenableAutomation) => {
            return crate::ui::hit_tips::tip(target, nav);
        }
        // The waveform is a whole panel, not a thing to ring: its own row
        // of keys says what moves the markers.
        Target::Ruler | Target::RollRow { .. } | Target::RollHeader { .. } | Target::LaneRow { .. } | Target::Wave => return None,
        Target::ZoneRule { .. } => format!("zone {d} drag an end to move it {d} key h/l, H/L held"),
        Target::RollColumn(col) => format!("column {} {d} click puts the cursor there {d} key its number", col + 1),
        Target::MasterReading => format!("loudness {d} click measures again from now {d} key enter"),
        Target::Track(track, TrackElement::Clip(_)) | Target::ClipEdge(track, ..) | Target::FadeHandle(track, ..) | Target::ClipGain(track, _)
            if nav.razor.on =>
        {
            return crate::ui::hit_tips::razor_tip(track, nav);
        }
        Target::LaneCell { value, .. } => format!("{value} {d} click sets it {d} drag draws a line {d} key kj"),
        Target::RollCell { .. } => format!("empty {d} click draws a note {d} ctrl+drag selects {d} n"),
        Target::Overview => format!("whole clip {d} click goes there {d} drag an end zooms {d} z/Z"),
        Target::RollClip(false) => format!("previous clip on the track {d} click opens it {d} key ("),
        Target::RollClip(true) => format!("next clip on the track {d} click opens it {d} key )"),
        Target::Note(i) => {
            let name = nav.active_clip().and_then(|c| c.notes.get(i)).map_or(String::new(), |n| note_name(n.note));
            format!("{name} {d} drag moves {d} right-click deletes {d} d")
        }
        Target::NoteEnd(_) => format!("note end {d} drag stretches it {d} key H/L held"),
        Target::PitchNote(_) => format!("sung note {d} click picks it {d} drag up or down moves it {d} key j/k"),
        Target::NoteStart(_) => format!("note start {d} drag trims it {d} key h/l held"),
        Target::PianoKey(KeyRoom::Pads, note) => format!("pad {} {d} click plays and selects it", note_name(note)),
        Target::PianoKey(KeyRoom::Face, note) => format!("{} {d} click plays it {d} drag a key up for after touch", note_name(note)),
        Target::PianoKey(_, note) => format!("{} {d} click plays it", note_name(note)),
        Target::Ribbon => format!("ribbon {d} drag the ribbon to bend {d} lets go: back at once"),
        Target::Triangle(index) => crate::ui::tonnetz_panel::tip(nav, index)?,
        Target::PadTriangle(notes) => crate::ui::tonnetz_panel::pad_tip(nav, notes)?,
        Target::GridKey(key) => crate::ui::tonnetz_panel::grid_tip(nav, key)?,
        Target::Step(_, step) => format!("step {} {d} click toggles {d} drag paints {d} n", step + 1),
        Target::SeqLane(_) => format!("lane {d} click selects it {d} key [ ]"),
        Target::SeqStep(step) => format!("step {} {d} click puts the cursor on it {d} key its number", step + 1),
        Target::ClipEdge(_, _, Edge::Left) => format!("clip start {d} drag trims it {d} key ctrl+h/l held"),
        Target::ClipEdge(_, _, Edge::Right) => format!("clip end {d} drag stretches it {d} key H/L held"),
        Target::FadeHandle(track, clip, edge) => {
            let crossing = edge == Edge::Left
                && nav.tracks.get(track).is_some_and(|t| phosphor_app::state::audio_fade::crossing_in(&t.clips, clip));
            let what = match (crossing, edge) {
                (true, _) => "crossfade",
                (false, Edge::Left) => "fade in",
                (false, Edge::Right) => "fade out",
            };
            format!("{what} {d} drag \u{2194} length \u{2195} shape {d} dbl-click fades {d} key f held")
        }
        Target::ClipGain(..) => format!("clip gain {d} drag \u{2195} turns it {d} dbl-click 0 dB {d} key j/k in its view"),
        Target::Brace(BracePart::Start) => format!("loop start {d} drag moves it {d} key h/l"),
        Target::Brace(BracePart::End) => format!("loop end {d} drag moves it {d} key H/L"),
        Target::Brace(BracePart::Body) => format!("loop {d} drag slides it {d} key j/k"),
        Target::Strip(row) => format!("{} {d} click moves here {d} dbl-click a {d} right-click menu", row.label()),
        Target::Section(i) => {
            // Cut to leave the line its 60 columns, however long the name.
            let name = nav.tempo.sections().get(i).map_or("section", |p| &*p.name);
            let name = phosphor_app::state::elide_right(name, 30);
            format!("{name} {d} click jumps there {d} key ' {}", (i + 1) % 10)
        }
        Target::Tab(tab) => {
            let label = match tab {
                ViewTab::Side(t) => t.label(),
                ViewTab::Main(t) => t.label(),
            };
            format!("{label} tab {d} click opens {d} key tab")
        }
        Target::PlayStop => format!("play/stop {d} click plays or stops {d} key spc spc"),
        Target::SongStrip => format!("the whole song {d} click puts the playhead on that bar"),
        Target::RulerField(row) => format!("{} {d} click opens the ruler there {d} key spc t", row.label()),
        Target::Razor => format!("razor {d} click cuts clips {d} again stops {d} key t"),
        Target::Playground(spot) => return crate::ui::playground::tip(spot, nav),
        Target::Mixer(place) => return crate::ui::mixer::tip(place, nav),
        Target::Action(SpaceAction::Playground) => format!("playground {d} launch loops, mix decks {d} key spc x"),
        Target::Action(SpaceAction::Mixer) => format!("mixer {d} every strip side by side {d} key spc 4"),
        // The buttons say what they are; the line teaches their key.
        Target::Press(KeyCode::Char(' '), _) => format!("menu {d} every action and the help {d} key spc"),
        Target::Press(KeyCode::Char('u'), _) => format!("undo {d} takes back the last change {d} key u"),
        Target::Press(KeyCode::Char('r'), _) => format!("redo {d} puts back what undo took {d} key ^R"),
        Target::Press(..) => return None,
        Target::Action(SpaceAction::AddInstrument) => format!("add a track {d} instruments, kits, audio {d} key spc a"),
        Target::Action(SpaceAction::ToggleSnap) => format!("snap off {d} clips move freely {d} click snaps {d} key #"),
        Target::Action(SpaceAction::LaneGrid) => {
            let grid = phosphor_app::state::lane_grid::grid_words(nav.lane_grid);
            format!("grid {grid} {d} click for the list {d} key `")
        }
        Target::Action(_) => return None,
        Target::Transport(el) => match el {
            TransportElement::Bpm => turn("tempo"),
            TransportElement::Key => select("song key", "holds it", "enter"),
            TransportElement::Loop => format!("loop brace {d} click edits it {d} key spc l"),
            TransportElement::Keep => format!("keep {d} click keeps what you played {d} key spc K"),
            TransportElement::Record => toggle("record", "enter"),
            TransportElement::Punch => format!("punch {d} click steps it, right-click back {d} key spc |"),
            TransportElement::Write => format!("write automation {d} click arms it {d} key spc A"),
            TransportElement::Metronome => toggle("metronome", "enter"),
            TransportElement::CountIn => format!("count-in {d} click steps it, right-click back {d} key spc C"),
            TransportElement::RecordMode => toggle("take mode", "enter"),
        },
        Target::Track(track, el) => {
            let name = nav.tracks.get(track).map_or("", |t| t.name.as_str());
            match el {
                TrackElement::Label => format!("{name} {d} click selects {d} key enter"),
                TrackElement::Clip(i) => format!("clip {} {d} drag moves, any track {d} ctrl copies {d} dbl opens", i + 1),
                TrackElement::Mute => toggle("mute", "m"),
                TrackElement::Solo => toggle("solo", "s"),
                TrackElement::RecordArm => toggle("arm", "r"),
                TrackElement::Fx => select("effects", "opens them", "enter"),
                TrackElement::Volume => format!("fader {d} drag turns {d} dbl-click resets {d} key enter"),
                TrackElement::Pan => format!("pan {d} drag turns {d} dbl-click centres {d} key enter"),
                TrackElement::SendA | TrackElement::SendB => {
                    let place = usize::from(el == TrackElement::SendB);
                    match nav.return_at_place(place) {
                        Some(slot) => {
                            let amount = nav.tracks.get(track).map_or(0.0, |t| t.send(slot));
                            format!(
                                "{} {} {d} drag turns {d} dbl-click off",
                                nav.send_label(slot),
                                phosphor_app::sends::words(amount)
                            )
                        }
                        None => format!("no return here {d} spc a adds one"),
                    }
                }
                TrackElement::Input => select("input", "steps it", "enter"),
                TrackElement::Follow => select("chord follow", "steps it", "enter"),
                TrackElement::MoreSends => format!("sends past B {d} click opens every send {d} key enter"),
                TrackElement::PrePost => toggle("pre/post sends", "enter"),
                TrackElement::Mono => toggle("mono check", "enter"),
            }
        }
    })
}
