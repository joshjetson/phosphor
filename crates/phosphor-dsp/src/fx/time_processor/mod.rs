//! Time Processor 1: a stereo analogue time processor — two bucket-brigade
//! delay lines of 0.5 to 50 ms, a modulator, a compander, and feedback —
//! inspired by a classic 1970s studio unit.

mod compander;
mod filters;
mod line;
#[cfg(test)]
mod tests;
