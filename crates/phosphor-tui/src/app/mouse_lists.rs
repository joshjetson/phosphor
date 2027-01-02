//! The mouse on lists: every list a click walks the way the arrows walk it.
//!
//! A click on a row presses ↓ or ↑ until the list's own cursor stands on
//! it, so whatever moving does there — a card following the row, a scroll,
//! a family's rows coming up — happens as it does for the keys. A double
//! click is Enter on it: an effect opens, a preset loads, a version asks
//! to come back. The add browser's columns are reached with ← and → first.

use phosphor_app::device::sections::section_of;
use phosphor_app::state::add_browser::Column;

use super::*;
use crate::ui::hit::{List, ViewTab};

/// The most presses a click walks a list by.
const WALK_LIMIT: usize = 512;

impl App {
    /// A click on row `row` of `list`; `double` when it is the second.
    pub(super) fn click_row(&mut self, list: List, row: usize, double: bool) {
        if !self.walk_to_row(list, row) {
            return;
        }
        // A section, a device and a pad are reached by the click alone:
        // there is nothing more for Enter to do on them. A chop setting's
        // Enter lands the chop, which a double click must never do by the
        // way; `c` and its hint land it.
        if double && !matches!(list, List::Sections | List::Devices | List::FxSections | List::Kit | List::Chop | List::Layers) {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
    }

    /// Row `row` of `list`, then `key` pressed on it: a slot's bypass, a
    /// browser row's star.
    pub(super) fn click_row_key(&mut self, list: List, row: usize, key: char) {
        if !self.walk_to_row(list, row) {
            return;
        }
        match (list, key.to_digit(10)) {
            // A chord's cell, by its column: Tab steps to it, as the keys
            // reach it (three columns, so two presses at most).
            (List::Chords, Some(col)) => {
                for _ in 0..3 {
                    if self.nav.prog_editor.col == col as usize {
                        break;
                    }
                    self.press_code(KeyCode::Tab, KeyModifiers::NONE);
                }
            }
            _ => self.press_code(KeyCode::Char(key), KeyModifiers::NONE),
        }
    }

    /// The wheel over `list`: its cursor down or up a row, as the arrows
    /// move it. Not the clip view's own lists, whose arrows would first
    /// have to take the keys from the pane that has them: the wheel never
    /// moves the keys from pane to pane.
    pub(super) fn wheel_list(&mut self, list: List, down: bool) {
        if matches!(list, List::Sections | List::Rack | List::Devices | List::Slots | List::Ports | List::Kit | List::Layers)
            || !self.reach_list(list)
        {
            return;
        }
        self.press_code(if down { KeyCode::Down } else { KeyCode::Up }, KeyModifiers::NONE);
    }

    /// The keys' cursor walked onto `row` of `list`. Answers whether it
    /// stands there now: a list can refuse, as a held control refuses j.
    fn walk_to_row(&mut self, list: List, row: usize) -> bool {
        if !self.reach_list(list) {
            return false;
        }
        // A kit's row names its pad, which its key picks as a controller's
        // note does — one step, where walking eighty-eight keys would not be.
        if list == List::Kit {
            self.sampler_follow_note(phosphor_app::sampler::SamplerState::note_of_pad(row));
            return self.row_cursor(list) == Some(row);
        }
        let (down, up) = match list {
            List::Devices => (KeyCode::Char('}'), KeyCode::Char('{')),
            // The setup card's two tabs: Tab steps between them.
            List::SetupTabs => (KeyCode::Tab, KeyCode::Tab),
            // The step grid's slots: h/l walk them on their band.
            List::Slots => (KeyCode::Char('l'), KeyCode::Char('h')),
            // A pad's sounds: ] and [.
            List::Layers => (KeyCode::Char(']'), KeyCode::Char('[')),
            _ => (KeyCode::Down, KeyCode::Up),
        };
        // Each press moves the cursor a row; one that does not move it has
        // met the end of the list. A row is always on the screen, so the
        // walk is a screenful at most — the cap is only a backstop.
        for _ in 0..WALK_LIMIT {
            let Some(now) = self.row_cursor(list).filter(|&now| now != row) else { break };
            self.press_code(if row > now { down } else { up }, KeyModifiers::NONE);
            if self.row_cursor(list) == Some(now) {
                break;
            }
        }
        self.row_cursor(list) == Some(row)
    }

    /// The keys put where `list` takes them: its tab in the clip view, its
    /// column in the add browser. Answers whether they are there.
    pub(super) fn reach_list(&mut self, list: List) -> bool {
        let tab = match list {
            // The index is the `[synth]` column beside the `[inst]` tab.
            List::Sections => Some(ViewTab::Side(FxPanelTab::Synth)),
            List::Rack => Some(ViewTab::Side(FxPanelTab::TrackFx)),
            List::Devices => Some(ViewTab::Main(self.nav.clip_view.clip_tab)),
            List::Slots => Some(ViewTab::Main(ClipTab::Sequencer)),
            // An external synth's port list is its `[inst]` tab's.
            List::Ports => Some(ViewTab::Main(ClipTab::InstConfig)),
            List::Kit | List::Chop | List::Layers => Some(ViewTab::Main(ClipTab::Pads)),
            _ => None,
        };
        // Refused — Tab is, past a held control: the keys stay put.
        if tab.is_some_and(|tab| !self.reach_tab(tab)) {
            return false;
        }
        // The slots are a band of the grid, as j/k reach it.
        if list == List::Slots {
            let seq = &mut self.nav.clip_view.sequencer;
            if seq.band != crate::state::SeqBand::Slots {
                seq.locked = false;
                seq.band = crate::state::SeqBand::Slots;
            }
        }
        if list == List::Sections {
            return self.nav.synth_column_is_index();
        }
        // The effects browser's two columns, moved between as h and l do
        // — but without l's step into the plugins' own list, which a click
        // on a row of the list does not ask for.
        match list {
            List::FxSections => {
                self.nav.fx_menu.left();
                return true;
            }
            List::FxMenu => {
                self.nav.fx_menu.right();
                return true;
            }
            _ => {}
        }
        let column = match list {
            List::Families => Column::Families,
            List::Items => Column::List,
            List::Patches => Column::Patches,
            _ => return true,
        };
        // Three columns: two presses reach any of them.
        for _ in 0..2 {
            let now = self.nav.instrument_modal.column;
            if now == column {
                break;
            }
            let left = matches!((now, column), (Column::Patches, _) | (Column::List, Column::Families));
            self.press_code(if left { KeyCode::Left } else { KeyCode::Right }, KeyModifiers::NONE);
        }
        self.nav.instrument_modal.column == column
    }

    /// Where the keys' cursor stands in `list`, while it is on the screen.
    fn row_cursor(&self, list: List) -> Option<usize> {
        let nav = &self.nav;
        Some(match list {
            List::Sections => section_of(&nav.panel_sections(), nav.clip_view.synth_param_cursor)?,
            List::Rack => nav.clip_view.fx_cursor.min(nav.rack_len().checked_sub(1)?),
            List::Devices => {
                let open = nav.device_open()?;
                nav.devices().iter().position(|&d| d == open)?
            }
            List::FxSections => nav.fx_menu.section.index(),
            List::FxMenu => nav.fx_menu.row()?,
            List::Presets => nav.preset_modal.cursor,
            List::Favourites => nav.favourites_view.cursor,
            List::Library => nav.library.cursor,
            List::Files => nav.file_picker.cursor,
            List::Versions => nav.versions.cursor,
            List::History => nav.history.cursor(&nav.undo_stack),
            List::Plugins => nav.plugin_browser()?.cursor,
            List::Families => {
                let modal = &nav.instrument_modal;
                modal.families().iter().position(|&f| f == modal.family)?
            }
            List::Items => nav.instrument_modal.cursor,
            List::Patches => nav.instrument_modal.patch_cursor,
            List::Drills => nav.practice.cursor,
            List::Export => nav.export.cursor,
            // The roll's card, or the take editor's correct card.
            List::Card => match &nav.note_card {
                Some(card) => card.row,
                None => nav.pitch.open.as_ref()?.card.as_ref()?.row,
            },
            List::SetupTabs => usize::from(nav.midi_out.setup_midi),
            List::Setup => nav.audio_setup.row,
            List::SetupDevices => nav.audio_setup.picker.as_ref()?.cursor,
            List::SetupPorts => nav.midi_out.setup_row,
            List::MidiMap => nav.midi_learn.list_cursor,
            List::Chords => nav.prog_editor.row,
            List::Ports => nav.midi_out.chooser?,
            List::Slots => usize::from(nav.current_track()?.sequencer.as_deref()?.selected_slot()),
            List::Layers => nav.clip_view.sampler.layer,
            List::ModSources => match nav.wavetable_mod.mode {
                phosphor_app::wavetable::gesture::Mode::Choosing { cursor, .. } => cursor,
                _ => return None,
            },
            List::Routings => nav.routings_list()?.row,
            List::Chop => {
                let chop = nav.chop_here()?;
                chop.rows().iter().position(|&r| r == chop.current())?
            }
            // A zone's row is its lowest key: the zone under the caret
            // answers as that key, wherever in the zone the caret stands.
            List::Kit => {
                let sampler = self.cursor_sampler()?;
                match sampler.cursor_zone() {
                    Some(z) if sampler.mode == phosphor_app::sampler::MapMode::Keys => sampler.zones[z].lo,
                    _ => sampler.cursor,
                }
            }
        })
    }
}
