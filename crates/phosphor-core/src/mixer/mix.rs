//! The mix: every strip through its fader, pan, meter and sends into the
//! master — or into the group it plays in, the groups then running their
//! inserts on that sum and going into the master themselves.
//!
//! In track order, which keeps the summing order and with it the mix
//! bit-identical however the inserts before it were spread over the
//! cores. A song with no group takes exactly the one loop it always did.

use super::*;

/// What one block's mix needs to know besides the strips.
pub(super) struct Pass<'a> {
    pub frames: usize,
    pub any_solo: bool,
    pub has_groups: bool,
    pub key_listen: Option<usize>,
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
}

/// Every track into `master` (or its group, or the playground player
/// playing it), then every group into `master`.
pub(super) fn mix_tracks(
    tracks: &mut [AudioTrack],
    buses: &mut [BusStrip; MAX_RETURNS],
    workers: &Workers,
    (master_l, master_r): (&mut [f32], &mut [f32]),
    playground: &mut playground::Playground,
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
            mix_strip(&mut tracks[index], (volume, sends), sum, buses, pass);
            continue;
        }
        match tracks[index].group_at {
            Some(group) => {
                let (track, group) = groups::with_group(tracks, index, group);
                let sum = (&mut group.buf_l[..frames], &mut group.buf_r[..frames]);
                mix_strip(track, (volume, 1.0), sum, buses, pass);
            }
            None => {
                let sum = (&mut *master_l, &mut *master_r);
                mix_strip(&mut tracks[index], (volume, 1.0), sum, buses, pass);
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
            mix_strip(&mut tracks[index], (volume, 1.0), (&mut *master_l, &mut *master_r), buses, pass);
        }
    }
}

/// One strip through its fader, pan and meter into `sum` — the master, or
/// the group the track plays into — and out of its sends into the buses.
///
/// Mute and solo are applied here, at the fader (`volume` is already
/// nothing when either silences the strip), which is what makes them kill
/// the sends as well: everything downstream reads the post-fader signal.
/// `send_scale` multiplies the sends on top — one for every strip but a
/// track a playground player holds (see `Playground::track_sum`); times
/// one is the very same samples.
fn mix_strip(
    track: &mut AudioTrack,
    (volume, send_scale): (f32, f32),
    sum: (&mut [f32], &mut [f32]),
    buses: &mut [BusStrip; MAX_RETURNS],
    pass: &Pass,
) {
    let Pass { frames, live_input, vu_release, .. } = *pass;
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
    // user muted.
    if volume == 0.0 {
        track.handle.vu.publish(0.0, 0.0, vu_release);
        // The strip was silent, so a ramp after a jump starts from silence,
        // not from the gains it had before it was muted.
        track.lfos.ended(lfo::StripGains { left: 0.0, right: 0.0, send: [0.0; MAX_RETURNS] });
        return;
    }

    // The fader, the pan and the sends as gains, at the ends of each piece
    // of the block and ramped between them. A strip nothing moves is one
    // piece with the same gains at both ends, and a ramp of no height
    // multiplies out to exactly the gain it always had; one an LFO moves is
    // ramped on the LFO's step grid (see [`lfo`]).
    let lfos = &track.lfos;
    let settings = (volume, track.pan, track.send);
    let gains_at = |at: usize| lfos.strip_gains(settings, at, frames);
    let piece = if lfos.ramps_strip() { lfo::LFO_STEP } else { frames };
    let mut from = lfos.ramp_from(gains_at(0));
    let mut peak_l = 0.0f32;
    let mut peak_r = 0.0f32;
    for (at, end) in lfo::pieces(frames, piece) {
        let to = gains_at(end);
        // One multiply per sample for the ramp's place, not a divide per
        // gain: every strip runs this, and most have nothing moving them.
        let per_frame = 1.0 / (end - at) as f32;
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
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

        // ── Sends ──
        //
        // Post-fader and post-pan, so a track that is muted, soloed out or
        // faded down goes quiet in the reverb too. In slot order, which is
        // the order A and B were always summed in. Every slot is looked at
        // — eight comparisons a piece, bounded by `MAX_RETURNS` — and only
        // an open send does any work per sample.
        for (slot, bus) in buses.iter_mut().enumerate() {
            let (a, b) = (from.send[slot] * send_scale, to.send[slot] * send_scale);
            if a <= 0.0 && b <= 0.0 {
                continue;
            }
            bus.fed = true;
            bus.dirty = true;
            for i in at..end {
                let level = lerp(a, b, (i - at) as f32 * per_frame);
                bus.buf_l[i] += work_l[i] * level;
                bus.buf_r[i] += work_r[i] * level;
            }
        }
        from = to;
    }
    if frames > 0 {
        track.lfos.ended(from);
    }

    // The channel meter reads here — after the inserts, the fader and the
    // pan — so that pulling the fader down moves it. It used to read the
    // instrument's raw output, which meant the meter showed what the track
    // *would* have been.
    track.handle.vu.publish(peak_l, peak_r, vu_release);
}

