//! The delay line a strip is held back by, for the delay compensation
//! (`compensation`): a ring of the strip's recent sound, read some frames
//! back, that changes how late it is without a gap — crossing from the old
//! read to the new, after a wait when it is asked for one, by the same rule
//! an effect's change of mode keeps.

/// How long a line takes to cross from one delay to another. The pitch
/// shifter crosses between its modes in the same time, so a track moving
/// through one and the tracks held back for it move as one.
pub const RETIME_SECONDS: f64 = 0.020;

/// A stereo delay that can change how late it is without a gap: a ring of
/// the strip's recent sound, read some frames back.
pub struct DelayLine {
    left: Vec<f32>,
    right: Vec<f32>,
    /// The next frame written.
    at: usize,
    /// The delay heard, or being crossed to.
    delay: usize,
    /// The delay being crossed from, and how far over, 0 to 1 (1: there).
    from: usize,
    crossed: f64,
    /// How far a crossing goes a frame.
    step: f64,
    /// A delay asked for while a crossing is under way, begun once it lands.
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
            at: 0,
            delay: frames,
            from: frames,
            crossed: 1.0,
            step: 1.0,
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

    /// Move to `frames` of delay, crossing over `step` a frame, `wait`
    /// frames from the next block on — or, while a change is under way,
    /// once it lands.
    pub(super) fn retime(&mut self, frames: usize, step: f64, wait: usize) {
        self.next = frames.min(self.room());
        self.step = step;
        self.wait = wait;
    }

    /// Take up where `old` left off: its past, and where its delay and any
    /// change under way stand, then move to this line's own delay. Frames
    /// copied: as many as `old` keeps — `compensation::grow` spreads the
    /// lines that need it over blocks.
    pub(super) fn take_over(&mut self, old: &Self) {
        let frames = self.next;
        let (size, old_size) = (self.left.len(), old.left.len());
        for back in 1..=size.min(old_size) {
            let (to, from) = (size - back, if old.at >= back { old.at - back } else { old.at + old_size - back });
            self.left[to] = old.left[from];
            self.right[to] = old.right[from];
        }
        self.at = 0;
        let room = self.room();
        (self.delay, self.from, self.crossed, self.waiting) = (old.delay.min(room), old.from.min(room), old.crossed, old.waiting);
        self.retime(frames, old.step, old.wait);
    }

    /// At the top of a block, a delay asked for begins once any change
    /// under way has landed: it waits what it was asked to wait, then
    /// crosses to whatever delay is asked for by then — the rule an
    /// effect's change of mode keeps, so the two move together.
    fn begin(&mut self) {
        if self.crossed < 1.0 {
            return;
        }
        if self.waiting.is_none() {
            if self.next == self.delay {
                return;
            }
            self.waiting = Some(self.wait);
        }
        if self.waiting == Some(0) {
            self.waiting = None;
            if self.next != self.delay {
                (self.from, self.delay, self.crossed) = (self.delay, self.next, 0.0);
            }
        }
    }

    /// At the end of a block of `frames`, the wait that much shorter.
    fn waited(&mut self, frames: usize) {
        if let Some(left) = &mut self.waiting {
            *left = left.saturating_sub(frames);
        }
    }

    /// Where the frame `back` frames before the one just written sits.
    #[inline]
    fn behind(&self, back: usize) -> usize {
        if self.at >= back { self.at - back } else { self.at + self.left.len() - back }
    }

    /// Write one frame and move the crossing on: the read now, and the one
    /// crossed from with how far over, while crossing.
    #[inline]
    fn write(&mut self, l: f32, r: f32) -> (usize, Option<(usize, f32)>) {
        self.left[self.at] = l;
        self.right[self.at] = r;
        let now = self.behind(self.delay);
        let crossing = (self.crossed < 1.0).then(|| {
            self.crossed = (self.crossed + self.step).min(1.0);
            (self.behind(self.from), self.crossed as f32)
        });
        self.at += 1;
        if self.at == self.left.len() {
            self.at = 0;
        }
        (now, crossing)
    }

    /// Delay a block in place: each sample out is the one that went in
    /// [`DelayLine::frames`] samples ago, or a linear crossing from the old
    /// delay to it.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.begin();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (now, crossing) = self.write(*l, *r);
            (*l, *r) = (self.left[now], self.right[now]);
            // Plain arithmetic rather than `mul_add`, which is a library
            // call on processors without a fused multiply-add.
            if let Some((then, f)) = crossing {
                *l = self.left[then] + f * (*l - self.left[then]);
                *r = self.right[then] + f * (*r - self.right[then]);
            }
        }
        self.waited(left.len());
    }

    /// Take a block in without giving one out: what a strip heard ahead of
    /// the compensation still goes through its line, so the line holds the
    /// strip's own recent sound — not what it held when it was last used —
    /// the moment the strip is held back again.
    pub fn feed(&mut self, left: &[f32], right: &[f32]) {
        self.begin();
        for (&l, &r) in left.iter().zip(right) {
            self.write(l, r);
        }
        self.waited(left.len());
    }
}
