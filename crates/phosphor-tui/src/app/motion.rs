//! App methods: motion — the setting (Space+*), the scope (Space+=) and
//! the reading motion takes before each frame. See `phosphor_app::motion`.

use super::*;
use phosphor_app::motion::scope::Scope;

impl App {
    /// Before each frame: motion reads the playhead, the meters and the
    /// scope's ring. Held aside for the read, which looks at the rest of
    /// the navigation state.
    pub(crate) fn follow_motion(&mut self, snap: &phosphor_core::transport::TransportSnapshot, frame_ms: u64) {
        // The keys went to the clip view — Enter on a clip, a click, a
        // jump — so it is what the player wants to see: the scope gives
        // its place back rather than hide what the keys now drive.
        if self.nav.focused_pane == Pane::ClipView {
            self.close_scope();
        }
        let mut motion = std::mem::take(&mut self.nav.motion);
        motion.follow(&self.nav, snap, phosphor_midi::clock::now_micros() / 1_000, frame_ms);
        self.nav.motion = motion;
    }

    /// Space+*: motion a step on — off, calm, full — kept for the next run.
    pub(crate) fn step_motion(&mut self) {
        let level = self.nav.motion.level.next();
        self.nav.motion.level = level;
        if !cfg!(test) {
            level.save();
        }
        self.flash(level.message());
    }

    /// Space+=: the scope up in the clip view's place, or put away. The
    /// mixer is handed a copy of the master's ring while it is up and has
    /// it taken back when it closes, so a closed scope costs the audio
    /// thread nothing. It takes no keys: the clip view's keys go with it,
    /// so they never drive a roll that is not on the screen.
    pub(crate) fn toggle_scope(&mut self) {
        if self.close_scope() {
            return self.flash("scope closed");
        }
        let (scope, tap, keep) = Scope::open(self.nav.sample_rate);
        // The rings the mixer's end shares, held here, as a set's are: the
        // audio thread's drop is never their free.
        for part in keep.into_parts() {
            self.audio_pins.hold_any(part);
        }
        self.send_built(|out| out.push(MixerCommand::SetScopeTap(Some(tap))));
        self.nav.motion.scope = Some(Box::new(scope));
        if self.nav.focused_pane == Pane::ClipView {
            self.nav.focus_pane(Pane::Tracks);
        }
        self.flash("scope: the mix as it leaves \u{b7} spc+= closes");
    }

    /// Put the scope away, if it is up, answering whether it was.
    pub(crate) fn close_scope(&mut self) -> bool {
        if self.nav.motion.scope.take().is_none() {
            return false;
        }
        self.send_built(|out| out.push(MixerCommand::SetScopeTap(None)));
        true
    }
}
