//! The hint bar's line about a control, a list row or a page under the
//! pointer: what it is, what the mouse does to it, and the key that does
//! the same. The rest of the targets are said in `hit::tip`.

use super::hit::{Control, List, Target};
use super::*;

/// The line for `target`, or `None` where the thing says itself.
pub(super) fn tip(target: Target, nav: &NavState) -> Option<String> {
    let d = "\u{00b7}";
    Some(match target {
        Target::Control(control) => {
            let (name, types) = control_name(control, nav);
            let then = if types { "dbl-click types" } else { "key h/l" };
            match control {
                Control::EqBand(_) => format!("{name} {d} drag moves it {d} wheel turns its Q"),
                _ => format!("{name} {d} drag turns {d} {then}"),
            }
        }
        Target::Row(list, _) => {
            let (what, double) = match list {
                List::Sections => return Some(format!("section {d} click jumps to it {d} key j/k")),
                List::Devices => return Some(format!("device {d} click opens it {d} key {{ }}")),
                List::Families => return Some(format!("family {d} click opens it {d} key j/k")),
                List::Rack => ("effect", "opens it"),
                List::FxMenu => ("effect", "adds it"),
                List::Presets => ("preset", "loads it"),
                List::Files => ("file", "opens it"),
                List::Versions => ("version", "goes back"),
                List::History => ("step", "jumps there"),
                List::Plugins => ("plugin", "picks it"),
                List::Items | List::Patches => ("sound", "adds it"),
                List::Drills => ("drill", "starts it"),
            };
            format!("{what} {d} click picks {d} dbl-click {double} {d} key enter")
        }
        Target::RowKey(_, _, 'f') => format!("star {d} click stars it {d} key f"),
        Target::RowKey(..) => format!("bypass {d} click switches it {d} key b"),
        Target::Page(_) => format!("page {d} click turns to it {d} key [ ]"),
        _ => return None,
    })
}

/// What a control is called where it is drawn, and whether a double click
/// types a value into it.
fn control_name(control: Control, nav: &NavState) -> (String, bool) {
    let synth = |index: usize| {
        let view = nav.panel();
        let instrument = view.as_ref().map(|v| v.instrument);
        let values: &[f32] = view.as_ref().map_or(&[], |v| v.params);
        params::control_name(&phosphor_app::param_names::panel_names(instrument), instrument, values, index)
    };
    match control {
        Control::Inst(i) => (synth(i), true),
        Control::Strip(i) => (synth(i), false),
        // A MIDI effect's knobs turn and take no typing.
        Control::Fx(row) => (fx::open_row_name(nav, row).unwrap_or_else(|| "knob".into()), nav.clip_view.fx.midi_slot.is_none()),
        Control::EqKnob(knob) => (fx::EQ_FACE_KNOBS.get(knob).copied().unwrap_or("knob").into(), true),
        Control::EqBand(band) if band >= phosphor_app::state::FxView::TRIM => ("trim".into(), true),
        Control::EqBand(band) => (format!("band {}", band + 1), true),
        Control::Lfo(row) => {
            let rows = phosphor_app::lfo::panel::Row::ALL;
            (rows.get(row).map_or("", |r| r.label()).into(), false)
        }
    }
}
