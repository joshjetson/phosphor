//! App methods: the right-click menus of a device's controls, of a slot in
//! a track's effects rack, and of an automation lane.
//!
//! A right-click on a knob, a number, or a handle on a picture — an
//! instrument's or an effect's — opens the menu of that control: a value
//! typed into it, a controller taught it, an LFO put on it, and the
//! device's own keys (its presets, its star, its bypass, its face or
//! panel). On an EQ band — its dot, its chip, a number of its — the band's
//! switch leads. On a rack slot, the rack's keys about the slot; on an
//! automation lane's empty ground or its header, the lane's keys at the
//! place right-clicked. Every item is a key the place already has, pressed
//! with the cursor where the key wants it — the control picked as a click
//! picks it — so its rules, its words and its undo step are the key's.

use super::*;
use crate::state::context_menu::{ContextMenu, MenuAction, Scope};
use crate::state::{FxType, RackSlot};
use crate::ui::hit::{Control, List, Target};

impl App {
    /// The menu a right-click on `target` opens among the devices' and the
    /// lanes' places, if it opens one there.
    pub(super) fn device_menu_scope(&self, target: Target) -> Option<Scope> {
        let control = match target {
            Target::Handle(handle) => handle.first()?,
            Target::Control(control) => control,
            Target::Row(List::Rack, row) => {
                return matches!(self.nav.rack_slot_at(row), Some(RackSlot::Audio(_) | RackSlot::Midi(_))).then_some(Scope::Effect);
            }
            Target::EnvelopeHead(_) => return Some(Scope::Automation),
            _ => return None,
        };
        Some(match control {
            Control::Inst(_) | Control::Strip(_) => Scope::Instrument,
            Control::EqBand(band) if band < phosphor_app::state::FxView::TRIM => Scope::Band,
            Control::EqParam(band, _) if band < phosphor_app::state::FxView::TRIM => Scope::Band,
            Control::EqHeld(_) => Scope::Band,
            // An audio effect's: a MIDI effect's knobs have no presets,
            // star or signal to offer beside them.
            Control::Fx(_) | Control::EqKnob(_) | Control::EqBand(_) | Control::EqParam(..) if self.nav.clip_view.fx.midi_slot.is_none() => {
                Scope::Panel
            }
            _ => return None,
        })
    }

    /// The menu `scope` for `target`, opened at `at`: the control picked
    /// first, as a click picks it, or the rack's cursor put on the slot, so
    /// the menu and the keys after it agree. Answers that the press was the
    /// menu's.
    pub(super) fn open_device_menu(&mut self, scope: Scope, target: Target, at: (u16, u16)) -> bool {
        let title = match target {
            Target::Row(List::Rack, row) => {
                self.click(target, false);
                format!("slot {}", row + 1)
            }
            Target::EnvelopeHead(track) => {
                self.click_lane_head(track, false);
                return self.open_lane_menu(track, None, at);
            }
            _ => {
                self.click(target, false);
                self.mouse.menu_for = Some(target);
                String::from(if scope == Scope::Instrument { "control" } else { "effect" })
            }
        };
        let plugin = matches!(self.open_fx_type(), Some(FxType::Plugin(_)));
        let audio_slot = matches!(target, Target::Row(List::Rack, row) if matches!(self.nav.rack_slot_at(row), Some(RackSlot::Audio(_))));
        let types = self.typed_control(target).is_some_and(|c| c.types(&self.nav));
        let standing = self.standing(scope, |action| match action {
            MenuAction::TypeValue => (!types, None),
            MenuAction::PanelKey('i') => (plugin, None),
            MenuAction::RackKey('w' | 'W' | '*' | '[' | ']') => (!audio_slot, None),
            _ => (false, None),
        });
        let title = match scope {
            Scope::Band => format!("band {}", self.nav.clip_view.fx.band + 1),
            _ => title,
        };
        self.nav.context_menu = Some(ContextMenu::new(scope, title, self.nav.track_cursor, at, standing));
        true
    }

    /// Track `track`'s automation lane menu, about the grid place `tick`
    /// right-clicked (none from the lane's header).
    pub(super) fn open_lane_menu(&mut self, track: usize, tick: Option<i64>, at: (u16, u16)) -> bool {
        let standing = self.standing(Scope::Automation, |action| match action {
            MenuAction::LaneKey('a') => (tick.is_none(), None),
            _ => (false, None),
        });
        let mut menu = ContextMenu::new(Scope::Automation, "automation".into(), track, at, standing);
        menu.tick = tick;
        self.nav.context_menu = Some(menu);
        true
    }

    /// The control a value typed from the menu goes into, for what was
    /// right-clicked: a handle's first control, a band's frequency.
    fn typed_control(&self, target: Target) -> Option<Control> {
        match target {
            Target::Handle(handle) => handle.first(),
            Target::Control(Control::EqBand(band)) => Some(Control::EqParam(band, phosphor_app::state::FxView::FREQ)),
            Target::Control(control) => Some(control),
            _ => None,
        }
    }

    /// An item of one of these menus, run: its key pressed where the menu
    /// put the cursor.
    pub(super) fn run_device_item(&mut self, action: MenuAction, menu: &ContextMenu) {
        match action {
            MenuAction::TypeValue => {
                if let Some(control) = self.mouse.menu_for.take().and_then(|t| self.typed_control(t)) {
                    self.click_control(control, true);
                }
            }
            MenuAction::PanelKey(key) | MenuAction::RackKey(key) => {
                let code = if key == '\n' { KeyCode::Enter } else { KeyCode::Char(key) };
                self.press_code(code, KeyModifiers::NONE);
            }
            MenuAction::LaneKey(key) => {
                if !self.reach(Pane::Tracks) {
                    return;
                }
                self.nav.track_cursor = menu.track;
                self.nav.track_selected = false;
                self.nav.set_cursor_on_lane(true);
                self.nav.automation.editing = true;
                if let Some(tick) = menu.tick {
                    self.nav.automation.cursor = tick;
                }
                let code = if key == '\u{8}' { KeyCode::Backspace } else { KeyCode::Char(key) };
                self.press_code(code, KeyModifiers::NONE);
            }
            _ => {}
        }
    }
}
