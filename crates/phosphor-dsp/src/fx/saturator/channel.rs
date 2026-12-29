//! One channel's path: four times up, the curve, the crush, down again,
//! the coupling and the tone — and the dry side's twin of its timing.

use super::crush::{Crush, DELAY};
use super::shapes::{Adaa, Mode};
use crate::clock_kernel::Kernel;
use crate::dc_block::DcBlock;
use crate::filter::OnePole;
use crate::oversample::Fourfold;
use crate::sample_clock::Line;

/// What one frame of both channels runs on, worked once a frame.
pub(super) struct Frame {
    pub(super) drive: f64,
    pub(super) bias: f64,
    pub(super) mode: Mode,
    /// The mode a change is crossing from, and how far across, 0 to 1.
    pub(super) previous: Mode,
    pub(super) across: f64,
    /// The curve's output at rest, taken off so silence stays silence.
    pub(super) rest: f64,
    /// The crush clock's advance a sample, the word's levels a unit, and
    /// how far in the clock is.
    pub(super) step: f64,
    pub(super) steps: Option<f64>,
    pub(super) clock: f64,
    pub(super) kernel: &'static Kernel,
    pub(super) dc_pole: f64,
    /// The tone's one-pole split and the gains either side of it.
    pub(super) tilt_gain: f64,
    pub(super) low: f64,
    pub(super) high: f64,
}

/// One channel: the halfbands and the dry side's twins, the curve's last
/// input, the crush, and the output's coupling and tilt.
pub(super) struct Channel {
    fourfold: Fourfold,
    dry: Fourfold,
    adaa: Adaa,
    dry_last: f64,
    crush: Crush,
    dry_line: Line,
    coupling: DcBlock,
    tilt: OnePole,
}

impl Channel {
    pub(super) fn new() -> Self {
        Self {
            fourfold: Fourfold::new(),
            dry: Fourfold::new(),
            adaa: Adaa::default(),
            dry_last: 0.0,
            crush: Crush::new(),
            dry_line: Line::new(),
            coupling: DcBlock::new(),
            tilt: OnePole::default(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.fourfold.clear();
        self.adaa.clear();
        self.crush.clear();
        self.coupling.reset();
        self.tilt.reset();
        self.clear_dry();
    }

    /// The dry side silent: when it stops running, so it starts again from
    /// silence rather than a stale history.
    pub(super) fn clear_dry(&mut self) {
        self.dry.clear();
        self.dry_line.clear();
        self.dry_last = 0.0;
    }

    /// One sample of the wet, before any gain.
    #[inline]
    pub(super) fn wet(&mut self, x: f64, f: &Frame) -> f64 {
        let mut y = self.fourfold.upsample(x);
        for s in &mut y {
            let u = f.drive.mul_add(*s, f.bias);
            let mut shaped = self.adaa.average(f.mode, u);
            if f.across < 1.0 {
                let before = self.adaa.average(f.previous, u);
                shaped = (shaped - before).mul_add(f.across, before);
            }
            self.adaa.advance(u);
            *s = self.crush.tick(shaped - f.rest, f.step, f.steps, f.clock, f.kernel);
        }
        let wet = self.coupling.tick(self.fourfold.downsample(y), f.dc_pole);
        let below = self.tilt.low_trapezoid(wet, f.tilt_gain);
        f.low.mul_add(below, f.high * (wet - below))
    }

    /// One sample of the dry, given the wet's timing: the same halfbands,
    /// the curve's half-sample mean (a straight line's average) and the
    /// crush's delay.
    #[inline]
    pub(super) fn dry(&mut self, x: f64, kernel: &Kernel) -> f64 {
        let mut d = self.dry.upsample(x);
        for s in &mut d {
            let mean = 0.5 * (*s + self.dry_last);
            self.dry_last = *s;
            *s = self.dry_line.tick(mean, DELAY, kernel);
        }
        self.dry.downsample(d)
    }
}
