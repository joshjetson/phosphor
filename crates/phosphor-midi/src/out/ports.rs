//! The output ports in use: which port each sender slot is, opening them
//! as they appear and letting them go as they leave.
//!
//! The front end says which ports it wants by name — the ports its
//! external synths are on and the ports the clock goes to — and this keeps
//! a slot for each, stable for as long as the port is wanted, so a track's
//! route does not move when another track picks a port. A wanted port that
//! is not plugged in keeps its slot, and is opened the moment it is.
//!
//! Called from the thread that reads the system's port list (the screen's):
//! on macOS that is where the list is kept up to date.

use std::time::{Duration, Instant};

use super::schedule::ClockOut;
use super::sender::{Control, MidiSender, SendStats};
use super::{OutTx, MAX_PORTS};

/// How often the port list is read for ports coming and going.
const RESCAN: Duration = Duration::from_secs(2);

const CLIENT: &str = "phosphor";

/// One slot: the port wanted there, whether it is open, and the clock it
/// was last told.
#[derive(Debug, Clone)]
struct Slot {
    name: String,
    open: bool,
    clock: ClockOut,
}

/// Which port each slot is, and the sender behind them.
pub struct OutPorts {
    lister: Option<midir::MidiOutput>,
    sender: MidiSender,
    slots: [Option<Slot>; MAX_PORTS],
    /// The output ports the system has, by name, as last read.
    available: Vec<String>,
    last_scan: Instant,
    /// Ports opened since [`OutPorts::take_opened`] was last asked.
    opened: Vec<String>,
    /// The ring's counters.
    shared: std::sync::Arc<super::OutShared>,
}

impl OutPorts {
    /// Start the sender — the one [`super::sender::wake`] wakes — and hand
    /// back the ring's other end for the engine.
    #[must_use]
    pub fn start() -> (Self, OutTx) {
        let (tx, rx) = super::ring();
        let lister = midir::MidiOutput::new(CLIENT).map_err(|e| tracing::warn!("MIDI output unavailable: {e}")).ok();
        let sender = MidiSender::spawn(rx);
        sender.register();
        let mut ports = Self {
            lister,
            sender,
            slots: std::array::from_fn(|_| None),
            available: Vec::new(),
            last_scan: Instant::now(),
            opened: Vec::new(),
            shared: tx.shared(),
        };
        ports.rescan();
        (ports, tx)
    }

    /// Wake the sender: something may be on its way to it.
    pub fn wake(&self) {
        self.sender.wake();
    }

    /// How many events the engine's ring has had no room for.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.shared.dropped()
    }

    /// The output ports there are, by name, as last read.
    #[must_use]
    pub fn available(&self) -> &[String] {
        &self.available
    }

    /// Read the port list again now: open what is wanted and has appeared,
    /// close what is open and has gone.
    pub fn rescan(&mut self) {
        self.last_scan = Instant::now();
        let Some(lister) = self.lister.as_ref() else { return };
        self.available = labels(lister.ports().iter().map(|p| lister.port_name(p).unwrap_or_default()));
        for slot in 0..MAX_PORTS {
            let Some(want) = self.slots[slot].clone() else { continue };
            let there = resolve(&want.name, &self.available).is_some();
            if there && !want.open {
                self.open(slot);
            } else if !there && want.open {
                self.sender.tell(Control::Close { slot: slot as u8 });
                if let Some(s) = self.slots[slot].as_mut() {
                    s.open = false;
                }
                tracing::info!("midi out: {} gone", want.name);
            }
        }
    }

    /// Called every frame: read the list again when it is due.
    pub fn poll(&mut self) {
        if self.last_scan.elapsed() >= RESCAN {
            self.rescan();
        }
    }

    fn open(&mut self, slot: usize) {
        let Some(want) = self.slots[slot].as_mut() else { return };
        let Ok(output) = midir::MidiOutput::new(CLIENT) else { return };
        let ports = output.ports();
        let names = labels(ports.iter().map(|p| output.port_name(p).unwrap_or_default()));
        let Some(port) = resolve(&want.name, &names).and_then(|at| ports.get(at)) else { return };
        match output.connect(port, "phosphor-out") {
            Ok(connection) => {
                tracing::info!("midi out: opened {}", want.name);
                want.open = true;
                self.sender.tell(Control::Open { slot: slot as u8, sink: Box::new(connection) });
                self.sender.tell(Control::Clock { slot: slot as u8, clock: want.clock });
                self.opened.push(want.name.clone());
            }
            Err(e) => tracing::warn!("midi out: {} would not open: {e}", want.name),
        }
    }

    /// Keep a slot for each of `names` and let go of every other: a port
    /// no longer wanted is closed, and anything it had sounding ended.
    pub fn want<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).collect();
        for slot in 0..MAX_PORTS {
            let gone = self.slots[slot].as_ref().is_some_and(|s| !names.contains(&s.name.as_str()));
            if gone {
                if self.slots[slot].as_ref().is_some_and(|s| s.open) {
                    self.sender.tell(Control::Close { slot: slot as u8 });
                }
                self.slots[slot] = None;
            }
        }
        for name in names {
            if self.slot(name).is_some() {
                continue;
            }
            let Some(free) = self.slots.iter().position(Option::is_none) else {
                tracing::warn!("midi out: no room for {name}");
                continue;
            };
            self.slots[free] = Some(Slot { name: name.to_string(), open: false, clock: ClockOut::default() });
            if resolve(name, &self.available).is_some() {
                self.open(free);
            }
        }
    }

    /// The slot kept for `name`, open or not.
    #[must_use]
    pub fn slot(&self, name: &str) -> Option<u8> {
        self.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.name == name)).map(|i| i as u8)
    }

    /// Whether `name` is wanted and open.
    #[must_use]
    pub fn is_open(&self, name: &str) -> bool {
        self.slots.iter().flatten().any(|s| s.name == name && s.open)
    }

    /// Where the clock goes on `name`'s port, when it has a slot; told to
    /// the sender only when it changed.
    pub fn set_clock(&mut self, name: &str, clock: ClockOut) {
        let Some(slot) = self.slot(name) else { return };
        let Some(s) = self.slots[usize::from(slot)].as_mut() else { return };
        if s.clock != clock {
            s.clock = clock;
            self.sender.tell(Control::Clock { slot, clock });
        }
    }

    /// Send `messages` on `name`'s port now: a program change.
    pub fn send_now(&self, name: &str, messages: Vec<[u8; 3]>) {
        if let Some(slot) = self.slot(name).filter(|_| self.is_open(name)) {
            self.sender.tell(Control::Now { slot, messages });
        }
    }

    /// The ports opened since this was last asked: each one's synth knows
    /// nothing yet, and is told its program.
    pub fn take_opened(&mut self) -> Vec<String> {
        std::mem::take(&mut self.opened)
    }

    #[must_use]
    pub fn stats(&self) -> std::sync::Arc<SendStats> {
        self.sender.stats()
    }
}

/// The ports' names as the player sees and a song saves them: two
/// interfaces of the same model share a name, so the second is
/// "Name (2)", the third "Name (3)", in the system's own order.
pub fn labels(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for name in names {
        let count = match seen.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => {
                *count += 1;
                *count
            }
            None => {
                seen.push((name.clone(), 1));
                1
            }
        };
        out.push(if count == 1 { name } else { format!("{name} ({count})") });
    }
    out
}

/// Where the port a song names is among `labels`: that very one, or —
/// when it was "Name (2)" and only one of that name is plugged in now —
/// the first of that name. `None` when nothing of the name is there.
pub fn resolve(wanted: &str, labels: &[String]) -> Option<usize> {
    if let Some(at) = labels.iter().position(|l| l == wanted) {
        return Some(at);
    }
    let base = wanted.rsplit_once(" (").filter(|(_, n)| n.strip_suffix(')').is_some_and(|n| n.parse::<usize>().is_ok()))?.0;
    labels.iter().position(|l| l == base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn two_interfaces_of_one_name_are_told_apart() {
        let names = labels(s(&["MIO", "Juno", "MIO", "MIO"]));
        assert_eq!(names, s(&["MIO", "Juno", "MIO (2)", "MIO (3)"]));
        assert_eq!(resolve("MIO (2)", &names), Some(2));
        assert_eq!(resolve("MIO", &names), Some(0));
    }

    #[test]
    fn a_second_interface_that_is_alone_now_falls_back_to_the_name() {
        let names = labels(s(&["Juno", "MIO"]));
        assert_eq!(resolve("MIO (2)", &names), Some(1));
        assert_eq!(resolve("Prophet (2)", &names), None);
        assert_eq!(resolve("Prophet", &names), None);
        // A port whose own name ends in a bracket is not taken apart.
        assert_eq!(resolve("Bus (main)", &s(&["Bus"])), None);
    }
}
