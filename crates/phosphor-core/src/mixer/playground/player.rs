//! One player: what it plays now, what it is letting go of, and what is
//! waiting for its quantum — and its block of sound.
//!
//! A block holds at most one change: a launch or a stop landing, or a
//! loop played once reaching its end. The sound it replaces fades out
//! over a few milliseconds from that frame; a track's held notes are
//! released on it.

use phosphor_plugin::MidiEvent;

use crate::clip::MidiClip;

use super::super::sounding::Sounding;
use super::clock::{Mark, Now};
use super::fx::PlayerFx;
use super::{LoopAudio, Sound, Source};

/// A sound playing, and where on the playground's clock its loop began.
struct Playing {
    source: Source,
    start: Mark,
    /// Frames of fade-in still owed: a loop cut in part-way round (a
    /// preview, phase-aligned, or a render swapped in) fades in; one that
    /// starts on its own first frame plays its downbeat whole.
    fade_in: f64,
    /// The notes a track's clip has sounding — this sound's own, so that
    /// letting it go releases exactly those, whatever comes after it.
    /// The same book the arrangement's clips keep — see `sounding`.
    held: Sounding,
}

impl Playing {
    fn new(source: Source, start: Mark, fade_in: f64) -> Self {
        Self { source, start, fade_in, held: Sounding::default() }
    }

    fn track(&self) -> Option<usize> {
        match self.source.sound {
            Sound::Track { track_id, .. } => Some(track_id),
            Sound::Audio(_) => None,
        }
    }

    fn plays_track(&self, track_id: usize) -> bool {
        self.track() == Some(track_id)
    }

    /// Ticks into the loop at `t` ticks since it started: round and round,
    /// or straight on for a loop played once.
    fn phase(&self, t: f64) -> f64 {
        let length = self.source.loop_ticks.max(1) as f64;
        if self.source.once { t } else { t.rem_euclid(length) }
    }
}

/// A sound being let go of: played whole until `until`, then faded over
/// `fade` frames, `faded` of which are done.
struct Old {
    playing: Playing,
    until: usize,
    fade: f64,
    faded: f64,
}

pub(super) struct Player {
    now: Option<Playing>,
    old: Option<Old>,
    /// A launch (`Some`) or a stop (`None`) waiting for its quantum.
    waiting: Option<Option<Source>>,
    /// Where in this block `now` began, when it began in it.
    switch_at: Option<usize>,
    pub(super) cued: bool,
    pub(super) buf_l: Vec<f32>,
    pub(super) buf_r: Vec<f32>,
    /// Whether the buffers hold this block's sound.
    sounded: bool,
    /// This block's length.
    frames: usize,
    /// The fade a cut gets, in frames.
    fade: f64,
    /// The circles' chains this player plays through. See [`super::fx`].
    pub(super) fx: PlayerFx,
}

impl Player {
    pub(super) fn new(max_frames: usize, fade: f64, fx: PlayerFx) -> Self {
        Self {
            now: None,
            old: None,
            waiting: None,
            switch_at: None,
            cued: false,
            buf_l: vec![0.0; max_frames],
            buf_r: vec![0.0; max_frames],
            sounded: false,
            frames: 0,
            fade,
            fx,
        }
    }

    /// Whether this player is sounding — playing, letting go, or its
    /// chain's tail ringing on silence.
    pub(super) fn busy(&self) -> bool {
        self.active() || self.fx.rings()
    }

    /// This block through the circle's chain, when it sounds at all. See
    /// [`PlayerFx::run`].
    pub(super) fn run_fx(&mut self, frames: usize, ctx: &crate::fx::FxContext, tap: &mut Option<Box<crate::fx::tap::FxTap>>) {
        if !self.sounded {
            return;
        }
        let switch = self.switch_at.map(|k| (k, self.now.as_ref().map(|p| p.source.slot)));
        let sounding = self.active();
        self.fx.run((&mut self.buf_l[..frames], &mut self.buf_r[..frames]), switch, (sounding, tap), ctx);
    }

    pub(super) fn active(&self) -> bool {
        self.now.is_some() || self.old.is_some()
    }

    /// Whether something is playing on, not only fading out.
    pub(super) fn playing(&self) -> bool {
        self.now.is_some()
    }

    pub(super) fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Where on the clock the loop playing started — its tick zero.
    pub(super) fn started(&self) -> Option<Mark> {
        self.now.as_ref().map(|p| p.start)
    }

    pub(super) fn sounded(&self) -> bool {
        self.sounded
    }

    /// The track this player has, or is about to have — what another
    /// player must not take as well.
    pub(super) fn claims_track(&self, track_id: usize) -> bool {
        let waiting = self.waiting.as_ref().and_then(Option::as_ref);
        self.plays_track(track_id) || waiting.is_some_and(|s| matches!(s.sound, Sound::Track { track_id: id, .. } if id == track_id))
    }

    /// A launch, or a stop — which with nothing playing cancels a launch
    /// still waiting, the way a stop button does.
    pub(super) fn queue(&mut self, source: Option<Source>) {
        self.fx.queued(source.as_ref().map(|s| s.slot));
        self.waiting = if source.is_none() && self.now.is_none() { None } else { Some(source) };
    }

    /// A slot's sound changed under it. A loop playing carries on in
    /// phase on the new sound, the old one faded out under it over the
    /// cut's few milliseconds so the swap does not click; a track's clip
    /// that moved in its list is followed to where it is now.
    pub(super) fn refresh(&mut self, slot: u16, sound: &Sound) {
        let same_kind = |a: &Sound| match (a, sound) {
            (Sound::Audio(_), Sound::Audio(_)) => true,
            (Sound::Track { track_id: x, .. }, Sound::Track { track_id: y, .. }) => x == y,
            _ => false,
        };
        if let Some(now) = self.now.as_mut().filter(|p| p.source.slot == slot && same_kind(&p.source.sound)) {
            // What it played is let go of as a stop lets go: audio faded,
            // a clip's held notes released — the new sound's book is its own.
            if self.old.is_none() {
                let before = Playing { source: now.source.clone(), start: now.start, fade_in: 0.0, held: std::mem::take(&mut now.held) };
                self.old = Some(Old { playing: before, until: 0, fade: self.fade, faded: 0.0 });
                if matches!(sound, Sound::Audio(_)) {
                    now.fade_in = self.fade;
                }
            }
            now.source.sound = sound.clone();
        }
        if let Some(source) = self.waiting.as_mut().and_then(Option::as_mut).filter(|s| s.slot == slot && same_kind(&s.sound)) {
            source.sound = sound.clone();
        }
    }

    /// The loop playing pushed `ticks` ahead of where it is (behind, when
    /// negative): its start moved back by as much. Audio jumps, so what it
    /// played is faded out under it as a refresh fades; a clip's notes
    /// carry on from the new place.
    pub(super) fn nudge(&mut self, ticks: f64, clock: Now) {
        let Some(now) = self.now.as_mut() else { return };
        // Crossfaded from where it reads now, at the gain it has reached:
        // one still fading in fades out from there. A loop it took over
        // from, still in its few milliseconds of fading out, is left to
        // finish rather than cut, and the nudged read rides the fade-in
        // already running.
        let fading_another = self.old.as_ref().is_some_and(|o| o.playing.source.slot != now.source.slot);
        if matches!(now.source.sound, Sound::Audio(_)) && !fading_another {
            let before = Playing { source: now.source.clone(), start: now.start, fade_in: 0.0, held: Sounding::default() };
            self.old = Some(Old { playing: before, until: 0, fade: self.fade, faded: now.fade_in });
            now.fade_in = self.fade;
        }
        // Held back past its first tick, a loop reads its last time round
        // there (see `read`): its start, what the clock and a placed launch
        // count from, moves by the nudge and no more.
        now.start = now.start.shifted(-ticks, clock.rate);
    }

    /// Off at once, with the fade.
    pub(super) fn stop_now(&mut self) {
        self.waiting = None;
        self.fx.unwait();
        if let Some(playing) = self.now.take() {
            self.old = Some(Old { playing, until: 0, fade: self.fade, faded: 0.0 });
        }
    }

    /// A panic: nothing playing, nothing waiting, nothing owed. The
    /// instruments are reset beside it, so no note is left hanging.
    pub(super) fn reset(&mut self) {
        self.now = None;
        self.old = None;
        self.waiting = None;
        self.switch_at = None;
        self.sounded = false;
        self.fx.reset();
    }

    /// Settle this block: a waiting change — its loop starting from
    /// `start`, `frames_to` frames from now — or a loop played once ending;
    /// then clear the buffers if anything plays.
    pub(super) fn begin(&mut self, (start, frames_to): (Mark, u64), now: Now, frames: usize) {
        let fade = self.fade;
        let per_frame = now.per_frame();
        self.frames = frames;
        self.switch_at = None;
        // A driver past its own stated maximum, as for every buffer in the
        // mixer: one allocation is a glitch, the alternative a panic.
        if self.buf_l.len() < frames {
            self.buf_l.resize(frames, 0.0);
            self.buf_r.resize(frames, 0.0);
        }
        if let Some(waiting) = self.waiting.take() {
            if frames_to < frames as u64 {
                let k = frames_to as usize;
                if let Some(playing) = self.now.take() {
                    self.old = Some(Old { playing, until: k, fade, faded: 0.0 });
                }
                self.now = waiting.map(|source| {
                    // Started part-way round — a preview, phase-aligned —
                    // it is cut in, so it fades in.
                    let first = now.since(start) + k as f64 * per_frame;
                    Playing::new(source, start, if first >= per_frame { fade } else { 0.0 })
                });
                self.switch_at = Some(k);
            } else {
                self.waiting = Some(waiting);
            }
        }
        if self.switch_at.is_none() {
            if let Some(left) = self.now.as_ref().filter(|p| p.source.once).map(|p| p.source.loop_ticks as f64 - now.since(p.start)) {
                let e = (left / per_frame.max(f64::MIN_POSITIVE)).ceil().max(0.0);
                if e < frames as f64 {
                    // Its own end, where the recording ends: nothing is cut.
                    let playing = self.now.take().expect("filtered on it");
                    self.old = Some(Old { playing, until: e as usize, fade: 0.0, faded: 0.0 });
                }
            }
        }
        self.sounded = self.busy();
        if self.sounded {
            self.buf_l[..frames].fill(0.0);
            self.buf_r[..frames].fill(0.0);
        }
    }

    pub(super) fn plays_track(&self, track_id: usize) -> bool {
        self.now.as_ref().is_some_and(|p| p.plays_track(track_id))
    }

    pub(super) fn sums_track(&self, track_id: usize) -> bool {
        self.plays_track(track_id) || self.old.as_ref().is_some_and(|o| o.playing.plays_track(track_id))
    }

    pub(super) fn buffers(&mut self, frames: usize) -> (&mut [f32], &mut [f32]) {
        (&mut self.buf_l[..frames], &mut self.buf_r[..frames])
    }

    /// The audio loops this player is playing or letting go of, into its
    /// buffers. Constant work a frame: one cubic read.
    pub(super) fn render_audio(&mut self, frames: usize, clock: Now) {
        if !self.sounded {
            return;
        }
        let per_frame = clock.per_frame();
        if let Some(old) = &self.old {
            if let Sound::Audio(audio) = &old.playing.source.sound {
                let t0 = clock.since(old.playing.start);
                for i in 0..frames {
                    let gain = if i < old.until {
                        1.0
                    } else {
                        let into = old.faded + (i - old.until) as f64;
                        if into >= old.fade {
                            break;
                        }
                        1.0 - into / old.fade
                    };
                    let t = t0 + i as f64 * per_frame;
                    add(&mut self.buf_l, &mut self.buf_r, i, read(audio, &old.playing, t), gain as f32);
                }
            }
        }
        let from = self.switch_at.unwrap_or(0);
        let total = self.fade;
        let Some(now) = self.now.as_mut() else { return };
        let Sound::Audio(audio) = &now.source.sound else { return };
        // How far into its fade-in the sound already is at `from`: a fade
        // carries across blocks rather than starting again in each.
        let done = total - now.fade_in;
        let t0 = clock.since(now.start);
        for i in from..frames {
            let t = t0 + i as f64 * per_frame;
            let gain = if now.fade_in > 0.0 { ((done + (i - from) as f64) / total).min(1.0) } else { 1.0 };
            add(&mut self.buf_l, &mut self.buf_r, i, read(audio, now, t), gain as f32);
        }
        now.fade_in = (now.fade_in - (frames - from) as f64).max(0.0);
    }

    /// Pass one for `track_id`: the clip events this player plays on it
    /// this block, and the releases of what it lets go of.
    pub(super) fn track_events(&mut self, track_id: usize, clips: &[MidiClip], events: &mut Vec<MidiEvent>, clock: Now) {
        let frames = self.frames;
        if let Some(old) = self.old.as_mut().filter(|o| o.playing.plays_track(track_id)) {
            let until = old.until;
            if let Some(clip) = clip_of(&old.playing, clips) {
                emit(&mut old.playing, clip, (0, until), clock, events);
            }
            old.playing.held.release_all_at(until.min(frames.saturating_sub(1)) as u32, events);
        }
        if let Some(now) = self.now.as_mut().filter(|p| p.plays_track(track_id)) {
            if let Some(clip) = clip_of(now, clips) {
                let from = self.switch_at.unwrap_or(0);
                emit(now, clip, (from, frames), clock, events);
            }
        }
    }

    /// The block is done: the fade moves on, and what has finished goes —
    /// a track's sound once its notes were released, this block.
    pub(super) fn end_block(&mut self) {
        self.sounded = false;
        self.switch_at = None;
        if let Some(old) = self.old.as_mut() {
            let track = old.playing.track().is_some();
            old.faded += self.frames.saturating_sub(old.until) as f64;
            old.until = 0;
            if track || old.faded >= old.fade {
                self.old = None;
            }
        }
    }

    /// What the screen is told: the slot playing, the change waiting, and
    /// where the loop is.
    pub(super) fn view(&self, clock: Now) -> super::PlayerView {
        let ticks = self.now.as_ref().map_or(0.0, |p| clock.since(p.start));
        let phase = self.now.as_ref().map_or(0.0, |p| {
            let length = p.source.loop_ticks.max(1) as f64;
            (p.phase(ticks) / length).clamp(0.0, 1.0) as f32
        });
        super::PlayerView {
            slot: self.now.as_ref().map(|p| p.source.slot),
            queued: self.waiting.as_ref().map(|w| w.as_ref().map(|s| s.slot)),
            phase,
            ticks: ticks.max(0.0) as f32,
        }
    }
}

/// The loop's sound `t` ticks after it started: its phase mapped onto its
/// length in the buffer — tick-locked; a loop read before its start, as a
/// nudge behind it does, reads its time round before — or silence before
/// the start or past the end of a loop played once, or off the end of a
/// buffer shorter than the loop says.
fn read(audio: &LoopAudio, playing: &Playing, t: f64) -> (f32, f32) {
    let length = playing.source.loop_ticks.max(1) as f64;
    let phase = playing.phase(t);
    if (t < 0.0 && playing.source.once) || phase >= length {
        return (0.0, 0.0);
    }
    let total = audio.pcm.frames() as f64;
    let mut at = audio.start + phase / length * audio.frames;
    // A loop that starts past the recording's first frame — its downbeat
    // later than its start — runs off the end before its time round is
    // up: the rest is read from the recording's own start, so it goes
    // round without a gap. Played once, it is silence.
    if at >= total && !playing.source.once {
        at -= total;
    }
    if at >= total {
        return (0.0, 0.0);
    }
    audio.pcm.read_cubic(at, 0.0, total)
}

fn add(buf_l: &mut [f32], buf_r: &mut [f32], i: usize, (l, r): (f32, f32), gain: f32) {
    buf_l[i] += l * gain;
    buf_r[i] += r * gain;
}

fn clip_of<'a>(playing: &Playing, clips: &'a [MidiClip]) -> Option<&'a MidiClip> {
    match playing.source.sound {
        Sound::Track { clip_index, .. } => clips.get(clip_index),
        Sound::Audio(_) => None,
    }
}

/// The clip's events falling in frames `from..to` of the block, round its
/// loop, into `events` at their frames — never past the list's capacity —
/// noted in the sound's own book of held notes. A note-off at or past the
/// loop's end is played on its end, so a note the clip's end cuts is
/// released before the next time round starts.
///
/// A walk of the clip's events a block, a time round — the same linear
/// walk the arrangement's clip playback makes. Every note plays: a note's
/// chance is thrown per pass of the song's loop, which a playground loop
/// is not.
fn emit(playing: &mut Playing, clip: &MidiClip, (from, to): (usize, usize), clock: Now, events: &mut Vec<MidiEvent>) {
    let per_frame = clock.per_frame();
    if to <= from || per_frame <= 0.0 {
        return;
    }
    let length = playing.source.loop_ticks.max(1);
    let t0 = clock.since(playing.start);
    let ta = t0 + from as f64 * per_frame;
    let tb = t0 + to as f64 * per_frame;
    let len = length as f64;
    let (first, last) = if playing.source.once { (0, 0) } else { ((ta / len).floor() as i64, (tb / len).floor() as i64) };
    // A loop nudged behind its start is in its time round before, -1.
    for round in first..=last {
        for event in &clip.events {
            let off = event.status & 0xF0 == 0x80 || (event.status & 0xF0 == 0x90 && event.data2 == 0);
            let tick = match event.tick {
                t if t < length => t,
                _ if off => length,
                _ => continue,
            };
            let at = (round * length + tick) as f64;
            if at < ta || at >= tb {
                continue;
            }
            if events.len() >= events.capacity() {
                return;
            }
            let offset = (from + ((at - ta) / per_frame).ceil() as usize).min(to - 1);
            playing.held.note(event.status, event.data1, event.data2);
            events.push(MidiEvent { sample_offset: offset as u32, status: event.status, data1: event.data1, data2: event.data2 });
        }
    }
}
