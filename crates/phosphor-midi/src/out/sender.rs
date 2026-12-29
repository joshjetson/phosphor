//! The thread that sends: off the ring, held until due, out of the port.
//!
//! It sleeps a millisecond at a time at most, so an event pushed by the
//! audio thread waits at most that long to be seen, and yields through the
//! last millisecond before a message is due rather than trust a sleep to
//! wake on time. With nothing open it naps longer and only drains the
//! ring. The ports themselves are opened by the front end, which
//! is where the system's port list is read, and handed over open.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use super::schedule::{ClockOut, Scheduler};
use super::{OutEvent, OutKind, OutRx, ALL_CHANNELS, MAX_PORTS};

/// Somewhere bytes can be sent: an open port, or a test's record of one.
pub trait PortSink: Send {
    /// Send one message; answers whether it went.
    fn send(&mut self, message: &[u8]) -> bool;
}

impl PortSink for midir::MidiOutputConnection {
    fn send(&mut self, message: &[u8]) -> bool {
        midir::MidiOutputConnection::send(self, message).is_ok()
    }
}

/// What the front end tells the sender.
pub enum Control {
    /// Port `slot` is now this one.
    Open { slot: u8, sink: Box<dyn PortSink> },
    /// Port `slot` is closed: what it has down is ended first.
    Close { slot: u8 },
    /// Where the clock goes on port `slot`.
    Clock { slot: u8, clock: ClockOut },
    /// Send these messages on port `slot` now, in order: a program change
    /// chosen on the screen, which belongs to no block.
    Now { slot: u8, messages: Vec<[u8; 3]> },
}

/// How the sender is doing, for the screen and the tests.
#[derive(Debug, Default)]
pub struct SendStats {
    /// Messages sent.
    pub sent: AtomicU64,
    /// The latest a message has left after its moment, in microseconds.
    pub latest_us: AtomicU64,
}

/// The sender, running. Dropping it ends every note it has down and
/// stops the thread.
pub struct MidiSender {
    control: crossbeam_channel::Sender<Control>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<JoinHandle<()>>,
    stats: Arc<SendStats>,
}

/// The longest the thread sleeps while a port is open.
const AWAKE: Duration = Duration::from_millis(1);
/// The longest it sleeps with nothing open: it only drains the ring.
const IDLE: Duration = Duration::from_millis(5);

impl MidiSender {
    /// Start the thread over the sender's end of the ring.
    #[must_use]
    pub fn spawn(mut rx: OutRx) -> Self {
        let (control, orders) = crossbeam_channel::unbounded::<Control>();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stats = Arc::new(SendStats::default());
        let (stopping, counting) = (stop.clone(), stats.clone());
        let thread = std::thread::Builder::new()
            .name("phosphor-midi-out".into())
            .spawn(move || run(&mut rx, &orders, &stopping, &counting))
            .ok();
        Self { control, stop, thread, stats }
    }

    /// Tell the sender something. Never blocks.
    pub fn tell(&self, order: Control) {
        let _ = self.control.send(order);
    }

    #[must_use]
    pub fn stats(&self) -> Arc<SendStats> {
        self.stats.clone()
    }
}

impl Drop for MidiSender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    rx: &mut OutRx,
    orders: &crossbeam_channel::Receiver<Control>,
    stop: &std::sync::atomic::AtomicBool,
    stats: &SendStats,
) {
    // A thread that sleeps until a message's moment wakes late by however
    // much the system lets an ordinary thread oversleep — over a
    // millisecond on a busy Mac, which a drum machine on the clock hears
    // as wobble. Scheduled as real-time, as the audio threads are, it
    // wakes on time. A refusal (Linux without real-time permission) leaves
    // it at normal priority, a little less exact.
    if audio_thread_priority::promote_current_thread_to_real_time(48, 48_000).is_err() {
        tracing::info!("midi out runs at normal priority: real-time scheduling was refused");
    }
    let mut ports = Ports { sinks: std::array::from_fn(|_| None), stats };
    let mut schedule = Scheduler::new();
    loop {
        let quitting = stop.load(Ordering::Acquire);
        // Orders after what the audio thread pushed before them: a port is
        // never closed under notes already on their way to it without
        // those notes being ended.
        while let Some(event) = rx.pop() {
            schedule.arrive(event, &mut |slot, message| ports.send(slot, message));
        }
        // Each order in turn, a port's change in place before the next: a
        // program change sent the moment a port opens goes to that port.
        while let Ok(order) = orders.try_recv() {
            match order {
                Control::Clock { slot, clock } => schedule.set_clock(slot, clock),
                Control::Now { slot, messages } => {
                    for message in &messages {
                        let len = super::data_len(message[0]) + 1;
                        ports.send(slot, &message[..len]);
                    }
                }
                Control::Close { slot } => ports.replace(&mut schedule, slot, None),
                Control::Open { slot, sink } => ports.replace(&mut schedule, slot, Some(sink)),
            }
        }
        if quitting {
            // Nothing left sounding on any synth as the program ends.
            for slot in 0..MAX_PORTS as u8 {
                schedule.arrive(cut(slot), &mut |slot, message| ports.send(slot, message));
            }
            return;
        }
        let now = crate::clock::now_micros();
        let late = schedule.send_due(now, &mut |slot, message| ports.send(slot, message));
        stats.latest_us.fetch_max(late, Ordering::Relaxed);
        let open = ports.sinks.iter().any(Option::is_some);
        let nap = if open { AWAKE } else { IDLE };
        match schedule.next_due().map(|due| due.saturating_sub(crate::clock::now_micros())) {
            // Due within the last stretch: a sleep can overshoot by a
            // millisecond or more, so the last millisecond of the wait is
            // spent yielding instead — only when a message is about to
            // leave, a twentieth of a core with the clock running at 120.
            // Measured through a real port: tens of microseconds late
            // where sleeping alone was up to two milliseconds.
            Some(wait) if wait <= SPIN_US => spin_until(crate::clock::now_micros() + wait),
            Some(wait) => std::thread::sleep(Duration::from_micros(wait - SPIN_US).min(nap)),
            None => std::thread::sleep(nap),
        }
    }
}

/// How close to a message's moment the sender stops sleeping.
const SPIN_US: u64 = 1_000;

fn spin_until(at: u64) {
    while crate::clock::now_micros() < at {
        std::thread::yield_now();
    }
}

/// The open ports, and the count of what went out of them.
struct Ports<'a> {
    sinks: [Option<Box<dyn PortSink>>; MAX_PORTS],
    stats: &'a SendStats,
}

impl Ports<'_> {
    fn send(&mut self, slot: u8, message: &[u8]) -> bool {
        let went = self.sinks.get_mut(usize::from(slot)).and_then(Option::as_mut).is_some_and(|p| p.send(message));
        if went {
            self.stats.sent.fetch_add(1, Ordering::Relaxed);
        }
        went
    }

    /// Port `slot` is now `sink`, or closed: what the old one has down is
    /// ended on it first, and nothing meant for it goes to the new one.
    fn replace(&mut self, schedule: &mut Scheduler, slot: u8, sink: Option<Box<dyn PortSink>>) {
        schedule.arrive(cut(slot), &mut |slot, message| self.send(slot, message));
        schedule.forget(slot);
        if let Some(port) = self.sinks.get_mut(usize::from(slot)) {
            *port = sink;
        }
    }
}

fn cut(slot: u8) -> OutEvent {
    OutEvent { at: 0, dest: slot, kind: OutKind::Cut { channel: ALL_CHANNELS } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// What a probe heard: when, and the bytes.
    type Heard = Arc<Mutex<Vec<(u64, Vec<u8>)>>>;

    /// A port that keeps what it was sent, with when.
    struct Probe(Heard);

    impl PortSink for Probe {
        fn send(&mut self, message: &[u8]) -> bool {
            self.0.lock().unwrap().push((crate::clock::now_micros(), message.to_vec()));
            true
        }
    }

    fn wait_for(heard: &Heard, count: usize) {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while heard.lock().unwrap().len() < count && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A program change told the moment a port opens reaches that port:
    /// the two orders arrive together, and the open is in place first.
    #[test]
    fn a_program_sent_as_a_port_opens_reaches_it() {
        crate::clock::init();
        let (_tx, rx) = super::super::ring();
        let sender = MidiSender::spawn(rx);
        let heard = Arc::new(Mutex::new(Vec::new()));
        sender.tell(Control::Open { slot: 0, sink: Box::new(Probe(heard.clone())) });
        sender.tell(Control::Now { slot: 0, messages: vec![[0xC3, 7, 0]] });
        wait_for(&heard, 1);
        assert_eq!(heard.lock().unwrap().first().map(|(_, b)| b.clone()), Some(vec![0xC3, 7]));
    }

    /// Messages pushed ahead leave at their moments, within a couple of
    /// milliseconds, and a closed port is left with nothing down.
    #[test]
    fn messages_leave_on_time_and_a_closed_port_is_left_silent() {
        crate::clock::init();
        let (mut tx, rx) = super::super::ring();
        let sender = MidiSender::spawn(rx);
        let heard = Arc::new(Mutex::new(Vec::new()));
        sender.tell(Control::Open { slot: 2, sink: Box::new(Probe(heard.clone())) });
        std::thread::sleep(Duration::from_millis(20));
        let start = crate::clock::now_micros() + 20_000;
        for i in 0..10u64 {
            tx.push(OutEvent::bytes(start + i * 5_000, 2, &[0x90, 60 + i as u8, 100]));
        }
        wait_for(&heard, 10);
        let got = heard.lock().unwrap().clone();
        assert_eq!(got.len(), 10);
        for (i, (when, bytes)) in got.iter().enumerate() {
            let due = start + i as u64 * 5_000;
            assert_eq!(bytes[1], 60 + i as u8);
            assert!(*when >= due, "note {i} left {} us early", due - when);
            assert!(when - due < 3_000, "note {i} left {} us late", when - due);
        }
        sender.tell(Control::Close { slot: 2 });
        wait_for(&heard, 20);
        let offs = heard.lock().unwrap().iter().filter(|(_, b)| b[0] == 0x80).count();
        assert_eq!(offs, 10, "closing the port left notes down");
    }
}
