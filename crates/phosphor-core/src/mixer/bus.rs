//! The send buses, and the rules every strip that is not a track answers
//! to: what a bus is, its gain, who solo spares, and how a bus returns into
//! the master.
//!
//! Moved out of the mixer's own file whole; a bus's inserts run in
//! [`inserts::run_bus`].

use super::*;

/// One of the two send buses: what the tracks feed, what it runs, and what it
/// returns to the master.
///
/// Not an [`AudioTrack`]. A bus has no instrument, no clips, no pattern, no
/// recording and no sends of its own — modelling it as a track would mean six
/// fields that are permanently `None` on two of the three strips in every
/// session, and an `audible` rule that has to remember to exempt it from
/// solo. Being a different type means the solo exemption is structural: the
/// bus is not in the list solo is computed over.
pub(super) struct BusStrip {
    /// The UI's handle: mute, return level and the bus meter. `None` until
    /// the front end attaches one, which is what an `AddTrack` carrying a bus
    /// kind does.
    pub(super) handle: Option<Arc<TrackHandle>>,
    /// The bus's own six inserts — the reverb, the delay.
    pub(super) chain: FxChain,
    /// The return's channel processing — its EQ — after its inserts; `None`
    /// until the front end first needs one. See [`MixerCommand::AddChannel`].
    pub(super) channel: Option<Box<dyn Effect>>,
    pub(super) buf_l: Vec<f32>,
    pub(super) buf_r: Vec<f32>,
    /// The dry copy a bypass crossfade in the bus's chain needs.
    pub(super) fx_scratch: FxScratch,
    /// Whether any track sent to the bus this block. A bus with nothing in it
    /// and nothing fed to it is skipped entirely, which is what keeps a
    /// session with no sends bit-identical to one from before they existed.
    pub(super) fed: bool,
    /// How far the bus is held back to meet a later bus. See
    /// [`compensation`].
    pub(super) pdc: Option<compensation::DelayLine>,
    /// Whether anything has been written into the buffers since they were
    /// last cleared. A slot no song uses is never written, so the start of
    /// every block costs it a flag rather than two buffers of zeros.
    pub(super) dirty: bool,
    /// Where the return sits in the master's image, −1..=1, by the same
    /// law a track's pan uses: centre is unity in both channels, so a
    /// return no one has panned is the very same samples.
    pub(super) pan: f32,
    /// Whether the tracks feed it from before their faders and pans rather
    /// than after: a fader ride then leaves the send where it is. Mute and
    /// solo still close it — a muted track is silent in its reverb too.
    pub(super) pre_fader: bool,
}

impl BusStrip {
    pub(super) fn new(sample_rate: u32, max_buffer_size: usize) -> Self {
        Self {
            handle: None,
            chain: FxChain::new(sample_rate),
            channel: None,
            buf_l: vec![0.0; max_buffer_size],
            buf_r: vec![0.0; max_buffer_size],
            fx_scratch: FxScratch::new(max_buffer_size),
            fed: false,
            pdc: None,
            dirty: false,
            pan: 0.0,
            pre_fader: false,
        }
    }

    /// Ready for a block of `frames`: its buffers silent and nothing fed.
    pub(super) fn begin_block(&mut self, frames: usize) {
        // Dead code in practice, as for the master's buffers: a block past
        // the device's own stated maximum.
        if self.buf_l.len() < frames {
            self.buf_l.resize(frames, 0.0);
            self.buf_r.resize(frames, 0.0);
            self.dirty = true;
        }
        if self.dirty {
            self.buf_l[..frames].fill(0.0);
            self.buf_r[..frames].fill(0.0);
            self.dirty = false;
        }
        self.fed = false;
    }

    /// The bus's return level into the master, and whether it is muted.
    ///
    /// Both come from the same [`TrackHandle`] a track's fader does, so the
    /// return is the strip's fader rather than a control of its own. Only
    /// asked of a slot with a return in it: an empty slot is never summed
    /// (see [`return_bus`]).
    pub(super) fn return_gain(&self) -> f32 {
        strip_gain(self.handle.as_deref())
    }

    /// The return level and the return's pan by the tracks' own law, left
    /// and right: what each of its samples is multiplied by on the way into
    /// the master. A return at the centre is unity on both sides — the very
    /// same samples.
    pub(super) fn return_gains(&self) -> (f32, f32) {
        let gain = self.return_gain();
        let (pan_l, pan_r) = pan_gains(self.pan);
        (gain * pan_l, gain * pan_r)
    }
}

impl Mixer {
    /// The return in `slot` taken out of the song — see
    /// [`MixerCommand::RemoveReturn`]. What it held goes home down the
    /// retire channel; the strip itself stays, built, for the next return
    /// put in the slot.
    pub(super) fn remove_return(&mut self, slot: ReturnSlot) {
        let Self { tracks, returns, retire, .. } = self;
        for track in tracks.iter_mut() {
            track.set_send(slot, 0.0);
        }
        let bus = &mut returns[slot.index()];
        while let Some(effect) = bus.chain.len().checked_sub(1).and_then(|last| bus.chain.remove(last)) {
            retire_to(retire.as_ref(), Retired::Effect(effect));
        }
        if let Some(channel) = bus.channel.take() {
            retire_to(retire.as_ref(), Retired::Effect(channel));
        }
        if let Some(handle) = bus.handle.take() {
            retire_to(retire.as_ref(), Retired::Handle(handle));
        }
        if let Some(line) = bus.pdc.take() {
            retire_to(retire.as_ref(), Retired::DelayLine(line));
        }
        bus.buf_l.fill(0.0);
        bus.buf_r.fill(0.0);
        bus.dirty = false;
        bus.fed = false;
        bus.pan = 0.0;
        bus.pre_fader = false;
    }
}

/// Whether a track kind is one of the strips the mix returns *into*, rather
/// than one that feeds it.
pub(super) fn is_bus(kind: TrackKind) -> bool {
    matches!(kind, TrackKind::Return(_) | TrackKind::Master)
}

/// A bus's or the master's gain this block: its fader, or nothing when it
/// is muted. A strip with no handle attached passes at unity: the audio has
/// to go somewhere, and silence would be a worse default than loud.
///
/// Read once a block and applied flat, the way a track's fader is.
pub(super) fn strip_gain(handle: Option<&TrackHandle>) -> f32 {
    match handle {
        Some(h) if h.config.is_muted() => 0.0,
        Some(h) => h.config.get_volume(),
        None => 1.0,
    }
}

/// Whether a strip's fader passes signal this block.
///
/// Solo is a statement about the tracks, not about the mix bus: a soloed
/// track still wants its reverb, and a master that solo could silence would
/// make the whole feature a mute button. So the buses and the master answer
/// to mute alone.
pub(super) fn is_audible(kind: TrackKind, muted: bool, soloed: bool, any_solo: bool) -> bool {
    if muted {
        return false;
    }
    is_bus(kind) || !any_solo || soloed
}

/// Return a send bus into the master: its return level, its meter, and the
/// sum. Its inserts have already run — see [`inserts::run_bus`].
///
/// Skipped whole when nothing was sent to it and it has no effects in it. An
/// empty bus that still ran would add `+0.0` to every sample of the master —
/// harmless arithmetically, but it is the difference between "a session with
/// no sends renders exactly as it did before sends existed" being a
/// guarantee and being a claim about floating-point zero. Answers whether
/// it played.
pub(super) fn return_bus(bus: &mut BusStrip, master_l: &mut [f32], master_r: &mut [f32], vu_release: f32) -> bool {
    // A slot with no return in it is no strip: whatever reached it (it
    // should be nothing — see `mix::mix_strip`) is never heard.
    if (!bus.fed && bus.chain.is_empty()) || bus.handle.is_none() {
        if let Some(handle) = &bus.handle {
            handle.vu.publish(0.0, 0.0, vu_release);
        }
        return false;
    }

    let frames = master_l.len();
    let (gain_l, gain_r) = bus.return_gains();
    let mut peak_l = 0.0f32;
    let mut peak_r = 0.0f32;
    for i in 0..frames {
        let l = bus.buf_l[i] * gain_l;
        let r = bus.buf_r[i] * gain_r;
        peak_l = peak_l.max(l.abs());
        peak_r = peak_r.max(r.abs());
        master_l[i] += l;
        master_r[i] += r;
    }

    // The bus meter reads after its own chain and its return level, which is
    // the level it actually contributes to the mix.
    if let Some(handle) = &bus.handle {
        handle.vu.publish(peak_l, peak_r, vu_release);
    }
    true
}
