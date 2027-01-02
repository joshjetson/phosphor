//! The hint bar's line about a control, a list row or a page under the
//! pointer: what it is, what the mouse does to it, and the key that does
//! the same — and about the drawn editors (an LFO's shape, a wavetable's
//! frame, an automation lane) and a clip under the razor. The rest of the
//! targets are said in `hit::tip`.

use phosphor_app::sampler::knobs::PadKnob;

use super::hit::{Control, List, Pull, Target};
use super::*;

/// The line for `target`, or `None` where the thing says itself.
pub(super) fn tip(target: Target, nav: &NavState) -> Option<String> {
    let d = "\u{00b7}";
    Some(match target {
        Target::Control(control) => {
            let name = control_name(control, nav);
            let then = match control {
                _ if control.types(nav) => "dbl-click types",
                // The pads' and the step grid's knobs turn once held.
                Control::Pad(_) | Control::Seq(..) => "key enter h/l",
                _ => "key h/l",
            };
            match control {
                // The sidechain's source is a list, opened by a click.
                Control::Fx(fx::COMP_ROW_KEY) if nav.open_fx_type() == Some(phosphor_app::state::FxType::Compressor) => {
                    format!("sidechain source {d} click lists them {d} drag steps {d} key enter")
                }
                // The trim is all gain: the wheel turns it.
                Control::EqBand(band) if band >= phosphor_app::state::FxView::TRIM => {
                    format!("{name} {d} drag moves it {d} wheel turns it")
                }
                Control::EqBand(_) => format!("{name} {d} drag moves it {d} wheel turns Q {d} dbl-click holds"),
                _ => format!("{name} {d} drag turns {d} {then}"),
            }
        }
        // A band's dot: where it is and what its drag and its double
        // click do. Any other handle: its two controls, a way each.
        Target::Handle(handle) => match handle.first() {
            Some(Control::EqParam(band, _)) => format!("band {} {d} drag moves it {d} wheel Q {d} dbl-click on/off", band + 1),
            _ => {
                // Each name cut so the two and the words fit 60 columns.
                let way = |pull: Option<Pull>, arrow: &str| {
                    pull.map(|p| format!("{} {arrow}", phosphor_app::state::elide_right(&control_name(p.control, nav), 16)))
                };
                let ways: Vec<String> = [way(handle.across, "\u{2194}"), way(handle.up, "\u{2195}")].into_iter().flatten().collect();
                format!("{} {d} drag moves it", ways.join(" "))
            }
        },
        Target::Row(list, _) => {
            let (what, double) = match list {
                List::Sections => return Some(format!("section {d} click jumps to it {d} key j/k")),
                List::Devices => return Some(format!("device {d} click opens it {d} key {{ }}")),
                List::Families => return Some(format!("family {d} click opens it {d} key j/k")),
                List::FxSections => return Some(format!("section {d} click opens it {d} key j/k")),
                List::Rack => ("effect", "opens it"),
                List::FxMenu => ("effect", "adds it"),
                List::Presets => ("preset", "loads it"),
                List::Favourites => ("favourite", "loads it"),
                List::Library => ("sound", "loads it"),
                List::Files => ("file", "opens it"),
                List::Versions => ("version", "goes back"),
                List::History => ("step", "jumps there"),
                List::Plugins => ("plugin", "picks it"),
                List::Items | List::Patches => ("sound", "adds it"),
                List::Drills => ("drill", "starts it"),
                List::Export | List::Card => ("setting", "steps it"),
                List::SetupTabs => return Some(format!("tab {d} click turns to it {d} key tab")),
                List::Setup => ("row", "does its job"),
                List::SetupDevices | List::Ports => ("device", "picks it"),
                List::SetupPorts => ("port", "steps its clock"),
                List::MidiMap => ("control", "learns it"),
                List::Chords => ("chord", "uses the progression"),
                List::ModSources => ("source", "routes it"),
                List::Routings => ("routing", "holds it"),
                List::Layers => return Some(format!("sound {d} click picks it {d} key [ ] or its digit")),
                List::Chop => return Some(format!("chop setting {d} click picks it {d} drag turns it {d} key j/k, h/l")),
                List::Kit => return Some(format!("pad {d} click picks it {d} key: play its note")),
                List::Slots => return Some(format!("pattern slot {d} click picks it {d} dbl-click queues it {d} key h/l")),
            };
            format!("{what} {d} click picks {d} dbl-click {double} {d} key enter")
        }
        Target::RowKey(_, _, '*') => format!("star {d} click stars it {d} key *"),
        Target::RowKey(_, _, 'd') => format!("star {d} click takes it off {d} key d"),
        Target::Nudge(control, up) => {
            let (arrow, key) = if up { ("\u{25b8}", "l") } else { ("\u{25c2}", "h") };
            format!("{arrow} {} {d} click steps it {d} key {key}", control_name(control, nav))
        }
        Target::RowKey(List::Chords, _, _) => format!("chord's cell {d} click picks it {d} key tab"),
        Target::RowKey(_, _, 'h') => format!("\u{25c0} {d} click steps it back {d} key h"),
        Target::RowKey(_, _, 'l') => format!("\u{25b6} {d} click steps it on {d} key l"),
        Target::RowKey(..) => format!("bypass {d} click switches it {d} key b"),
        Target::Page(_) => format!("page {d} click turns to it {d} key [ ]"),
        Target::Drawbar { .. } => format!("drawbar {d} click or drag pulls it there {d} wheel steps {d} key j/k"),
        Target::CurvePlot => format!("LFO shape {d} click picks a point or adds one {d} drag moves it {d} drag a line bends it {d} right-click deletes"),
        Target::TablePlot => format!("table frame {d} click draws {d} drag draws a line {d} u takes a drag back"),
        Target::Envelope(_) => format!("automation {d} click adds a point {d} drag moves or ramps {d} right-click deletes"),
        Target::EnvelopeHead(_) => format!("automation lane {d} click selects {d} dbl-click picks {d} key c"),
        Target::TakeLane(_, take) => format!("take {} {d} drag across swipes it in {d} key enter", take + 1),
        Target::TakeHead(_, take) => format!("take {} {d} click plays it whole {d} key [ ]", take + 1),
        Target::Action(SpaceAction::ReenableAutomation) => {
            format!("automation overridden {d} click plays every lane again {d} key spc R")
        }
        _ => return None,
    })
}

/// What a click on a clip would do in razor mode: cut it where the line
/// under the pointer stands — or, said ahead, why it would not.
pub(super) fn razor_tip(track: usize, nav: &NavState) -> Option<String> {
    let (_, at) = nav.razor.hover.filter(|&(t, _)| t == track)?;
    let index = nav.clip_at(track, at)?;
    nav.cut_refusal(track, index, at).or_else(|| {
        let number = nav.tracks[track].clips[index].number;
        let place = phosphor_app::state::position_words(&nav.tempo, at);
        Some(format!("click cuts clip {number} at {place} \u{00b7} key enter"))
    })
}

/// The most cells a control's name takes on the line: a plugin's can be
/// long, and what the mouse does must still fit beside it.
const NAME_ROOM: usize = 24;

/// What a control is called where it is drawn.
fn control_name(control: Control, nav: &NavState) -> String {
    let synth = |index: usize| {
        let view = nav.panel();
        let instrument = view.as_ref().map(|v| v.instrument);
        let values: &[f32] = view.as_ref().map_or(&[], |v| v.params);
        params::control_name(&phosphor_app::param_names::panel_names(instrument), instrument, values, index)
    };
    let name = match control {
        Control::Inst(i) | Control::Strip(i) => synth(i),
        Control::Bank(_) | Control::StripBank(_) => params::BANK_ROW_NAME.into(),
        Control::Fx(row) => fx::open_row_name(nav, row).unwrap_or_else(|| "knob".into()),
        Control::EqKnob(knob) => fx::EQ_FACE_KNOBS.get(knob).copied().unwrap_or("knob").into(),
        Control::EqHeld(control) => fx::CONTROL_NAMES.get(control).copied().unwrap_or("knob").into(),
        Control::EqBand(band) if band >= phosphor_app::state::FxView::TRIM => "trim".into(),
        Control::EqBand(band) => format!("band {}", band + 1),
        Control::EqParam(band, control) => format!("band {} {}", band + 1, fx::CONTROL_NAMES.get(control).copied().unwrap_or("knob")),
        Control::Lfo(row) => phosphor_app::lfo::panel::Row::ALL.get(row).map_or("", |r| r.label()).into(),
        Control::Chip(chip) => {
            use phosphor_app::wavetable::routing::{source_name, CHIPS};
            CHIPS.get(chip).map_or("", |&s| source_name(s)).into()
        }
        Control::Pad(knob) => {
            let state = nav.current_track().and_then(|t| t.sampler.as_deref());
            let knobs = state.map_or(&[][..], |s| PadKnob::offered(s, nav.clip_view.sampler.layer));
            knobs.get(knob).map_or("knob", |k| k.label()).into()
        }
        Control::Seq(band, knob) => {
            let state = nav.current_track().and_then(|t| t.sequencer.as_deref());
            let knobs = state.map_or(&[][..], |s| crate::app::sequencer_keys::knobs_of(s, band));
            knobs.get(knob).map_or("knob", |k| k.label()).into()
        }
        // `send A → rvb`, as the hint bar says it.
        Control::Send(slot) => nav.send_label(slot),
        Control::Ext(row) => phosphor_app::midi_out::Field::ALL.get(row).map_or("row", |f| f.label()).into(),
        Control::DreamRow(phosphor_app::state::dream_panel::Row::Bank) => "bank".into(),
        Control::DreamRow(phosphor_app::state::dream_panel::Row::Patch) => "patch".into(),
        Control::DreamRow(_) => "+ layer".into(),
        Control::DreamCell(layer, column) => format!("layer {} {}", layer + 1, column.label()),
    };
    phosphor_app::state::elide_right(&name, NAME_ROOM)
}
