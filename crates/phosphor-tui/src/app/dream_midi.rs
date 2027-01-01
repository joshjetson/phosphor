//! App methods: a Dream patch's hardware layers on MIDI out.
//!
//! A hardware layer names a port by its name and a channel; the engine
//! needs the port's slot on the sender. The patch is built knowing the
//! slots of the ports that are open now, and built again when one opens
//! or closes (`poll_midi_out` asks [`phosphor_app::dream::hardware`]), so
//! a synth plugged in mid-set joins the patch without a word from the
//! player. Each hardware synth is sent its bank and program whenever its
//! patch is built: chosen, changed, undone, or its port come up.
//!
//! Enter on a hardware layer's sound opens its settings in place of the
//! table — the external synth's own rows (port, channel, bank, program,
//! latency) and its port list, the same keys.

use crossterm::event::{KeyCode, KeyEvent};

use phosphor_app::midi_out::{External, Field};
use phosphor_app::state::undo::UndoGesture;
use phosphor_core::mixer::MidiRoute;

use super::App;

impl App {
    /// Where a hardware layer's notes go now: its port's slot when the
    /// port is open, nothing otherwise.
    pub(crate) fn dream_routes(&self) -> Box<phosphor_app::dream::build::RouteOf<'_>> {
        match self.midi_out.as_ref() {
            Some(out) => Box::new(move |ext: &External| {
                let ports = out.ports();
                phosphor_app::midi_out::route(ext, ports.slot(&ext.port).filter(|_| ports.is_open(&ext.port)))
            }),
            None => Box::new(phosphor_app::dream::build::no_routes),
        }
    }

    /// Track `idx`'s patch has just been built on `routes`: remembered, and
    /// each hardware synth whose port is open told its bank and program.
    pub(crate) fn dream_built(&mut self, idx: usize, routes: Vec<Option<MidiRoute>>) {
        let Some(track) = self.nav.tracks.get(idx) else { return };
        let (Some(id), Some(patch)) = (track.mixer_id, track.dream_track().and_then(|d| d.patch.as_ref())) else { return };
        let programs = phosphor_app::dream::hardware::programs(patch);
        let Some(out) = self.midi_out.as_mut() else { return };
        out.dream.built(id, routes);
        for (port, messages) in programs {
            if out.ports().is_open(&port) {
                out.ports().send_now(&port, messages);
            }
        }
    }

    /// A key while a hardware layer's settings are open. Answers whether it
    /// was one.
    pub(crate) fn dream_hardware_keys(&mut self, idx: usize, key: KeyEvent) -> bool {
        let Some(layer) = self.nav.dream.hardware else { return false };
        let Some(ext) = self.layer_external(idx, layer).cloned() else {
            self.nav.dream.hardware = None;
            return false;
        };
        if let Some(cursor) = self.nav.midi_out.chooser {
            let choices = self.nav.midi_out.choices(&ext.port);
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.nav.midi_out.chooser = None,
                KeyCode::Char('j') | KeyCode::Down => {
                    self.nav.midi_out.chooser = Some((cursor + 1).min(choices.len().saturating_sub(1)));
                }
                KeyCode::Char('k') | KeyCode::Up => self.nav.midi_out.chooser = Some(cursor.saturating_sub(1)),
                KeyCode::Enter => {
                    self.nav.midi_out.chooser = None;
                    if let Some(name) = choices.get(cursor).map(|c| c.name.clone()) {
                        self.set_layer_external(idx, layer, None, |e| {
                            let changed = e.port != name;
                            e.port.clone_from(&name);
                            changed
                        });
                        self.flash(if name.is_empty() { "no port \u{b7} the layer sends nothing".to_string() } else { format!("layer {} plays {name}", layer + 1) });
                    }
                }
                _ => {}
            }
            return true;
        }
        let rows = Field::ALL.len();
        let row = self.nav.midi_out.row.min(rows - 1);
        let field = Field::ALL[row];
        let step = |app: &mut Self, up: bool, big: bool| {
            if field == Field::Port {
                return app.flash("enter picks the port");
            }
            let gesture = UndoGesture::Dream { track_idx: idx, layer, field: 100 + row as u8 };
            if app.set_layer_external(idx, layer, Some(gesture), |e| field.step(e, up, big)) {
                if let Some(e) = app.layer_external(idx, layer) {
                    let words = format!("{} {}", field.label(), field.value(e));
                    app.flash(words);
                }
            }
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.nav.dream.hardware = None,
            KeyCode::Char('j') | KeyCode::Down => self.nav.midi_out.row = (row + 1).min(rows - 1),
            KeyCode::Char('k') | KeyCode::Up => self.nav.midi_out.row = row.saturating_sub(1),
            KeyCode::Enter if field == Field::Port => self.open_port_list(&ext.port),
            KeyCode::Enter => self.flash("h/l changes it \u{b7} H/L by more"),
            KeyCode::Char('h') | KeyCode::Left => step(self, false, false),
            KeyCode::Char('l') | KeyCode::Right => step(self, true, false),
            KeyCode::Char('H') => step(self, false, true),
            KeyCode::Char('L') => step(self, true, true),
            _ => return false,
        }
        true
    }

    /// Layer `layer`'s hardware settings, when it is a hardware layer.
    pub(crate) fn layer_external(&self, idx: usize, layer: usize) -> Option<&External> {
        match &self.dream_layer(idx, layer)?.source {
            phosphor_app::dream::Source::External(ext) => Some(ext),
            phosphor_app::dream::Source::Sound(_) => None,
        }
    }

    /// Change layer `layer`'s hardware settings as one step of undo, the
    /// patch built again so its route and program follow.
    fn set_layer_external(&mut self, idx: usize, layer: usize, gesture: Option<UndoGesture>, change: impl FnOnce(&mut External) -> bool) -> bool {
        self.edit_dream(idx, "dream hardware layer", gesture, super::dream_ops::Tell::Build, |patch| match patch.layers.get_mut(layer).map(|l| &mut l.source) {
            Some(phosphor_app::dream::Source::External(ext)) => change(ext),
            _ => false,
        })
    }
}
