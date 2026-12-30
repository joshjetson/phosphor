//! The wavetable synth's lines in the hint bar: the keys of the gesture
//! under way — the source list, a depth, a chip carried, the routings
//! list, the shape editor — and `e` on an LFO page.

use super::*;

/// A hint: the key, and what it does.
type Hint = (&'static str, &'static str);

/// The keys of the gesture under way, or of the chip strip with the cursor
/// on it; `None` with neither, or off a wavetable synth's panel.
pub(super) fn gesture_hints(nav: &NavState) -> Option<Vec<Hint>> {
    use phosphor_app::wavetable::gesture::Mode;
    nav.wavetable_panel()?;
    Some(match &nav.wavetable_mod.mode {
        Mode::Choosing { .. } => vec![("jk", "source"), ("enter", "pick"), ("esc", "back")],
        Mode::Holding(_) => vec![("hl", "depth"), ("H/L", "\u{00b1}10"), ("enter", "keep"), ("esc", "cancel")],
        Mode::Carrying(_) => vec![("jk", "knob"), ("[]", "section"), ("enter", "route"), ("esc", "drop")],
        Mode::List(_) if nav.asking_to_remove_routing() => vec![("y", "remove"), ("n", "keep")],
        Mode::List(list) if list.field.is_some() => vec![("jk", "field"), ("hl", "turn"), ("H/L", "\u{00d7}10"), ("esc", "let go")],
        Mode::List(_) => vec![("jk", "routing"), ("enter", "hold"), ("m", "mute"), ("d", "remove"), ("y/p", "copy"), ("esc", "close")],
        Mode::Curve(edit) if edit.held => vec![("hl", "along"), ("jk", "level"), (",.", "bend"), ("HJKL", "\u{00d7}4"), ("enter", "let go")],
        Mode::Curve(_) => vec![
            ("hl", "point"),
            ("enter", "hold"),
            ("a", "add"),
            ("d", "delete"),
            (",.", "bend"),
            ("#", "snap"),
            ("`", "grid"),
            ("esc", "done"),
        ],
        Mode::Table(edit) if edit.asking => vec![("y", "delete"), ("n", "keep")],
        Mode::Table(edit) if edit.held => vec![("hl", "walk"), ("kj", "draw"), ("HJKL", "\u{00d7}8 \u{00d7}4"), ("#", "snap"), ("`", "grid"), ("enter", "let go")],
        Mode::Table(_) => vec![
            ("hl", "frame"),
            ("enter", "draw"),
            ("a", "add"),
            ("d", "delete"),
            ("y/p", "copy"),
            ("J/K", "move"),
            ("n", "normalise"),
            ("f", "fill"),
            ("w", "write"),
            ("esc", "done"),
        ],
        Mode::Off if nav.wavetable_mod.chip.is_some() => {
            vec![("hl", "source"), ("enter", "pick up"), ("A", "routings"), ("j", "back")]
        }
        Mode::Off => return None,
    })
}

/// The panel's or face's own hints, with the page's own keys after the
/// modulation ones: `e` on an LFO page, where it draws the LFO's shape; on
/// an oscillator page `e`, `i` and `w`, which edit, import and write its
/// table.
pub(super) fn with_page_keys(nav: &NavState, mut keys: Vec<Hint>) -> Vec<Hint> {
    let page: &[Hint] = if nav.lfo_page_here().is_some() {
        &[("e", "draw")]
    } else if nav.osc_page_here().is_some() {
        &[("e", "edit"), ("i", "import"), ("w", "write")]
    } else {
        &[]
    };
    // An oscillator's page writes its table with `w`, so the panel's own
    // `w` (the presets) is not offered there.
    if nav.osc_page_here().is_some() {
        keys.retain(|hint| *hint != ("w", "presets"));
    }
    let at = keys.iter().position(|hint| hint.0 == "A").map_or(keys.len(), |at| at + 1);
    keys.splice(at..at, page.iter().copied());
    keys
}
