//! The mix: every strip through its fader, pan, meter and sends into the
//! master — or into the group it plays in, the groups then running their
//! inserts on that sum and going into the master themselves.
//!
//! In track order, which keeps the summing order and with it the mix
//! bit-identical however the inserts before it were spread over the
//! cores. A song with no group takes exactly the one loop it always did.

use super::*;
use feeds::FeedScratch;

/// What one block's mix needs to know besides the strips.
pub(super) struct Pass<'a> {
    pub frames: usize,
    pub any_solo: bool,
    pub has_groups: bool,
    pub key_listen: Option<KeyListen>,
    pub context: &'a FxContext<'a>,
    /// Whether someone may be playing along: the live engine, with the
    /// transport stopped or recording. A track being played live is then
    /// not held back (see [`compensation::is_monitored`]). Its keys and its
    /// clips reach one instrument, and a monitored input and its clips one
    /// buffer, so the two cannot be told apart on the strip: while the song
    /// only plays back, every track is held back, so its clips stay in time
    /// wherever the cursor is.
    pub live_input: bool,
    /// How far a meter falls this block. See [`crate::engine::vu_release`].
    pub vu_release: f32,
    /// The returns, a bit a slot, the strips feed from before their
    /// faders and pans. None in a song that has never asked, which mixes
    /// exactly as it did before.
    pub pre_sends: u8,
}

/// Every track into `master` (or its group, or the playground player
/// playing it), then every group into `master` — each strip that plays
/// into the master also into its stem, when an offline render asked for
/// stems (see [`stems`]).
pub(super) fn mix_tracks(
    tracks: &mut [AudioTrack],
    (buses, scratch): (&mut [BusStrip; MAX_RETURNS], &mut FeedScratch),
    workers: &Workers,
    (master_l, master_r): (&mut [f32], &mut [f32]),
    playground: &mut playground::Playground,
    mut stems: Option<&mut stems::StemTaps>,
    pass: &Pass,
) {
    let frames = pass.frames;
    if pass.has_groups && pass.any_solo {
        groups::mark_solo_kin(tracks);
    }
    for index in 0..tracks.len() {
        if pass.has_groups && tracks[index].kind == TrackKind::Group {
            continue;
        }
        let volume = groups::strip_volume(tracks, index, pass.any_solo);
        // A track a playground player holds plays into that player — the
        // deck's crossfader and cue are its — rather than its group or the
        // master, its sends scaled as the player says. Three comparisons a
        // track.
        if let Some((sum, sends)) = playground.track_sum(tracks[index].id, frames) {
            mix_strip(&mut tracks[index], (volume, sends, None), sum, (buses, scratch), pass);
            continue;
        }
        match tracks[index].group_at {
            Some(group) => {
                let (track, group) = groups::with_group(tracks, index, group);
                // The group's mute lane gates its tracks' sends, ramped as
                // the group's own sum is.
                let gate = group.env.has_mute_lane().then_some(&*group.env);
                let sum = (&mut group.buf_l[..frames], &mut group.buf_r[..frames]);
                mix_strip(track, (volume, 1.0, gate), sum, (buses, scratch), pass);
            }
            None => {
                let sum = (&mut *master_l, &mut *master_r);
                let played = mix_strip(&mut tracks[index], (volume, 1.0, None), sum, (buses, scratch), pass);
                tap(stems.as_deref_mut(), index, &tracks[index], played, frames);
            }
        }
    }

    // ── The groups: their inserts on their children's sum, then their
    // own fader into the master ──
    if pass.has_groups {
        let each = EachMut::new(tracks);
        workers.for_each(each.len(), &|index| {
            // SAFETY: the job's own index.
            let track = unsafe { each.get(index) };
            if track.kind == TrackKind::Group {
                track.render_unkeyed_strip(frames, pass.key_listen, pass.context);
            }
        });
        for index in 0..tracks.len() {
            if tracks[index].kind != TrackKind::Group {
                continue;
            }
            let volume = groups::strip_volume(tracks, index, pass.any_solo);
            let played = mix_strip(&mut tracks[index], (volume, 1.0, None), (&mut *master_l, &mut *master_r), (buses, scratch), pass);
            tap(stems.as_deref_mut(), index, &tracks[index], played, frames);
        }
    }
}

/// What a strip that played into the master — or did not, this block —
/// leaves in its stem, when a render of stems asked for one: a look-up a
/// strip, and nothing at all in any other render.
fn tap(stems: Option<&mut stems::StemTaps>, index: usize, track: &AudioTrack, played: bool, frames: usize) {
    let Some(stems) = stems else { return };
    let Some(at) = stems.track(index) else { return };
    stems.take(at, frames, played.then_some((&track.work_l[..], &track.work_r[..])));
}

/// One strip through its fader, pan and meter into `sum` — the master, or
/// the group the track plays into — and out of its sends into the buses.
///
/// Mute and solo are applied here, at the fader (`volume` is `None` when
/// either silences the strip), which is what makes them kill the sends as
/// well — those taken before the fader too: a muted track is silent in its
/// reverb. `send_scale` multiplies the sends on top — one for every strip
/// but a track a playground player holds (see `Playground::track_sum`);
/// times one is the very same samples. `gate` is the group's lanes when
/// the group the track plays in has a mute lane: it opens and closes the
/// sends on the step grid, ramped over a step as the group's sum is, so a
/// group's mute lane takes its tracks out of the reverb as its mute button
/// does, without a click.
///
/// Answers whether the strip played into `sum` — and so whether its work
/// buffers hold what it added there, which is what a stem takes.
fn mix_strip(
    track: &mut AudioTrack,
    (volume, send_scale, gate): (Option<f32>, f32, Option<&envelopes::TrackEnvelopes>),
    sum: (&mut [f32], &mut [f32]),
    (buses, scratch): (&mut [BusStrip; MAX_RETURNS], &mut FeedScratch),
    pass: &Pass,
) -> bool {
    let Pass { frames, live_input, vu_release, pre_sends, .. } = *pass;
    let (sum_l, sum_r) = sum;
    let work_l = &mut track.work_l;
    let work_r = &mut track.work_r;
    // Held back to meet the latest path before anything else, so the sends
    // are in time too, and every block — a muted track's line keeps moving
    // rather than replaying old sound when it comes back. A track being
    // played live is not held back, but its line still takes its sound, so
    // it holds what the track just played when the track is held back again.
    // See [`compensation`].
    if let Some(line) = track.pdc.as_mut() {
        if live_input && compensation::is_monitored(&track.handle, track.kind) {
            line.feed(&work_l[..frames], &work_r[..frames]);
        } else {
            line.process(&mut work_l[..frames], &mut work_r[..frames]);
        }
    }
    // A silent strip is skipped rather than multiplied by zero. Not for the
    // cycles: `NaN * 0.0` is `NaN`, so a muted track whose instrument has
    // diverged would otherwise take the whole mix with it — the limiter
    // would render the *master* as silence rather than the one track the
    // user muted. A fader at the bottom is silent too, but for the sends
    // taken before it: those still play, and nothing else of the strip.
    // What the instrument sent on to the returns itself — a Dream layer's
    // own sends — after its own sound and beside it: none for every other
    // instrument, and none from a frozen track, whose instrument is not
    // run. One look a strip. Each is held back as the dry sound is, by the
    // track's inserts and its line together (see `compensation`), its line
    // run every block, fed or not, so what it holds still comes out.
    let raw = track.instrument.as_deref().filter(|_| track.frozen.is_none()).and_then(|i| i.send_feeds());
    let monitored = live_input && compensation::is_monitored(&track.handle, track.kind);
    let feeds = feeds::held_back(raw, &mut track.feed_pdc, scratch, frames, monitored);
    let fed = (0..MAX_RETURNS).filter(|&s| feeds[s].is_some()).fold(0u8, |m, s| m | 1 << s);
    let pre_fed = fed & pre_sends;
    let post_fed = fed & !pre_sends;
    let pre_open = pre_fed != 0 || (0..MAX_RETURNS).any(|slot| pre_sends & (1 << slot) != 0 && track.send[slot] > 0.0);
    // A fader a lane rides is heard wherever the player left it — and so
    // is a send a lane rides — so neither counts as a silent strip.
    let ridden = track.env.moves_volume() || track.env.moves_sends();
    let volume = match volume {
        Some(volume) if volume != 0.0 || pre_open || ridden => volume,
        _ => {
            track.handle.vu.publish(0.0, 0.0, vu_release);
            // The strip was silent, so a ramp after a jump starts from
            // silence, not from the gains it had before it was muted.
            track.lfos.ended(lfo::StripGains { left: 0.0, right: 0.0, send: [0.0; MAX_RETURNS], volume: 0.0, pan: track.pan, open: 0.0 });
            return false;
        }
    };
    let direct = volume != 0.0 || track.env.moves_volume();

    // The fader, the pan and the sends as gains, at the ends of each piece
    // of the block and ramped between them. A strip nothing moves is one
    // piece with the same gains at both ends, and a ramp of no height
    // multiplies out to exactly the gain it always had; one an LFO or a
    // lane moves is ramped on the LFO's step grid (see [`lfo`]).
    let lfos = &track.lfos;
    let env = &mut track.env;
    let settings = (volume, track.pan, track.send);
    let piece = if lfos.ramps_strip(env) || gate.is_some() { lfo::LFO_STEP } else { frames };
    let first = lfos.strip_gains(env, settings, 0, frames);
    let mut from = lfos.ramp_from(env, first);
    let open = |at: usize| gate.and_then(|g| g.gate_at(at, frames)).unwrap_or(1.0);
    let mut open_from = open(0);
    let mut peak_l = 0.0f32;
    let mut peak_r = 0.0f32;
    for (at, end) in lfo::pieces(frames, piece) {
        let to = lfos.strip_gains(env, settings, end, frames);
        let open_to = open(end);
        // One multiply per sample for the ramp's place, not a divide per
        // gain: every strip runs this, and most have nothing moving them.
        let per_frame = 1.0 / (end - at) as f32;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        // Every slot is looked at — eight comparisons a piece, bounded by
        // `MAX_RETURNS` — and only an open send does any work per sample.
        // In slot order, which is the order A and B were always summed in.
        let send = |bus: &mut BusStrip, slot: usize, work_l: &[f32], work_r: &[f32]| {
            let (a, b) = (from.send[slot] * send_scale * open_from, to.send[slot] * send_scale * open_to);
            // A slot with no return in it takes nothing, whatever a send
            // still says — an LFO swinging up from the level the removal
            // closed, say: it is no strip, and nothing it held is heard.
            if (a <= 0.0 && b <= 0.0) || bus.handle.is_none() {
                return;
            }
            bus.fed = true;
            bus.dirty = true;
            for i in at..end {
                let level = lerp(a, b, (i - at) as f32 * per_frame);
                bus.buf_l[i] += work_l[i] * level;
                bus.buf_r[i] += work_r[i] * level;
            }
        };

        // What the instrument fed a return itself, at `(a, b)` across the
        // piece on top of its own levels: after the fader, the fader's
        // gain; before it, the strip's mute lane alone. Mute and solo have
        // already silenced the strip, feeds and all, when they do.
        let feed = |bus: &mut BusStrip, slot: usize, (a, b): (f32, f32)| {
            let Some((feed_l, feed_r)) = feeds[slot] else { return };
            let (a, b) = (a * send_scale * open_from, b * send_scale * open_to);
            if (a <= 0.0 && b <= 0.0) || bus.handle.is_none() {
                return;
            }
            bus.fed = true;
            bus.dirty = true;
            for i in at..end.min(feed_l.len()) {
                let level = lerp(a, b, (i - at) as f32 * per_frame);
                bus.buf_l[i] += feed_l[i] * level;
                bus.buf_r[i] += feed_r[i] * level;
            }
        };

        // ── Sends before the fader ──
        //
        // From the strip as its inserts left it, before the fader and the
        // pan touch it, so a fader ride leaves the reverb where it is.
        if pre_sends != 0 {
            for (slot, bus) in buses.iter_mut().enumerate().filter(|(slot, _)| pre_sends & (1 << slot) != 0) {
                send(bus, slot, work_l, work_r);
                if pre_fed & (1 << slot) != 0 {
                    feed(bus, slot, (from.open, to.open));
                }
            }
        }
        // A fader at the bottom plays its pre-fader sends and nothing more.
        if direct {
            for i in at..end {
                let t = (i - at) as f32 * per_frame;
                let l = work_l[i] * lerp(from.left, to.left, t);
                let r = work_r[i] * lerp(from.right, to.right, t);
                work_l[i] = l;
                work_r[i] = r;
                peak_l = peak_l.max(l.abs());
                peak_r = peak_r.max(r.abs());
                sum_l[i] += l;
                sum_r[i] += r;
            }

            // ── Sends after the fader ──
            //
            // Post-fader and post-pan, so a track that is muted, soloed
            // out or faded down goes quiet in the reverb too.
            for (slot, bus) in buses.iter_mut().enumerate().filter(|(slot, _)| pre_sends & (1 << slot) == 0) {
                send(bus, slot, work_l, work_r);
                if post_fed & (1 << slot) != 0 {
                    feed(bus, slot, (from.volume, to.volume));
                }
            }
        }
        from = to;
        open_from = open_to;
    }
    if frames > 0 {
        track.lfos.ended(from);
    }

    // The channel meter reads here — after the inserts, the fader and the
    // pan — so that pulling the fader down moves it. It used to read the
    // instrument's raw output, which meant the meter showed what the track
    // *would* have been.
    track.handle.vu.publish(peak_l, peak_r, vu_release);
    direct
}

