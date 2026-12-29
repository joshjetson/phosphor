//! What the screen keeps for MIDI out: the external-synth panel's cursor
//! and port list, the ports there are, and the clock's settings on the
//! setup card's MIDI tab.

use super::clock::ClockPrefs;
use super::Field;

/// One entry of the port list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The port's name; empty for "no port".
    pub name: String,
    /// Plugged in now. A port the track names that is not is listed, red,
    /// so picking it again is possible and its name is not lost.
    pub present: bool,
    /// The Phosphor Deck's own port: listed, but dim — its lights use it.
    pub deck: bool,
}

#[derive(Debug, Default)]
pub struct Panel {
    /// The panel's row, an index into [`Field::ALL`].
    pub row: usize,
    /// The port list, open, and where its cursor is.
    pub chooser: Option<usize>,
    /// The system's output ports, as last read.
    pub ports: Vec<String>,
    /// The ports open now.
    pub open: Vec<String>,
    /// The clock's settings, as kept in `config.json`.
    pub clock: ClockPrefs,
    /// The setup card is on its MIDI tab rather than its audio one.
    pub setup_midi: bool,
    /// The MIDI tab's row.
    pub setup_row: usize,
}

impl Panel {
    /// The row the cursor is on.
    #[must_use]
    pub fn field(&self) -> Field {
        Field::ALL[self.row.min(Field::ALL.len() - 1)]
    }

    /// The port list for a track on `current`: no port first, then every
    /// port there is, then `current` itself if it is not plugged in.
    #[must_use]
    pub fn choices(&self, current: &str) -> Vec<Choice> {
        let mut list = vec![Choice { name: String::new(), present: true, deck: false }];
        list.extend(self.ports.iter().map(|name| Choice {
            name: name.clone(),
            present: true,
            deck: crate::surface::layout::is_deck_port(name),
        }));
        if !current.is_empty() && !self.ports.iter().any(|p| p == current) {
            list.push(Choice { name: current.to_string(), present: false, deck: false });
        }
        list
    }

    /// Whether `port` is open — what draws a track's port red or not.
    #[must_use]
    pub fn is_open(&self, port: &str) -> bool {
        self.open.iter().any(|p| p == port)
    }

    /// The MIDI tab's rows: every port there is, and every port the clock
    /// is set to go to that is not plugged in.
    #[must_use]
    pub fn setup_ports(&self) -> Vec<Choice> {
        let mut list: Vec<Choice> = self
            .ports
            .iter()
            .filter(|p| !crate::surface::layout::is_deck_port(p))
            .map(|name| Choice { name: name.clone(), present: true, deck: false })
            .collect();
        for p in &self.clock.ports {
            if !list.iter().any(|c| c.name == p.port) {
                list.push(Choice { name: p.port.clone(), present: false, deck: false });
            }
        }
        list
    }

    /// The MIDI tab's port under its cursor.
    #[must_use]
    pub fn setup_port(&self) -> Option<String> {
        let list = self.setup_ports();
        list.get(self.setup_row.min(list.len().saturating_sub(1))).map(|c| c.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_offers_none_every_port_and_a_missing_one_in_its_place() {
        let panel = Panel { ports: vec!["Juno".into(), "TR-8".into()], ..Panel::default() };
        let list = panel.choices("Prophet");
        assert_eq!(list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["", "Juno", "TR-8", "Prophet"]);
        assert!(!list[3].present);
        assert_eq!(panel.choices("Juno").len(), 3);
    }

    #[test]
    fn the_setup_tab_keeps_a_clock_port_that_is_unplugged() {
        let mut panel = Panel { ports: vec!["Juno".into()], ..Panel::default() };
        panel.clock.cycle("Digitakt", false);
        let rows = panel.setup_ports();
        assert_eq!(rows.len(), 2);
        assert!(!rows[1].present);
        panel.setup_row = 9;
        assert_eq!(panel.setup_port().as_deref(), Some("Digitakt"));
    }
}
