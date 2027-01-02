//! The right-click menus of the devices and the lanes: an effect's slot in
//! a rack, a control on an open effect or instrument, an EQ band, an
//! automation lane. Each item a key the place already has.

use super::{item, Line, MenuAction as A};

/// A slot's menu in a track's effects rack: the rack's own keys, about the
/// slot right-clicked.
pub const EFFECT: &[Line] = &[
    item(A::RackKey('\n'), "open", "enter"),
    item(A::RackKey('b'), "bypass", "b"),
    Line::Rule,
    item(A::RackKey('w'), "presets\u{2026}", "w"),
    item(A::RackKey('W'), "save as preset\u{2026}", "W"),
    item(A::RackKey('*'), "favourite on/off", "*"),
    Line::Rule,
    item(A::RackKey('['), "move earlier", "["),
    item(A::RackKey(']'), "move later", "]"),
    item(A::RackKey('y'), "copy", "y"),
    item(A::RackKey('p'), "paste after", "p"),
    Line::Rule,
    item(A::RackKey('d'), "delete\u{2026}", "d"),
];

/// A control's menu on an open effect — a knob, a number, a handle on its
/// picture: the control's own, then the effect's.
pub const PANEL: &[Line] = &[
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    item(A::PanelKey('~'), "lfo on it", "~"),
    Line::Rule,
    item(A::PanelKey('w'), "presets\u{2026}", "w"),
    item(A::PanelKey('W'), "save as preset\u{2026}", "W"),
    item(A::PanelKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('b'), "bypass", "b"),
    item(A::PanelKey('i'), "signal view", "i"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// An EQ band's menu — its dot, its chip, a number of its: the band's own,
/// then the effect's.
pub const BAND: &[Line] = &[
    item(A::PanelKey('o'), "band on/off", "o"),
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    Line::Rule,
    item(A::PanelKey('w'), "presets\u{2026}", "w"),
    item(A::PanelKey('W'), "save as preset\u{2026}", "W"),
    item(A::PanelKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('b'), "bypass", "b"),
    item(A::PanelKey('i'), "signal view", "i"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// A control's menu on an instrument's panel or face — a knob, a row, a
/// handle on a picture: the control's own, then the instrument's sound.
pub const INSTRUMENT: &[Line] = &[
    item(A::TypeValue, "type a value\u{2026}", "dbl-click"),
    item(A::PanelKey('M'), "learn a controller", "M"),
    item(A::PanelKey('~'), "lfo on it", "~"),
    Line::Rule,
    item(A::SoundKey('w'), "presets\u{2026}", "w"),
    item(A::SoundKey('W'), "save as preset\u{2026}", "W"),
    item(A::SoundKey('*'), "favourite on/off", "*"),
    item(A::PanelKey('v'), "face or panel", "v"),
];

/// An automation lane's menu, about the place right-clicked: the lane's
/// own keys there.
pub const AUTOMATION: &[Line] = &[
    item(A::LaneKey('a'), "add a point here", "a"),
    item(A::LaneKey(','), "bend down", ","),
    item(A::LaneKey('.'), "bend up", "."),
    item(A::LaneKey('0'), "straighten", "0"),
    item(A::LaneKey('|'), "hold to the next", "|"),
    Line::Rule,
    item(A::LaneKey('y'), "copy points", "y"),
    item(A::LaneKey('p'), "paste points", "p"),
    Line::Rule,
    item(A::LaneKey('c'), "pick the control\u{2026}", "c"),
    item(A::LaneKey('['), "lane before", "["),
    item(A::LaneKey(']'), "lane after", "]"),
    item(A::LaneKey('\u{8}'), "play it again", "\u{232b}"),
    Line::Rule,
    item(A::LaneKey('D'), "clear the lane\u{2026}", "D"),
];
