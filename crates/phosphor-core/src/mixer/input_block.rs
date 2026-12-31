//! The blocks of input the mixer is handed before each `process`: the
//! interface's, and the computer's own sound (see
//! [`crate::computer_audio`]). Each is filled by the engine from its ring
//! just before the block is rendered, is good for that block only, and a
//! block nobody filled has no input at all.

use crate::audio_input::{InputChoice, LEAST_WIDTH, MAX_INPUTS};

/// One source's block: its inputs interleaved, `width` to a frame.
#[derive(Debug)]
pub(super) struct InputBlock {
    data: Vec<f32>,
    /// How many frames this block has; none when nobody filled it.
    frames: usize,
    /// How many inputs a frame carries.
    width: usize,
}

impl InputBlock {
    /// Room for `max_frames` frames `widest` inputs wide — the most the
    /// source can carry, so no width set later allocates.
    pub(super) fn new(max_frames: usize, widest: usize) -> Self {
        Self { data: vec![0.0; max_frames * widest], frames: 0, width: LEAST_WIDTH }
    }

    /// Where the next block goes, `frames` long.
    pub(super) fn fill(&mut self, frames: usize) -> &mut [f32] {
        let len = frames * self.width;
        // A driver past its own stated maximum, as for every other buffer
        // in the mixer: one allocation is a glitch, the alternative is a
        // panic.
        if self.data.len() < len {
            self.data.resize(len, 0.0);
        }
        self.frames = frames;
        &mut self.data[..len]
    }

    pub(super) fn set_width(&mut self, width: usize) {
        self.width = width.clamp(LEAST_WIDTH, MAX_INPUTS);
    }

    /// This block's input, if it was filled for a block `frames` long;
    /// empty otherwise — no source, or a render.
    pub(super) fn this_block(&self, frames: usize) -> &[f32] {
        let len = if self.frames == frames { frames * self.width } else { 0 };
        &self.data[..len]
    }

    /// The block is rendered: nothing is filled for the next yet.
    pub(super) fn done(&mut self) {
        self.frames = 0;
    }

    /// A block `frames` long rendered in two parts, the first `lead`
    /// frames: the first part reads the head of what was filled. Answers
    /// whether anything was, for [`InputBlock::second_part`].
    pub(super) fn first_part(&mut self, frames: usize, lead: usize) -> bool {
        let filled = self.frames == frames;
        if filled {
            self.frames = lead;
        }
        filled
    }

    /// The second part reads the rest, moved to the front.
    pub(super) fn second_part(&mut self, frames: usize, lead: usize) {
        self.data.copy_within(lead * self.width..frames * self.width, 0);
        self.frames = frames - lead;
    }
}

/// Both sources' blocks, as a track reads them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inputs<'a> {
    pub interface: &'a [f32],
    pub computer: &'a [f32],
}

impl<'a> Inputs<'a> {
    /// What each source has for a block `frames` long.
    pub(super) fn of_block(interface: &'a InputBlock, computer: &'a InputBlock, frames: usize) -> Self {
        Self { interface: interface.this_block(frames), computer: computer.this_block(frames) }
    }

    /// The block `choice` reads from — constant time, whatever the choice.
    #[inline]
    pub(super) fn of(&self, choice: InputChoice) -> &'a [f32] {
        if choice.is_computer() {
            self.computer
        } else {
            self.interface
        }
    }
}
