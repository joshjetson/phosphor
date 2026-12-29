//! Keeping the engine and the synths in step with the tracks, every frame.
//!
//! Rather than every edit that can touch an external synth — a field
//! turned, an undo, a song opened, a track deleted, a port plugged in —
//! remembering to tell the engine and the synth, the front end compares
//! what the tracks say now with what it last sent, and sends the
//! difference: a route to the engine where a track's port, channel or
//! latency moved, and a program change to the synth where its program or
//! bank did, or its port has just come up. A walk of the tracks a frame,
//! a handful of comparisons each.
//!
//! A program change is never sent because the song started playing: it
//! would throw away an edit the player made on the synth and has not
//! saved.

use std::collections::HashMap;

use phosphor_core::mixer::MidiRoute;

use super::clock::ClockPrefs;
use crate::state::TrackState;

/// What to do, worked out from a difference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// Tell the engine track `track_id`'s route.
    Route { track_id: usize, route: Option<MidiRoute> },
    /// Send the synth on `port` these bank and program messages now.
    Program { port: String, messages: Vec<[u8; 3]> },
}

/// What was last sent.
#[derive(Debug, Default)]
pub struct Sent {
    routes: HashMap<usize, Option<MidiRoute>>,
    /// The port and messages of each track's last program change.
    programs: HashMap<usize, (String, Vec<[u8; 3]>)>,
}

/// Every port in use: the external synths' and the clock's, each once.
#[must_use]
pub fn wanted(tracks: &[TrackState], clock: &ClockPrefs) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let ext = tracks.iter().filter_map(TrackState::external_out).map(|e| e.port.clone());
    for name in ext.chain(clock.ports.iter().map(|p| p.port.clone())) {
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

impl Sent {
    /// The orders that bring the engine and the synths to what `tracks`
    /// say, given the slot each open port is on and the ports that have
    /// just opened.
    pub fn sync(&mut self, tracks: &[TrackState], slot_of: impl Fn(&str) -> Option<u8>, opened: &[String], out: &mut Vec<Order>) {
        let mut seen = Vec::with_capacity(tracks.len());
        for track in tracks {
            let Some(track_id) = track.mixer_id else { continue };
            let Some(ext) = track.external_out() else { continue };
            seen.push(track_id);
            let route = super::route(ext, slot_of(&ext.port));
            if self.routes.get(&track_id) != Some(&route) {
                self.routes.insert(track_id, route);
                out.push(Order::Route { track_id, route });
            }
            // Only to a port that is there; one that comes later is told
            // when it opens.
            if route.is_none() {
                self.programs.remove(&track_id);
                continue;
            }
            let messages = ext.program_messages();
            let program = (ext.port.clone(), messages);
            let fresh = opened.contains(&ext.port);
            if (fresh || self.programs.get(&track_id) != Some(&program)) && !program.1.is_empty() {
                out.push(Order::Program { port: program.0.clone(), messages: program.1.clone() });
            }
            self.programs.insert(track_id, program);
        }
        // A track that is gone, or no longer an external synth: the engine
        // cut its route when the track went; one that changed instrument
        // is told it has none.
        let gone: Vec<usize> = self.routes.keys().copied().filter(|id| !seen.contains(id)).collect();
        for track_id in gone {
            if self.routes.remove(&track_id).flatten().is_some() && tracks.iter().any(|t| t.mixer_id == Some(track_id)) {
                out.push(Order::Route { track_id, route: None });
            }
            self.programs.remove(&track_id);
        }
    }

    /// Forget everything sent: a new engine, or a song opened from scratch.
    pub fn forget(&mut self) {
        self.routes.clear();
        self.programs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_out::External;
    use crate::state::InstrumentType;
    use phosphor_core::project::TrackKind;

    fn external(id: usize, port: &str) -> TrackState {
        let mut track = TrackState::new("ext", 0, false, TrackKind::Instrument, Vec::new());
        track.instrument_type = Some(InstrumentType::External);
        track.mixer_id = Some(id);
        track.external = Some(External { port: port.into(), program: Some(4), ..External::default() });
        track
    }

    fn slots(name: &str) -> Option<u8> {
        (name == "Juno").then_some(2)
    }

    #[test]
    fn a_new_track_gets_its_route_and_program_once() {
        let tracks = vec![external(7, "Juno")];
        let mut sent = Sent::default();
        let mut out = Vec::new();
        sent.sync(&tracks, slots, &[], &mut out);
        assert_eq!(
            out,
            vec![
                Order::Route { track_id: 7, route: Some(MidiRoute { port: 2, channel: 0, latency_us: 0 }) },
                Order::Program { port: "Juno".into(), messages: vec![[0xC0, 4, 0]] },
            ]
        );
        out.clear();
        sent.sync(&tracks, slots, &[], &mut out);
        assert!(out.is_empty(), "an unchanged track was sent again");
    }

    #[test]
    fn a_missing_port_has_no_route_and_its_program_waits_for_it() {
        let tracks = vec![external(1, "Prophet")];
        let mut sent = Sent::default();
        let mut out = Vec::new();
        sent.sync(&tracks, slots, &[], &mut out);
        assert_eq!(out, vec![Order::Route { track_id: 1, route: None }]);
        out.clear();
        // The port comes up.
        sent.sync(&tracks, |n| (n == "Prophet").then_some(0), &["Prophet".into()], &mut out);
        assert!(matches!(out[0], Order::Route { route: Some(_), .. }));
        assert_eq!(out[1], Order::Program { port: "Prophet".into(), messages: vec![[0xC0, 4, 0]] });
    }

    #[test]
    fn a_port_that_comes_back_is_told_its_program_again() {
        let tracks = vec![external(1, "Juno")];
        let mut sent = Sent::default();
        let mut out = Vec::new();
        sent.sync(&tracks, slots, &[], &mut out);
        out.clear();
        sent.sync(&tracks, slots, &["Juno".into()], &mut out);
        assert_eq!(out, vec![Order::Program { port: "Juno".into(), messages: vec![[0xC0, 4, 0]] }]);
    }

    #[test]
    fn a_track_that_stops_being_external_loses_its_route() {
        let mut tracks = vec![external(3, "Juno")];
        let mut sent = Sent::default();
        let mut out = Vec::new();
        sent.sync(&tracks, slots, &[], &mut out);
        out.clear();
        tracks[0].instrument_type = Some(InstrumentType::Synth);
        sent.sync(&tracks, slots, &[], &mut out);
        assert_eq!(out, vec![Order::Route { track_id: 3, route: None }]);
        // Deleted outright: the engine cut it with the track; nothing sent.
        let mut sent = Sent::default();
        sent.sync(&[external(3, "Juno")], slots, &[], &mut Vec::new());
        out.clear();
        sent.sync(&[], slots, &[], &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn the_ports_in_use_are_each_named_once() {
        let mut clock = ClockPrefs::default();
        clock.cycle("TR-8", false);
        clock.cycle("Juno", false);
        let tracks = vec![external(1, "Juno"), external(2, ""), external(3, "Juno")];
        assert_eq!(wanted(&tracks, &clock), vec!["Juno".to_string(), "TR-8".to_string()]);
    }
}
