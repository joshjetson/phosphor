//! MIDI input: every port, as it comes and goes.
//!
//! Phosphor listens to every MIDI input the system has — a keyboard, a pad
//! controller and the Phosphor Deck together — and keeps listening as they
//! are plugged in and pulled out, checking every couple of seconds.
//!
//! Each port gets its own connection and its own callback. What a callback
//! receives is routed by [`phosphor_app::surface::pads::route`]: performances
//! go to the audio engine's ring and to the app's tap, deck controls to the
//! app alone. A message is the deck's only when it arrives on the deck's own
//! port ([`phosphor_app::surface::layout::is_deck_port`]), never because of
//! its channel.
//!
//! On macOS the system's list of MIDI devices reaches a process as
//! notifications on the run loop of the thread that made its first MIDI
//! client. A terminal program never runs that loop, so without help the
//! list it sees is frozen at launch; each scan lets the pending notifications
//! through first ([`pump_system_notifications`]), from the UI thread, which
//! is where the clients are made.
//!
//! Every port but the deck's is also given a number for MIDI learn
//! ([`phosphor_app::midi_learn::LearnRoute`]): its callback keeps a learned
//! knob or pad away from the instrument, reading one atomic bit to decide,
//! and marks the app's copy with the number so the app can tell which
//! controller spoke.
//!
//! The engine's ring has one producer, and with several ports there are
//! several callbacks, possibly on several threads, so the producer sits
//! behind a mutex. That lock is held for one push and is only ever wanted by
//! MIDI callbacks and the computer keyboard (`App::computer_keys_event`) —
//! never by the audio thread, which owns the other end.
//!
//! A keyboard heard on two ports — on USB, and through its MIDI OUT cabled
//! into an interface — is heard once: the copy is dropped before anything
//! hears it ([`phosphor_midi::echo`]), and the player is told once which
//! port repeats which, so the doubling can be fixed at the cable.
//!
//! The MIDI clock — ticks, Start, Stop, Continue, the song position — goes
//! to the engine from one port only: the one the player chose to follow
//! ([`Follow`]), read by its callback from one atomic. Every other port's
//! clock stays out of the engine, so two boxes sending clock never fight
//! over the song. A clock is never taken for an echo: its ticks are alike
//! on every port by nature.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use phosphor_app::midi_learn::route::route_from_port;
use phosphor_app::midi_learn::{LearnRoute, NO_PORT};
use phosphor_app::surface::layout::is_deck_port;
use phosphor_app::surface::pads::{PadRoute, Tap};
use phosphor_midi::echo::{EchoFilter, Heard};
use phosphor_midi::ring::MidiRingSender;

use crate::app::MidiStatus;

/// How often the port list is read for devices plugged in or pulled out.
const RESCAN: Duration = Duration::from_secs(2);

/// The client name every connection is made under.
const CLIENT: &str = "phosphor";

/// One port's connection, carrying what moves its driver's stamps onto
/// the app's clock.
type Connection = midir::MidiInputConnection<phosphor_midi::clock::Stamper>;

/// Everything the callbacks share.
#[derive(Clone)]
struct Sinks {
    engine: Arc<Mutex<MidiRingSender>>,
    app: crossbeam_channel::Sender<Tap>,
    pads: Arc<PadRoute>,
    learned: Arc<LearnRoute>,
    status: Arc<MidiStatus>,
    echo: Arc<Mutex<Echoes>>,
    follow: Arc<Follow>,
}

/// Which connection's clock the engine follows: its echo number, or
/// [`Follow::NONE`]. Set on the UI thread as ports come and go, read by
/// every callback.
struct Follow(AtomicU16);

impl Default for Follow {
    fn default() -> Self {
        Self(AtomicU16::new(Self::NONE))
    }
}

impl Follow {
    const NONE: u16 = u16::MAX;

    fn is(&self, echo: u16) -> bool {
        echo != Self::NONE && self.0.load(Ordering::Relaxed) == echo
    }

    fn set(&self, echo: u16) {
        self.0.store(echo, Ordering::Relaxed);
    }
}

/// Which port a callback listens to, in the numbers the filters know it by.
#[derive(Clone, Copy)]
struct PortTag {
    echo: u16,
    learn: u8,
    deck: bool,
}

impl Sinks {
    /// One message from port `from`, received at `received`
    /// ([`phosphor_midi::clock::now_micros`]): what every port's callback
    /// does with what it is handed.
    fn receive(&self, from: PortTag, data: &[u8], received: u64) {
        let Some(mut message) = phosphor_midi::MidiMessage::from_bytes(data) else { return };
        let clock = phosphor_midi::clock_in::is_clock(message.raw[0]);
        // Another port's copy of what was just played is nobody's — but the
        // deck and a learned control are always their own: two boxes with
        // the same faders learned must both be heard. Nor is a clock an
        // echo: a tick is a tick on any port.
        let own = from.deck || clock || self.learned.swallows(from.learn, message.message_type);
        if !own {
            if let Ok(mut echo) = self.echo.lock() {
                if let Heard::Echo { of } = echo.filter.hear(from.echo, data, received) {
                    echo.heard.get_or_insert((from.echo, of));
                    return;
                }
            }
        }
        message.received_micros = Some(received);
        if let phosphor_midi::MidiMessageType::NoteOn { note, .. } = message.message_type {
            self.status.last_note.store(note, Ordering::Relaxed);
        }
        self.status.message_count.fetch_add(1, Ordering::Relaxed);
        // A deck button is a command, not a note: it goes to the app
        // only, or pressing PLAY would also play an instrument. A deck
        // pad becomes a note here when the pads are notes.
        // A learned knob or pad is the app's to act on; the raw CC
        // or note would be a second, different effect.
        let routed = route_from_port(message, from.learn, from.deck, &self.pads, &self.learned);
        // The clock reaches the engine from the port followed alone.
        let engine = if clock { self.follow.is(from.echo).then_some(message) } else { routed.engine };
        if let Some(performance) = engine {
            if let Ok(mut engine) = self.engine.lock() {
                engine.push(performance);
            }
            // It may go straight out to an external synth: the MIDI out's
            // sender, asleep while nothing plays, is woken to send it. A
            // clock goes nowhere but the follower.
            if !clock {
                phosphor_midi::out::sender::wake();
            }
        }
        // The app's copy. A send that fails means nothing is
        // listening, which is not a reason to stop playing.
        let _ = self.app.send(routed.app);
    }
}

/// The copies told from new playing, across every port's callback, and
/// the first pair of ports found repeating each other — the copy's port,
/// then the one it copied — until the player has been told.
#[derive(Default)]
struct Echoes {
    filter: EchoFilter,
    heard: Option<(u16, u16)>,
    told: bool,
}

/// The open connections, by port id.
pub(crate) struct MidiInputs {
    sinks: Sinks,
    /// The client the port list is read through, kept for the life of the
    /// app so the system keeps it told about devices coming and going.
    lister: Option<midir::MidiInput>,
    open: HashMap<String, (String, Connection)>,
    /// Every port ever connected, by the number its callback tells the
    /// echo filter: a port plugged in again gets a new one.
    names: Vec<String>,
    last_scan: Instant,
    /// The port whose clock the engine follows, by name, plugged in or not.
    followed: Option<String>,
}

impl MidiInputs {
    /// Connect to every port there is now.
    pub(crate) fn start(
        engine: Arc<Mutex<MidiRingSender>>,
        app: crossbeam_channel::Sender<Tap>,
        pads: Arc<PadRoute>,
        learned: Arc<LearnRoute>,
        status: Arc<MidiStatus>,
    ) -> Self {
        let sinks = Sinks { engine, app, pads, learned, status, echo: Arc::default(), follow: Arc::default() };
        let lister = midir::MidiInput::new(CLIENT)
            .map_err(|e| tracing::warn!("MIDI unavailable: {e}"))
            .ok();
        let mut inputs =
            Self { sinks, lister, open: HashMap::new(), names: Vec::new(), last_scan: Instant::now(), followed: None };
        inputs.scan();
        inputs
    }

    /// Follow the clock of the port called `name`, or of none. A port not
    /// plugged in is followed from the moment it is.
    pub(crate) fn follow(&mut self, name: Option<&str>) {
        self.followed = name.map(str::to_string);
        self.point_follow();
    }

    /// The followed port's connection told to the callbacks: the newest
    /// connection by its name, while it is open.
    fn point_follow(&self) {
        let echo = self
            .followed
            .as_deref()
            .filter(|name| self.open.values().any(|(open, _)| open == name))
            .and_then(|name| self.names.iter().rposition(|n| n == name))
            .and_then(|i| u16::try_from(i).ok())
            .unwrap_or(Follow::NONE);
        self.sinks.follow.set(echo);
    }

    /// The inputs there are now, in order, the deck's left out: what the
    /// clock can be followed from.
    pub(crate) fn input_names(&self) -> Vec<String> {
        let mut names: Vec<String> =
            self.open.values().map(|(name, _)| name.clone()).filter(|name| !is_deck_port(name)).collect();
        names.sort();
        names.dedup();
        names
    }

    /// When the port list is next read: a controller plugged in is said
    /// then.
    pub(crate) fn next_scan(&self) -> Instant {
        self.last_scan + RESCAN
    }

    /// Whether any port is open.
    pub(crate) fn any(&self) -> bool {
        !self.open.is_empty()
    }

    /// Called every frame; reads the port list when it is due. Says what
    /// was plugged in or pulled out, if anything was — or, once a session,
    /// that one port repeats another.
    pub(crate) fn poll(&mut self) -> Option<String> {
        if let Some(words) = self.echo_news() {
            return Some(words);
        }
        if self.last_scan.elapsed() < RESCAN {
            return None;
        }
        self.last_scan = Instant::now();
        let changes = self.scan();
        (!changes.is_empty()).then(|| changes.join(" \u{00b7} "))
    }

    /// The first time a port was heard repeating another, in words — once
    /// a session, so the bar says it without nagging. A lock the MIDI
    /// callbacks hold for a few comparisons, taken once a frame.
    fn echo_news(&mut self) -> Option<String> {
        let mut echo = self.sinks.echo.lock().ok()?;
        if echo.told {
            return None;
        }
        let (copy, of) = echo.heard?;
        echo.told = true;
        let name = |port: u16| {
            let name = self.names.get(usize::from(port)).map_or("a port", |n| n.trim());
            phosphor_app::state::elide_right(name, 14)
        };
        Some(echo_words(&name(copy), &name(of)))
    }

    /// Open the ports that have appeared and close the ones that have gone,
    /// in words.
    fn scan(&mut self) -> Vec<String> {
        let mut changes = Vec::new();
        pump_system_notifications();
        let Some(lister) = self.lister.as_ref() else { return changes };
        let present: Vec<(String, String)> = lister
            .ports()
            .iter()
            .filter_map(|port| Some((port.id(), lister.port_name(port).ok()?)))
            // ALSA's loopback echoes whatever is sent to it; listening to it
            // as well as the device would hear every note twice.
            .filter(|(_, name)| !name.contains("Through"))
            .collect();

        let gone: Vec<String> =
            self.open.keys().filter(|id| !present.iter().any(|(p, _)| p == *id)).cloned().collect();
        for id in gone {
            if let Some((name, connection)) = self.open.remove(&id) {
                connection.close();
                tracing::info!("MIDI port gone: {name}");
                crate::debug_log::system(&format!("midi: closed {name}"));
                changes.push(format!("{name} unplugged"));
            }
        }
        for (id, name) in present {
            if !self.open.contains_key(&id) {
                if let Some(connection) = self.connect(&id, &name) {
                    changes.push(format!("{name} connected"));
                    self.open.insert(id, (name, connection));
                }
            }
        }
        self.sinks.status.connected.store(self.any(), Ordering::Relaxed);
        self.point_follow();
        changes
    }

    fn connect(&mut self, id: &str, name: &str) -> Option<Connection> {
        let input = midir::MidiInput::new(CLIENT).ok()?;
        let port = input.find_port_by_id(id.to_string())?;
        let deck = is_deck_port(name);
        // Its number for MIDI learn, given out here on the UI thread so the
        // callback only ever reads it.
        let learn_port = if deck { NO_PORT } else { self.sinks.learned.port(name) };
        // And its number for the echo filter, the same way — one a
        // connection, never reused, unlike MIDI learn's (one a name, kept
        // across a replug, at most sixteen): a port plugged in again shows
        // itself as an echo afresh.
        let echo_port = u16::try_from(self.names.len()).unwrap_or(u16::MAX);
        self.names.push(name.to_string());
        let sinks = self.sinks.clone();
        let from = PortTag { echo: echo_port, learn: learn_port, deck };
        let result = input.connect(
            &port,
            "phosphor-in",
            move |backend, data, stamper: &mut phosphor_midi::clock::Stamper| {
                // The clock keeps the driver's own stamp, so the ticks of
                // one packet keep their spacing; everything else is stamped
                // as it arrives, as it always was.
                let arrival = phosphor_midi::clock::now_micros();
                let stamped = stamper.stamp(backend, arrival);
                let clock = data.first().is_some_and(|&s| phosphor_midi::clock_in::is_clock(s));
                sinks.receive(from, data, if clock { stamped } else { arrival });
            },
            phosphor_midi::clock::Stamper::default(),
        );
        match result {
            Ok(connection) => {
                tracing::info!("MIDI connected: {name}{}", if deck { " (the deck)" } else { "" });
                crate::debug_log::system(&format!("midi: opened {name} deck={deck}"));
                Some(connection)
            }
            Err(e) => {
                tracing::warn!("MIDI port {name} would not open: {e}");
                None
            }
        }
    }
}

/// What the bar says when port `copy` is found repeating port `of`: the
/// cause, so the fix is plain (one cable or one port too many), and that
/// the doubled notes are already gone. Under 60 columns with the `MIDI: `
/// it is shown after, for names cut to 14.
fn echo_words(copy: &str, of: &str) -> String {
    format!("{copy} repeats {of} \u{00b7} copies ignored")
}

/// Let the system's pending MIDI notifications through, so the port list
/// is the list of now. See the module notes.
#[cfg(target_os = "macos")]
fn pump_system_notifications() {
    use std::ffi::c_void;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source_handled: u8) -> i32;
    }
    // Zero seconds: handle what is waiting and return at once, so a frame
    // is never held up by it.
    // SAFETY: a CoreFoundation call with the framework's own constant, on
    // the calling thread's run loop, which always exists.
    unsafe {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 0);
    }
}

/// Elsewhere the port list is always current.
#[cfg(not(target_os = "macos"))]
fn pump_system_notifications() {}

#[cfg(test)]
mod tests {
    use super::*;

    use phosphor_app::midi_learn::source::{Kind, Source};
    use phosphor_midi::echo::CONFIRM;

    /// Sinks for a test, and the engine's end of the ring with the app's
    /// tap.
    fn sinks() -> (Sinks, phosphor_midi::ring::MidiRingReceiver, crossbeam_channel::Receiver<Tap>) {
        let (engine, ring) = phosphor_midi::ring::midi_ring_buffer();
        let (app, tap) = crossbeam_channel::unbounded();
        let sinks = Sinks {
            engine: Arc::new(Mutex::new(engine)),
            app,
            pads: Arc::default(),
            learned: Arc::default(),
            status: Arc::new(MidiStatus::new()),
            echo: Arc::default(),
            follow: Arc::default(),
        };
        (sinks, ring, tap)
    }

    fn engine_heard(ring: &mut phosphor_midi::ring::MidiRingReceiver) -> Vec<[u8; 3]> {
        let mut drained = Vec::new();
        ring.drain_into(&mut drained);
        drained.iter().map(|m| m.raw).collect()
    }

    /// A keyboard on USB whose MIDI OUT also feeds an interface: every
    /// message comes in on both ports, the second a millisecond on. Once
    /// the pair has shown itself — its first notes doubled, each once —
    /// the engine and the app hear each message once, a fast repeat of the
    /// same key still twice, and the bar names the cause once.
    #[test]
    fn a_keyboard_heard_on_two_ports_is_heard_once_and_named_once() {
        let (sinks, mut ring, tap) = sinks();
        let usb = PortTag { echo: 0, learn: NO_PORT, deck: false };
        let din = PortTag { echo: 1, learn: NO_PORT, deck: false };
        let mut t = 1_000_000;
        let mut strike = |key: u8| {
            for bytes in [[0x90, key, 100], [0x80, key, 0]] {
                sinks.receive(usb, &bytes, t);
                sinks.receive(din, &bytes, t + 960);
                t += 40_000;
            }
        };
        for _ in 0..CONFIRM {
            strike(48);
        }
        // Every strike twice until the pair is sure; the release of the
        // note that makes it sure already once.
        assert_eq!(engine_heard(&mut ring).len(), 4 * usize::from(CONFIRM) - 1, "a note was dropped before the pair was sure");
        let _ = tap.try_iter().count();
        strike(60);
        strike(60);
        assert_eq!(engine_heard(&mut ring), [[0x90, 60, 100], [0x80, 60, 0], [0x90, 60, 100], [0x80, 60, 0]], "the engine heard the copies");
        assert_eq!(tap.try_iter().count(), 4, "the app heard the copies");

        let mut inputs = MidiInputs {
            sinks,
            lister: None,
            open: HashMap::new(),
            names: vec!["Samson Carbon49 ".into(), "UMC404HD 192k".into()],
            last_scan: Instant::now(),
            followed: None,
        };
        let words = inputs.poll().expect("the doubling was never named");
        assert_eq!(words, "UMC404HD 192k repeats Samson Carbon\u{2026} \u{00b7} copies ignored");
        assert!(format!("MIDI: {words}").chars().count() <= 60, "too long for the bar: {words}");
        assert_eq!(inputs.poll(), None, "said twice");
    }

    /// Two identical controllers with the same fader learned, moved
    /// together, and the deck: every message lands, however alike — a
    /// learned control and the deck are never taken for an echo.
    #[test]
    fn two_learned_controllers_moving_together_both_land() {
        let (sinks, mut ring, tap) = sinks();
        let (a, b) = (sinks.learned.port("Box"), sinks.learned.port("Box 2"));
        let fader = |port: &str| Source { port: port.into(), channel: 0, kind: Kind::Cc, number: 7 };
        sinks.learned.claim([&fader("Box"), &fader("Box 2")]);
        let one = PortTag { echo: 0, learn: a, deck: false };
        let two = PortTag { echo: 1, learn: b, deck: false };
        let mut t = 1_000_000;
        for value in 0..40u8 {
            sinks.receive(one, &[0xB0, 7, value], t);
            sinks.receive(two, &[0xB0, 7, value], t + 900);
            t += 10_000;
        }
        assert_eq!(tap.try_iter().count(), 80, "a learned fader's move was taken for an echo");
        // The deck's pads, alike from the deck and a keyboard, all land.
        let deck = PortTag { echo: 2, learn: NO_PORT, deck: true };
        let keys = PortTag { echo: 3, learn: NO_PORT, deck: false };
        for n in 0..6u8 {
            sinks.receive(keys, &[0x90, 36 + n, 100], t);
            sinks.receive(deck, &[0x90, 36 + n, 100], t + 900);
            t += 300_000;
        }
        assert_eq!(tap.try_iter().count(), 12, "the deck's press was taken for an echo");
        let _ = engine_heard(&mut ring);
    }

    /// Two boxes sending clock, one followed: only its clock reaches the
    /// engine, every tick of it, stamped — never taken for the other's
    /// echo — and its notes and the other's as ever.
    #[test]
    fn only_the_followed_ports_clock_reaches_the_engine() {
        let (sinks, mut ring, _tap) = sinks();
        let (tr8, keystep) = (PortTag { echo: 0, learn: NO_PORT, deck: false }, PortTag { echo: 1, learn: NO_PORT, deck: false });
        sinks.follow.set(0);
        let mut t = 1_000_000;
        for _ in 0..24 {
            sinks.receive(tr8, &[0xF8], t);
            sinks.receive(keystep, &[0xF8], t + 900);
            t += 20_833;
        }
        sinks.receive(keystep, &[0xFA], t);
        sinks.receive(tr8, &[0xF2, 4, 0], t);
        sinks.receive(keystep, &[0x90, 60, 100], t);
        let mut drained = Vec::new();
        ring.drain_into(&mut drained);
        let clock: Vec<_> = drained.iter().filter(|m| m.raw[0] >= 0xF0).collect();
        assert_eq!(clock.len(), 25, "the followed port's ticks and song position, and nothing else");
        assert!(clock.iter().all(|m| m.received_micros.is_some()));
        assert_eq!(clock[24].raw, [0xF2, 4, 0]);
        assert!(drained.iter().any(|m| m.raw == [0x90, 60, 100]), "a note was kept from the engine");
        // Following nothing: no clock at all.
        sinks.follow.set(Follow::NONE);
        sinks.receive(tr8, &[0xF8], t + 30_000);
        ring.drain_into(&mut drained);
        assert!(drained.is_empty());
    }
}
