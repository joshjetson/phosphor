//! App methods: a long recording's band, read off the screen's thread
//! while the chop screen waits on it — `listening… 40% · esc stops`.
//!
//! The plan says which band it waits on (see `ChopPlan::waiting`); this
//! starts the reading, watches it once a frame, hands the curve over when
//! it is done, and stops it on Esc or when the screen closes. Nothing is
//! said for the first moments, so a band read in a blink never flashes a
//! line.

use std::time::{Duration, Instant};

use phosphor_app::sampler::chop::listen::Listening;

use super::*;

/// How long a listening runs before the screen says so.
const QUIET: Duration = Duration::from_millis(300);

/// A band being read for the chop screen.
pub(crate) struct ChopListen {
    job: Listening,
    /// The sampler the chop is open on, by its mixer id.
    track_id: usize,
    started: Instant,
}

impl App {
    /// Start reading the band the chop waits on, when it waits on one that
    /// is not already being read. Asked after every change to the plan.
    pub(crate) fn listen_for_chop(&mut self) {
        let Some(chop) = self.nav.sampler_chop.as_deref() else { return };
        let Some(band) = chop.plan.waiting() else { return };
        if self.chop_listening.as_ref().is_some_and(|l| l.job.band == band && l.track_id == chop.track_id) {
            return;
        }
        // Another band was being read: this one is wanted now.
        self.stop_chop_listening();
        let Some(chop) = self.nav.sampler_chop.as_deref() else { return };
        let (pcm, region, track_id) = (Arc::clone(chop.plan.pcm()), chop.plan.region(), chop.track_id);
        match Listening::start(pcm, region, band) {
            Ok(job) => self.chop_listening = Some(ChopListen { job, track_id, started: Instant::now() }),
            Err(why) => self.flash(why),
        }
    }

    /// Once a frame: the progress onto the screen, or the band handed
    /// over.
    pub(crate) fn poll_chop_listening(&mut self) {
        let Some(listen) = self.chop_listening.as_ref() else { return };
        if !listen.job.finished() {
            let shown = (listen.started.elapsed() >= QUIET).then(|| listen.job.fraction());
            if let Some(chop) = self.nav.sampler_chop.as_deref_mut() {
                // Said only while the screen waits on it: a band left for
                // another goes on being read, to be kept, without a word.
                chop.listening = shown.filter(|_| chop.plan.waiting() == Some(listen.job.band));
            }
            return;
        }
        let Some(listen) = self.chop_listening.take() else { return };
        let band = listen.job.band;
        let heard = listen.job.outcome();
        let Some(chop) = self.nav.sampler_chop.as_deref_mut().filter(|c| c.track_id == listen.track_id) else { return };
        chop.listening = None;
        if let Some(curve) = heard {
            chop.plan.install(band, curve);
            chop.clamp();
            let count = chop.plan.cuts().len();
            self.flash(format!("heard \u{00b7} {count} slice{}", if count == 1 { "" } else { "s" }));
            self.audition_chop_slice();
        }
    }

    /// Esc while a band is being read: stop it, and go back to the band
    /// the cuts came from. Answers whether there was a listening to stop;
    /// with nothing heard yet the chop closes, nothing changed.
    pub(crate) fn esc_stops_chop_listening(&mut self) -> bool {
        let waits = self.nav.sampler_chop.as_deref().is_some_and(|c| c.plan.waiting().is_some());
        if self.chop_listening.is_none() || !waits {
            return false;
        }
        self.stop_chop_listening();
        let Some(chop) = self.nav.sampler_chop.as_deref_mut() else { return true };
        if chop.plan.stop_waiting() {
            let band = phosphor_app::sampler::chop::controls::band_label(chop.plan.band);
            self.flash(format!("stopped listening \u{00b7} back to {band}"));
        } else {
            self.close_chop("chop cancelled \u{00b7} nothing changed");
        }
        true
    }

    /// Stop whatever is being read: a new band wanted, the screen closed,
    /// another song opened.
    pub(crate) fn stop_chop_listening(&mut self) {
        if let Some(listen) = self.chop_listening.take() {
            listen.job.cancel();
        }
        if let Some(chop) = self.nav.sampler_chop.as_deref_mut() {
            chop.listening = None;
        }
    }
}
