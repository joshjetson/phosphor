//! The delay line a strip is held back by, for the delay compensation
//! (`compensation`): a ring of the strip's recent sound, read some frames
//! back, that changes how late it is without a gap — crossing from the old
//! read to the new, after a wait when it is asked for one, frame by frame
//! by the same rule an effect's change of mode keeps.

/// How long a line takes to cross from one delay to another. The pitch
/// shifter crosses between its modes in the same time, so a track moving
/// through one and the tracks held back for it move as one.
pub const RETIME_SECONDS: f64 = 0.020;

/// A stereo delay that can change how late it is without a gap: a ring of
/// the strip's recent sound, read some frames back.
pub struct DelayLine {
    left: Vec<f32>,
    right: Vec<f32>,
    /// Frames written since the line was made, and where the next goes:
    /// frame `t` sits at `t` modulo the ring's length.
    written: u64,
    at: usize,
    /// Frames written since the last silence, as far as the ring holds:
    /// anything older reads as silence.
    since: usize,
    /// The delay heard, or being crossed to.
    delay: usize,
    /// The delay being crossed from, and how far over, 0 to 1 (1: there).
    from: usize,
    crossed: f64,
    /// How far a crossing goes a frame.
    step: f64,
    /// The delay asked for — and as far as the ring reaches, the one to
    /// move to next.
    asked: usize,
    next: usize,
    /// Frames the change to `next` waits before it crosses, and while it
    /// waits, how many are left.
    wait: usize,
    waiting: Option<usize>,
}

impl DelayLine {
    /// A line delaying by `frames`, keeping no more of the past than that:
    /// the plain delay the tests' late inserts are.
    #[cfg(test)]
    pub(super) fn new(frames: usize) -> Self {
        Self::keeping(frames, frames)
    }

    /// A line delaying by `frames` (none at all is a line that only keeps)
    /// that keeps `room` frames of its strip's past, enough to move to any
    /// delay up to that.
    pub(super) fn keeping(frames: usize, room: usize) -> Self {
        let size = room.max(frames) + 1;
        Self {
            left: vec![0.0; size],
            right: vec![0.0; size],
            written: 0,
            at: 0,
            since: 0,
            delay: frames,
            from: frames,
            crossed: 1.0,
            step: 1.0,
            asked: frames,
            next: frames,
            wait: 0,
            waiting: None,
        }
    }

    /// How many frames it delays by, or is on its way to.
    #[must_use]
    pub fn frames(&self) -> usize {
        self.next
    }

    /// The longest delay it can move to.
    pub(super) fn room(&self) -> usize {
        self.left.len() - 1
    }

    /// Frames written since the line was made.
    pub(super) fn written(&self) -> u64 {
        self.written
    }

    /// Whether what comes out is anything but what goes in, now or soon:
    /// held back, crossing, or about to.
    pub(super) fn holds_back(&self) -> bool {
        self.delay > 0 || self.crossed < 1.0 || self.next != self.delay || self.waiting.is_some()
    }

    /// Move to `frames` of delay, crossing over `step` a frame, `wait`
    /// frames on — or, while a change is under way, once it lands. Asked
    /// twice before a change has begun (two effects moved at once), it
    /// waits the longer.
    pub(super) fn retime(&mut self, frames: usize, step: f64, wait: usize) {
        let pending = self.waiting.is_none() && self.next != self.delay;
        self.wait = if pending { self.wait.max(wait) } else { wait };
        self.asked = frames;
        self.next = frames.min(self.room());
        self.step = step;
    }

    /// Everything kept goes silent, as a panic cuts every tail: a change
    /// under way carries on, so the line stays in step with the effects
    /// that moved it.
    pub(super) fn silence(&mut self) {
        self.since = 0;
    }

    /// Copy `old`'s frames `from` up to `to` — absolute frame counts, all
    /// still kept by `old` — to the same frames here.
    pub(super) fn copy_past(&mut self, old: &Self, from: u64, to: u64) {
        let (size, old_size) = (self.left.len() as u64, old.left.len() as u64);
        for t in from..to {
            let (here, there) = ((t % size) as usize, (t % old_size) as usize);
            self.left[here] = old.left[there];
            self.right[here] = old.right[there];
        }
    }

    /// Take up where `old` left off, its past from `from` on already
    /// copied: where it is written to, and where its delay and any change
    /// under way stand, then on to the delay it was last asked for.
    pub(super) fn finish_take_over(&mut self, old: &Self, from: u64) {
        let size = self.left.len();
        self.written = old.written;
        self.at = (old.written % size as u64) as usize;
        let valid_from = from.max(old.written - old.since as u64);
        self.since = ((old.written - valid_from) as usize).min(size);
        let room = self.room();
        (self.delay, self.from, self.crossed, self.waiting) = (old.delay.min(room), old.from.min(room), old.crossed, old.waiting);
        (self.step, self.wait, self.asked) = (old.step, old.wait, old.asked);
        self.next = old.asked.min(room);
    }

    /// Take over from `old` whole, in one go: every frame it keeps — what a
    /// layer's feed line bigger than the one it replaces does, the few of
    /// them not worth a slice at a time (see `compensation::apply`).
    pub(super) fn take_over(&mut self, old: &Self) {
        let from = old.written.saturating_sub(old.left.len().min(self.left.len()) as u64);
        self.copy_past(old, from, old.written);
        self.finish_take_over(old, from);
    }

    /// Before each frame: a delay asked for begins once any change under
    /// way has landed, waits what it was asked to wait, then crosses to
    /// whatever delay is asked for by then — frame for frame the rule an
    /// effect's change of mode keeps, so the two move together whatever
    /// steps either is run in.
    #[inline]
    fn tick(&mut self) {
        if self.crossed < 1.0 || (self.waiting.is_none() && self.next == self.delay) {
            return;
        }
        let left = *self.waiting.get_or_insert_with(|| std::mem::take(&mut self.wait));
        if left > 0 {
            self.waiting = Some(left - 1);
            return;
        }
        self.waiting = None;
        if self.next != self.delay {
            (self.from, self.delay, self.crossed) = (self.delay, self.next, 0.0);
        }
    }

    /// Where the frame `back` frames before the one just written sits, and
    /// whether it is still sound rather than before a silence.
    #[inline]
    fn behind(&self, back: usize) -> Option<usize> {
        (back < self.since).then(|| if self.at >= back { self.at - back } else { self.at + self.left.len() - back })
    }

    /// One frame in, and one out.
    #[inline]
    fn write(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.tick();
        self.left[self.at] = l;
        self.right[self.at] = r;
        self.since = (self.since + 1).min(self.left.len());
        let read = |line: &Self, back| line.behind(back).map_or((0.0, 0.0), |i| (line.left[i], line.right[i]));
        let mut out = read(self, self.delay);
        if self.crossed < 1.0 {
            self.crossed = (self.crossed + self.step).min(1.0);
            let f = self.crossed as f32;
            let then = read(self, self.from);
            // Plain arithmetic rather than `mul_add`, which is a library
            // call on processors without a fused multiply-add.
            out = (then.0 + f * (out.0 - then.0), then.1 + f * (out.1 - then.1));
        }
        self.at += 1;
        if self.at == self.left.len() {
            self.at = 0;
        }
        self.written += 1;
        out
    }

    /// Delay a block in place: each sample out is the one that went in
    /// [`DelayLine::frames`] samples ago, or a linear crossing from the old
    /// delay to it.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.write(*l, *r);
        }
    }

    /// Take a block in without giving one out: what a strip heard ahead of
    /// the compensation still goes through its line, so the line holds the
    /// strip's own recent sound — not what it held when it was last used —
    /// the moment the strip is held back again.
    pub fn feed(&mut self, left: &[f32], right: &[f32]) {
        for (&l, &r) in left.iter().zip(right) {
            self.write(l, r);
        }
    }
}
