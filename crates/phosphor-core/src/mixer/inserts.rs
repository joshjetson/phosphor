//! Pass two's first half: every strip's inserts, each strip on its own.
//!
//! A track's inserts read two things and write one. They read the track's
//! own pass-one output and, when its chain is keyed, another track's; they
//! write the track's own work buffers and nothing else. So the strips can be
//! run in any order, on any thread, and every one comes out the same — which
//! is what lets [`super::Mixer::process`] hand them to however many cores the
//! machine has, and still sum them into the mix in track order.
//!
//! A strip nothing keys reads only its own track, so it is run in the same
//! job as that track's instrument, the moment the instrument is done: one
//! batch of work for most sessions rather than two, and nobody waiting at
//! a barrier for the slowest instrument before the first insert can start.
//! Only a keyed strip has to wait for the others, and those alone run
//! afterwards, through [`Strips`].
//!
//! [`Strips`] is how the tracks are shared out to that work a field at a
//! time: a job gets its own track's chain and work buffers to write, and
//! every track's pass-one buffers to read. That split is the whole of the
//! safety argument, and it lives here and nowhere else.

use std::marker::PhantomData;
use std::ptr::{addr_of, addr_of_mut};

use super::envelopes::TrackEnvelopes;
use super::lfo::TrackLfos;
use super::{AudioTrack, BusStrip};
use crate::fx::{ChainKeys, Effect, FxChain, FxContext, FxScratch, KeyListen, NO_KEYS};
use phosphor_plugin::pad_tap::PadTaps;

/// A strip's channel processing, if it has any.
type Channel = Option<Box<dyn Effect>>;

/// The tracks, lent out to the insert jobs a field at a time.
pub(super) struct Strips<'a> {
    tracks: *mut AudioTrack,
    len: usize,
    frames: usize,
    key_listen: Option<KeyListen>,
    _borrow: PhantomData<&'a mut [AudioTrack]>,
}

// SAFETY: a `Strips` hands out, for each track, a mutable borrow of fields
// pass one does not touch afterwards (`chain` — its slots' keys with it —
// `channel`, `work_l`, `work_r`, `fx_scratch`, `env`) to exactly one job,
// and shared borrows of fields nothing writes while it is alive (`buf_l`,
// `buf_r`, `pad_taps`, `id`, `keyed`, `lfos`) to any job.
// Those sets are disjoint, so no two threads ever reach the same memory with
// one of them writing. `AudioTrack` is `Send`, so its fields may be used from
// another thread.
unsafe impl Sync for Strips<'_> {}

/// The slot on track `id` whose key is being listened to, if one is.
pub(super) fn listened_slot(key_listen: Option<KeyListen>, id: usize) -> Option<usize> {
    key_listen.filter(|listen| listen.track == id).map(|listen| listen.slot)
}

/// Every slot's sidechain key, resolved from the stored identity to a
/// position every block, never cached: a track that has been deleted must
/// fall back to the internal key *this* block rather than reading whatever
/// now sits where it used to. A key that names this same track is no key
/// at all. Monitoring a slot's key needs it resolved whether or not its
/// effect asked for one — the point of the switch is to hear what a
/// compressor *would* be keying off.
///
/// At most six slots a track, each a walk of the track list only when it
/// names a key: the cost the one key a track had before. Settled before
/// any sound is made, because it decides which strips can run alongside
/// their own instrument.
pub(super) fn resolve_keys(tracks: &mut [AudioTrack], key_listen: Option<KeyListen>, num_frames: usize) {
    use crate::project::TrackKind;
    for index in 0..tracks.len() {
        let track = &tracks[index];
        let listened = listened_slot(key_listen, track.id);
        let mut from = [None; crate::fx::MAX_FX_SLOTS];
        for (at, slot) in track.chain.slots().enumerate() {
            // A frozen track's inserts are in its frozen audio: there is
            // nothing left on it to key.
            from[at] = slot
                .key()
                .source()
                .filter(|_| !track.is_frozen() && (slot.effect().wants_key() || listened == Some(at)))
                // A group is never a key: what a key reads is a track's own
                // sound before its inserts, and a group's is its tracks'
                // sum, which is not made until after every keyed strip has
                // run — a key on one would read silence. The slot keys off
                // its own track instead, as with a key whose track is gone.
                //
                // Nor is a frozen track: its sound before its inserts is
                // gone, rendered into audio that is after them — keying off
                // that would duck differently from the song as it was. The
                // slot keys off its own track, and the front end says so.
                .and_then(|id| tracks.iter().position(|t| t.id == id && t.kind != TrackKind::Group && !t.is_frozen()))
                .filter(|&position| position != index);
        }
        let track = &mut tracks[index];
        for (slot, from) in track.chain.slots_mut().zip(from) {
            slot.key.from = from;
            slot.key.tap = None;
        }
        track.keyed = from.iter().any(Option::is_some);
        if track.work_l.len() < num_frames {
            track.work_l.resize(num_frames, 0.0);
            track.work_r.resize(num_frames, 0.0);
        }
    }
}

impl<'a> Strips<'a> {
    pub(super) fn new(tracks: &'a mut [AudioTrack], frames: usize, key_listen: Option<KeyListen>) -> Self {
        Self { tracks: tracks.as_mut_ptr(), len: tracks.len(), frames, key_listen, _borrow: PhantomData }
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// Track `i`'s pass-one output: the sidechain tap.
    fn tap(&self, i: usize) -> (&[f32], &[f32]) {
        assert!(i < self.len);
        // SAFETY: in bounds; `buf_l`/`buf_r` are only read while the strips
        // are out (see the `Sync` impl).
        unsafe {
            let track = self.tracks.add(i);
            let left: &Vec<f32> = &*addr_of!((*track).buf_l);
            let right: &Vec<f32> = &*addr_of!((*track).buf_r);
            (&left[..self.frames], &right[..self.frames])
        }
    }

    /// Track `i`'s key as track `keyed` reads it: the pad its key names
    /// (`tap` in `i`'s taps), or `i`'s whole pass-one output.
    fn key_of(&self, i: usize, tap: Option<usize>) -> (&[f32], &[f32]) {
        assert!(i < self.len);
        let Some(tap) = tap else { return self.tap(i) };
        // SAFETY: in bounds; `pad_taps` is only read while the strips are
        // out (see the `Sync` impl).
        let taps: &Option<Box<PadTaps>> = unsafe { &*addr_of!((*self.tracks.add(i)).pad_taps) };
        // A tap is only resolved for a track that has taps sized for this
        // block (`pad_keys`), so this is the pad, `frames` long.
        match taps.as_deref() {
            Some(taps) => taps.tap(tap),
            None => self.tap(i),
        }
    }

    /// Run track `i`'s inserts into its own work buffers.
    ///
    /// # Safety
    ///
    /// Each index is run by at most one caller at a time: the job owns that
    /// track's chain and work buffers while it runs.
    pub(super) unsafe fn run(&self, i: usize, context: &FxContext<'_>) {
        assert!(i < self.len);
        let frames = self.frames;
        let track = self.tracks.add(i);
        let id = *addr_of!((*track).id);
        let own = self.tap(i);
        let chain = &mut *addr_of_mut!((*track).chain);
        // Each slot's key, read out of this job's own chain: other tracks'
        // pass-one buffers, which nothing writes while the strips are out.
        let mut keys: ChainKeys<'_> = NO_KEYS;
        for (key, slot) in keys.iter_mut().zip(chain.slots()) {
            *key = slot.key().from.map(|source| self.key_of(source, slot.key().tap));
        }
        let channel: &mut Channel = &mut *addr_of_mut!((*track).channel);
        let work_l: &mut Vec<f32> = &mut *addr_of_mut!((*track).work_l);
        let work_r: &mut Vec<f32> = &mut *addr_of_mut!((*track).work_r);
        let scratch = &mut *addr_of_mut!((*track).fx_scratch);
        let lfos = &*addr_of!((*track).lfos);
        let env = &mut *addr_of_mut!((*track).env);
        run_strip(
            (chain, channel, lfos, env),
            own,
            &keys,
            (&mut work_l[..frames], &mut work_r[..frames]),
            scratch,
            listened_slot(self.key_listen, id),
            context,
        );
    }

    /// Whether track `i`'s chain is keyed off another track, and so has to
    /// wait for every instrument before it can run.
    pub(super) fn keyed(&self, i: usize) -> bool {
        assert!(i < self.len);
        // SAFETY: in bounds; `keyed` is only read while the strips are out.
        unsafe { *addr_of!((*self.tracks.add(i)).keyed) }
    }
}

/// One strip's inserts: the track's own pass-one output `own` through its
/// chain and its channel EQ into `work`, each slot keyed by its own entry
/// of `keys`.
///
/// Both ways a strip is run come here — straight after its own instrument
/// when nothing keys it, or once every instrument is done when something
/// does — so the two cannot drift apart.
pub(super) fn run_strip(
    (chain, channel, lfos, env): (&mut FxChain, &mut Channel, &TrackLfos, &mut TrackEnvelopes),
    own: (&[f32], &[f32]),
    keys: &ChainKeys<'_>,
    work: (&mut [f32], &mut [f32]),
    scratch: &mut FxScratch,
    listening: Option<usize>,
    context: &FxContext<'_>,
) {
    let (own_l, own_r) = own;
    let (work_l, work_r) = work;

    // The inserts run on a copy so that `buf_l`/`buf_r` stay as the
    // instrument left them — they are every keyed chain's tap.
    work_l.copy_from_slice(own_l);
    work_r.copy_from_slice(own_r);
    if !chain.is_empty() {
        lfos.run_chain((chain, env), (work_l, work_r), scratch, keys, context);
    }
    // The console's order: the insert point, then the channel's EQ — the
    // last word on the tone before the fader and every send. A strip with
    // none takes exactly the path it always did.
    if let Some(channel) = channel.as_mut() {
        crate::rest::run_effect(channel.as_mut(), work_l, work_r, context);
    }

    // ── Key listen ──
    //
    // The listened slot's key replaces this track's signal, *after* the
    // chain has run — so the gain-reduction meter goes on moving while the
    // key is being auditioned, which is most of what the switch is for.
    // What is heard is the key as the sidechain tap defines it:
    // post-instrument, pre-insert, and this track's own signal when the
    // slot names no other track.
    //
    // It is here and not inside the compressor deliberately. A slot
    // cannot replace the track's output, and a version that wrote the key
    // into the buffer from inside the chain would make what you hear
    // depend on which effects happen to sit after it. The cost is that
    // the detector's high-pass is not in what you hear; the compensation
    // is that what you hear does not change when you add a delay.
    if let Some(slot) = listening {
        let (left, right) = keys.get(slot).copied().flatten().unwrap_or((own_l, own_r));
        work_l.copy_from_slice(left);
        work_r.copy_from_slice(right);
    }
}

/// Run a send bus's own inserts over what the tracks fed it.
///
/// A bus with nothing in it and nothing fed to it is skipped entirely, which
/// is what keeps a session with no sends bit-identical to one from before
/// they existed.
pub(super) fn run_bus(bus: &mut BusStrip, frames: usize, context: &FxContext<'_>) {
    // A bus held back for another bus's latency runs every block, fed or
    // not, so what is in its line still comes out after the sends stop. A
    // line at no delay only keeps the bus's past, for when its delay moves:
    // silence in is silence out, and an empty return stays asleep.
    if let Some(line) = bus.pdc.as_mut() {
        line.process(&mut bus.buf_l[..frames], &mut bus.buf_r[..frames]);
        if line.holds_back() {
            bus.fed = true;
            bus.dirty = true;
        }
    }
    if (!bus.fed && bus.chain.is_empty()) || bus.handle.is_none() {
        return;
    }
    bus.dirty = true;
    bus.chain.process(&mut bus.buf_l[..frames], &mut bus.buf_r[..frames], context, &mut bus.fx_scratch);
    // A return's own EQ, on what its effects made: the reverb's tone.
    if let Some(channel) = bus.channel.as_mut() {
        crate::rest::run_effect(channel.as_mut(), &mut bus.buf_l[..frames], &mut bus.buf_r[..frames], context);
    }
}
