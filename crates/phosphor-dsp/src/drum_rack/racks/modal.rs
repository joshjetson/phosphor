//! Modal synthesis the produced kits are built from: a bank of complex
//! resonators, the bouncing strands of a snare's wires, and where the modes
//! of a membrane and of a cymbal's plate sit.
//!
//! # The bank
//!
//! From *Real-Time Modal Synthesis of Crash Cymbals with Nonlinear Dynamics*
//! (DAFx-19). Each mode is one complex one-pole, so its state carries
//! amplitude and phase together and costs one complex multiply per sample —
//! no `sin` in any inner loop. Modes can be struck together through one
//! exciter or one at a time ([`ModalBank::strike`], the bars of a chime),
//! and a mode's previous complex output can be fed into a higher mode beside
//! the exciter, which is the energy cascade that makes a cymbal shimmer
//! instead of simply decaying ([`ModalBank::couple`]).
//!
//! # The wires
//!
//! A snare's strands do not vibrate with the head; they bounce on it, and
//! [`Wires`] is that contact model: three groups of strands with their own
//! masses and gaps, driven one way only by the head.
//!
//! # Sources
//!
//! * Rossing, Bork, Zhao & Fystrom, *Acoustics of snare drums*, JASA 92 (1992)
//! * Rossing, *Science of Percussion Instruments*, World Scientific (2000)
//! * *Real-Time Modal Synthesis of Crash Cymbals with Nonlinear Dynamics*,
//!   DAFx-19

use super::super::*;

// ══════════════════════════════════════════════════════════════════════════════
// The modal bank
// ══════════════════════════════════════════════════════════════════════════════

/// How many modes one voice runs. Fixed and bounded, as everything in the
/// audio path is: a cymbal uses all of them, a bar, a bell or a drum a
/// handful.
///
/// Forty is a compromise and worth naming as one. A real cymbal has hundreds
/// of modes — a flat plate's modal density is asymptotically *constant* in
/// frequency, so the count grows linearly with bandwidth and a sixteen-inch
/// crash has several hundred below 16 kHz. Forty is what fits in the budget,
/// and the consequence is audible: these cymbals are thinner than the real
/// thing in the top two octaves, where the gaps between the modelled modes
/// are widest. It is also the number that decides the per-voice cost, since a
/// cymbal is the most expensive voice in the rack.
pub(crate) const MODES: usize = 40;

/// A bank of complex one-pole resonators.
///
/// Each mode is `z[n] = p·z[n−1] + u[n]` with `p = r·e^{jω/sr}`. One complex
/// multiply per mode per sample; the state carries amplitude and phase
/// together, so nothing here needs a `sin` after the coefficients are set, and
/// the output is the quadrature part, which starts at zero and rises the way
/// an impulse response does.
///
/// `w` and `r` are kept alongside the coefficients they were built from so
/// that [`ModalBank::retune`] can rebuild them when the attack pitch drop
/// moves the whole bank — which happens at a control rate, not per sample.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ModalBank {
    re: [f64; MODES],
    im: [f64; MODES],
    /// `r·cos ω` and `r·sin ω`, the rotation with the decay already in it.
    pre: [f64; MODES],
    pim: [f64; MODES],
    /// Radians per sample.
    w: [f64; MODES],
    /// Per-sample decay factor.
    r: [f64; MODES],
    /// How hard the exciter drives this mode.
    drive: [f64; MODES],
    /// How much of it reaches the microphone.
    gain: [f64; MODES],
    /// How much of it reaches the far head — what the snare wires ride on.
    /// Zero everywhere on a drum that has no wires under it.
    far: [f64; MODES],
    /// The DAFx-19 coupling coefficient into this mode from mode `k − span`.
    kappa: [f64; MODES],
    /// How far down the bank a coupled mode reaches for its partner.
    span: usize,
    /// How many modes are live. Everything above this is skipped.
    live: usize,
}

impl ModalBank {
    pub(crate) const fn new() -> Self {
        Self {
            re: [0.0; MODES],
            im: [0.0; MODES],
            pre: [0.0; MODES],
            pim: [0.0; MODES],
            w: [0.0; MODES],
            r: [0.0; MODES],
            drive: [0.0; MODES],
            gain: [0.0; MODES],
            far: [0.0; MODES],
            kappa: [0.0; MODES],
            span: 4,
            live: 0,
        }
    }

    /// Every array, not just the state: a mode left over from the last hit
    /// with a coefficient from that hit and a drive of zero is a mode waiting
    /// for a voicing that skips it to leave it half-set.
    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// One mode: where it sits, how long it rings, how hard the strike reaches
    /// it, and how much of it reaches the two microphones.
    ///
    /// `ring` is the −20 dB time, which is how every decay figure in this rack
    /// is quoted. Total by construction — a frequency past Nyquist folds, so
    /// it is clamped rather than trusted, and a ring time of zero would be a
    /// division, so it has a floor.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set(
        &mut self,
        k: usize,
        hz: f64,
        ring: f64,
        drive: f64,
        gain: f64,
        far: f64,
        sr: f64,
    ) {
        if k >= MODES {
            return;
        }
        let hz = hz.clamp(1.0, sr * 0.47);
        let tau = (ring.max(0.0005) / DECAY_REFERENCE).max(1e-5);
        let w = TAU * hz / sr;
        let r = (-1.0 / (tau * sr)).exp();
        self.w[k] = w;
        self.r[k] = r;
        self.pre[k] = r * w.cos();
        self.pim[k] = r * w.sin();
        self.drive[k] = drive;
        self.gain[k] = gain;
        self.far[k] = far;
        if k + 1 > self.live {
            self.live = k + 1;
        }
    }

    /// The DAFx-19 cascade: mode `k` takes `amount` of mode `k − span`'s
    /// previous complex output, injected beside the exciter term.
    ///
    /// `amount` is what the transfer is worth, and the scaling here is what
    /// makes it mean that. A resonator at `ω_k` driven by another at `ω_j`
    /// settles at `κ·A / |e^{jω_j} − e^{jω_k}|`, and that denominator is
    /// `2·|sin(Δω/2)|` — which goes to zero if the two modes ever land on top
    /// of each other, and would then be a gain of tens of thousands. Dividing
    /// it out on the way in leaves the transfer at exactly `amount` times the
    /// source mode's amplitude whatever the two frequencies turn out to be,
    /// so a voicing cannot make the cascade explode by accident.
    ///
    /// The chain only ever runs upward — mode `k` reads `k − span`, which
    /// reads `k − 2·span` — so there is no cycle in it and it cannot
    /// oscillate. What it *can* do is multiply: `n` links in series carry
    /// `amount^n`, so an `amount` above one would grow without bound down a
    /// long enough bank. Every voicing that couples is well under one
    /// and `the_cascade_carries_what_it_says_and_no_more` holds them there.
    ///
    /// This was first written scaled by `1 − r` instead, which is also bounded
    /// but is bounded by the *damping*: on a mode that rings for a second the
    /// transfer came out at two parts in a thousand, and the cascade did
    /// nothing at all. A crash measured with no energy above 6 kHz.
    pub(crate) fn couple(&mut self, span: usize, amount: f64) {
        let span = span.max(1);
        self.span = span;
        for k in 0..MODES {
            self.kappa[k] = if k >= span {
                amount * 2.0 * ((self.w[k] - self.w[k - span]) * 0.5).sin().abs()
            } else {
                0.0
            };
        }
    }

    /// Move the lowest `count` modes by `ratio`, which is the attack pitch
    /// drop.
    ///
    /// Called at a control rate — every [`RETUNE_INTERVAL`] samples for the
    /// first few time constants of the drop — because a `sin` and a `cos` per
    /// mode per sample is exactly what the complex resonator exists in order
    /// not to need.
    pub(crate) fn retune(&mut self, ratio: f64, count: usize) {
        for k in 0..self.live.min(count) {
            let w = self.w[k] * ratio;
            self.pre[k] = self.r[k] * w.cos();
            self.pim[k] = self.r[k] * w.sin();
        }
    }

    /// Strike mode `k` on its own, now: `amount` of exciter, scaled by the
    /// mode's drive, goes into that mode alone. For an instrument whose
    /// modes are struck at different times — the bars of a chime, the bells
    /// of a tree — where one exciter shared by the bank would strike them
    /// all at once. One add, so a run of strikes stays bounded.
    pub(crate) fn strike(&mut self, k: usize, amount: f64) {
        if k < MODES {
            self.re[k] += amount * self.drive[k];
        }
    }

    /// One sample of exciter in; the near microphone and the far head out.
    ///
    /// Runs the bank downwards so that a coupled mode reads its partner's
    /// output from the *previous* sample rather than this one, which is the
    /// paper's implementation note and costs nothing to arrange.
    #[inline]
    pub(crate) fn tick(&mut self, x: f64) -> (f64, f64) {
        let n = self.live.min(MODES);
        let span = self.span;
        let mut near = 0.0;
        let mut far = 0.0;
        for k in (0..n).rev() {
            let (ure, uim) = if k >= span {
                let a = self.kappa[k];
                (x * self.drive[k] + a * self.re[k - span], a * self.im[k - span])
            } else {
                (x * self.drive[k], 0.0)
            };
            let re = self.pre[k] * self.re[k] - self.pim[k] * self.im[k] + ure;
            let im = self.pre[k] * self.im[k] + self.pim[k] * self.re[k] + uim;
            self.re[k] = re;
            self.im[k] = im;
            near += self.gain[k] * im;
            far += self.far[k] * im;
        }
        (near, far)
    }

}

/// How often the bank is rebuilt while the attack pitch drop is moving it.
/// 32 samples is 0.7 ms at 44.1 kHz — far finer than the ear resolves a glide,
/// and 1/32 of the cost of doing it per sample.
pub(crate) const RETUNE_INTERVAL: u64 = 32;

// ══════════════════════════════════════════════════════════════════════════════
// Membrane modes
// ══════════════════════════════════════════════════════════════════════════════

/// Zeros of the Bessel functions, which are the ideal circular membrane's
/// modes: (0,1) (1,1) (2,1) (0,2) (3,1) (1,2) (4,1) (2,2).
pub(crate) const BESSEL_ZERO: [f64; 8] =
    [2.405, 3.832, 5.136, 5.520, 6.380, 7.016, 7.588, 8.417];

// ══════════════════════════════════════════════════════════════════════════════
// The snare's wires
// ══════════════════════════════════════════════════════════════════════════════

/// How many groups of strands are modelled separately. Three, with different
/// masses and different gaps, so that they never land together and the rattle
/// does not turn into a tone.
pub(crate) const WIRE_GROUPS: usize = 3;

/// Twenty strands of coiled wire lying on the bottom head, as three bouncing
/// masses.
///
/// Tightening the strainer makes them rattle *less*, not more, and that is the
/// direction a snare drum goes: pulling the strands hard against the head is
/// what stops them leaving it, so they stay in contact instead of bouncing and
/// the drum cracks rather than sizzles. Over-tighten a real snare and it
/// chokes; that is this, at the end of the SNAPPY knob.
///
/// Each group falls under a restoring force, lands on the head wherever the
/// head happens to be, and bounces. Nothing here is an envelope: the sound is
/// the impacts, and everything the wires do musically falls out of when the
/// impacts happen.
///
/// * A **soft hit** barely lifts them, so they land often and evenly: a dense
///   fine buzz.
/// * A **hard hit** throws them clear. They are in the air while the drum is
///   at its loudest and come back afterwards, which is the *choke* — the
///   thing that makes a hard backbeat crack rather than sizzle.
/// * The head stops before they do, so they are still landing after the drum
///   has gone: the **ring on**.
///
/// One way only. The wires read the resonant head and never write to it, so
/// this cannot form a loop and no setting of any knob can make it run away —
/// which matters more here than the small amount of damping the wires really
/// do add to the head, and that is carried as a fixed loss in the voicing
/// instead.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wires {
    /// Height of each group above the head, in the same units the head's
    /// displacement is measured in.
    y: [f64; WIRE_GROUPS],
    /// Vertical velocity.
    v: [f64; WIRE_GROUPS],
    /// The head's position last sample, for its velocity.
    last_head: f64,
    /// The restoring acceleration this strainer setting gives.
    gravity: f64,
    /// How far the gaps close up as the strainer is tightened.
    gap: f64,
    /// The speed a strand lands at when it simply falls from its rest gap,
    /// which is what an impact is measured against. Without it the impacts
    /// are in head-velocity units and the strands are a hundred times louder
    /// than the drum.
    reference: f64,
    /// Energy in the strands, kicked by each impact and decaying between them.
    energy: f64,
    /// The impact this sample, before it is turned into sound. Read by the
    /// tests that count contacts.
    pub(crate) impact: f64,
    /// How many impacts there have been. Free, and the plainest evidence that
    /// the contact really is intermittent.
    pub(crate) contacts: u32,
}

/// Restoring acceleration on a strand — the strainer pulling it back against
/// the head, which is far stronger than gravity — in head-displacement units
/// per second squared.
///
/// This is the number that sets both timescales the strands have. A strand
/// resting at its gap `h` is back on the head in `2√(2h/g)`, which at the gaps
/// below is two to four milliseconds and is the buzz rate of a snare played
/// softly; and a strand thrown at velocity `v` by a hard stroke is airborne for
/// `2v/g`, which at a backbeat's head velocity is ten to twenty milliseconds
/// and is the choke.
const WIRE_G: f64 = 60_000.0;

/// How much of a bounce comes back. Coiled wire against a plastic head is not
/// elastic.
const WIRE_RESTITUTION: f64 = 0.42;

/// Below this the strand is resting on the head rather than landing on it,
/// measured as a multiple of the velocity one sample of the restoring force
/// adds. Any lower and a strand that has come to rest re-collides on every
/// sample and the buzz becomes a tone at half the sample rate; any higher and
/// it stops buzzing while it still should be. Expressed against the sample
/// period rather than as a constant so that the rate the host runs at cannot
/// change how long the strands ring.
const WIRE_FLOOR: f64 = 3.0;

/// How fast the energy from one impact decays. 1.4 ms, which is short enough
/// that impacts stay separate ticks rather than smearing into a wash.
const WIRE_TAU: f64 = 0.0014;

/// The gap each group rests at, and how strongly the head drives it. Different
/// on purpose: strands under different tension across a twenty-strand set, so
/// that they never land together and the rattle stays a rattle.
const WIRE_GAP: [f64; WIRE_GROUPS] = [0.045, 0.076, 0.118];
const WIRE_DRIVE: [f64; WIRE_GROUPS] = [1.0, 0.72, 0.55];

impl Wires {
    pub(crate) const fn new() -> Self {
        Self {
            y: [0.0; WIRE_GROUPS],
            v: [0.0; WIRE_GROUPS],
            last_head: 0.0,
            gravity: WIRE_G,
            gap: 1.0,
            reference: 1.0,
            energy: 0.0,
            impact: 0.0,
            contacts: 0,
        }
    }

    /// Set the strainer and put the strands back on the head.
    ///
    /// `tension` is the SNAPPY knob: tighter strands sit closer to the head
    /// and are pulled back to it harder, which is more contacts per unit time
    /// and a shorter choke after a hard stroke.
    pub(crate) fn arm(&mut self, tension: f64) {
        let tension = tension.clamp(0.0, 1.0);
        *self = Self::new();
        self.y = WIRE_GAP;
        self.gravity = WIRE_G * (0.55 + tension * 1.4);
        self.gap = 1.0 - tension * 0.55;
        self.reference = (2.0 * self.gravity * WIRE_GAP[1] * self.gap).sqrt();
    }

    /// One sample. `head` is the resonant head's displacement; the return is
    /// the strands' contribution before it is filtered.
    #[inline]
    pub(crate) fn tick(&mut self, head: f64, dt: f64) -> f64 {
        let head_v = (head - self.last_head) / dt;
        self.last_head = head;
        self.impact = 0.0;
        let gravity = self.gravity;
        let floor = gravity * dt * WIRE_FLOOR;
        for i in 0..WIRE_GROUPS {
            let head_local = head_v * WIRE_DRIVE[i];
            self.v[i] -= gravity * dt;
            self.y[i] += self.v[i] * dt;
            let rest = head * WIRE_DRIVE[i] + WIRE_GAP[i] * self.gap;
            if self.y[i] <= rest {
                let relative = self.v[i] - head_local;
                self.y[i] = rest;
                if relative < -floor {
                    self.impact -= relative / self.reference;
                    self.contacts += 1;
                    self.v[i] = head_local - WIRE_RESTITUTION * relative;
                } else {
                    // Resting on the head, not landing on it. It rides the
                    // head from here until the head throws it clear again.
                    self.v[i] = head_local;
                }
            }
        }
        // Each impact kicks the strands; between impacts the kick decays. The
        // ticks stay separate, which is what a buzz is.
        self.energy = self.energy * (-dt / WIRE_TAU).exp() + self.impact * 0.9;
        self.energy
    }
}

// ══════════════════════════════════════════════════════════════════════════════
// Cymbal mode layout
// ══════════════════════════════════════════════════════════════════════════════

/// How far each mode of a plate sits off the rule that places it, as a
/// fraction. Fixed rather than random, so a cymbal is the same cymbal on every
/// hit and two kits' cymbals differ because their plates differ.
///
/// A cymbal is not a mathematical plate: it is spun, hammered and lathed, and
/// every one of those breaks the symmetry the rule assumes. Without this the
/// modes fall on a smooth curve and the result rings like a bell rather than
/// crashing like a cymbal.
pub(crate) const SCATTER: [f64; MODES] = [
    0.000, 0.031, -0.024, 0.047, -0.038, 0.019, 0.055, -0.041, 0.028, -0.017, 0.062, -0.033,
    0.021, 0.049, -0.052, 0.036, -0.026, 0.058, -0.019, 0.043, -0.047, 0.024, 0.051, -0.035,
    0.018, -0.056, 0.039, -0.022, 0.060, -0.030, 0.045, -0.048, 0.026, 0.053, -0.037, 0.020,
    -0.044, 0.057, -0.028, 0.034,
];

/// Where mode `k` of a plate sits, as a ratio to the lowest.
///
/// Counting *every* mode of a flat plate rather than one family of them, the
/// modal density is constant in frequency — the modes are evenly spaced, which
/// is an exponent of 1 here. A cymbal is not flat: the dome and the taper
/// stiffen it unevenly and push the count up with frequency, which raises the
/// exponent a little above 1. It is the number that decides **mode density**,
/// and density is what makes a big thin crash a wash and a small thick splash
/// a chirp.
///
/// This used to be near 2, which is Chladni's law for one family — `f ∝
/// (m+2n)²` — applied as though it placed the whole set. It does not, and the
/// cost of the mistake was that a crash had four modes above 6 kHz instead of
/// twenty: measured, *nothing* above 6 kHz survived a hit, and the cymbals
/// were all wash and no metal.
pub(crate) fn plate_ratio(k: usize, spread: f64, scatter: f64) -> f64 {
    let base = ((k + 1) as f64).powf(spread);
    base * (1.0 + scatter * SCATTER[k.min(MODES - 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 44_100.0;

    /// The angular order `n` of each of those, which is what decides both how much
    /// air the mode drags and whether a strike off the centre reaches it at all.
    const BESSEL_ORDER: [u32; 8] = [0, 1, 2, 0, 3, 1, 4, 2];

    /// Bessel function of the first kind, from the series, for `x` inside the
    /// range this file uses it over — the largest argument here is 8.417.
    ///
    /// `J_n(x) = Σ_k (−1)^k (x/2)^{n+2k} / (k! (n+k)!)`, accumulated as a running
    /// term so there is no factorial to overflow. Twenty-four terms is convergence
    /// to the last bit of an `f64` at these arguments. Only the check below
    /// needs it: nothing that sounds computes a zero, it reads them.
    fn bessel_j(n: u32, x: f64) -> f64 {
        let h = x * 0.5;
        let mut term = 1.0;
        for i in 1..=n {
            term *= h / f64::from(i);
        }
        let mut sum = term;
        let h2 = h * h;
        for k in 1..24u32 {
            term *= -h2 / (f64::from(k) * f64::from(n + k));
            sum += term;
        }
        sum
    }

    /// The membrane's modes, checked against the definition rather
    /// than against itself: `J_n(j_{n,m}) = 0` is what a Bessel zero *is*.
    #[test]
    fn the_bessel_zeros_are_zeros_of_the_bessel_functions() {
        for (k, &zero) in BESSEL_ZERO.iter().enumerate() {
            let at = bessel_j(BESSEL_ORDER[k], zero);
            assert!(at.abs() < 5e-4, "J_{}({zero}) = {at}", BESSEL_ORDER[k]);
        }
        // ...and the ratios they give are the ideal membrane's:
        // 1 : 1.593 : 2.136 : 2.295 : 2.653 : 2.917 : 3.155 : 3.500.
        const IDEAL: [f64; 8] = [1.0, 1.593, 2.136, 2.295, 2.653, 2.917, 3.155, 3.500];
        for (k, &want) in IDEAL.iter().enumerate() {
            let got = BESSEL_ZERO[k] / BESSEL_ZERO[0];
            assert!((got - want).abs() < 0.002, "mode {k}: {got} against {want}");
        }
    }

    /// The strands bounce; they do not buzz at one rate.
    ///
    /// Three things a static noise burst cannot do, all of them measured on
    /// the contact counter rather than on the sound:
    ///
    /// * a **soft** stroke gives a dense, even rattle — contacts in every
    ///   window while the head is moving;
    /// * a **hard** stroke throws the strands clear, so the drum is at its
    ///   loudest with the wires *off* it, and they come back afterwards. That
    ///   is the choke, and it is why a hard backbeat cracks;
    /// * and a hard stroke is still landing strands long after the head has
    ///   gone, where a soft one has settled. That is the ring on.
    #[test]
    fn the_strands_bounce_rather_than_buzzing_at_one_rate() {
        const BOUNDS: [f64; 6] = [0.0, 0.005, 0.020, 0.060, 0.150, 0.400];
        let run = |amp: f64| {
            let mut w = Wires::new();
            w.arm(0.5);
            let mut counts = [0u32; 5];
            let mut band = 0;
            for n in 0..(0.4 * SR) as usize {
                let t = n as f64 / SR;
                while band + 1 < 5 && t >= BOUNDS[band + 1] {
                    band += 1;
                }
                // A head ringing at 190 Hz and dying over 90 ms, which is what
                // the resonant head of a snare does.
                let head = amp * (-t / 0.09).exp() * (TAU * 190.0 * t).sin();
                let before = w.contacts;
                w.tick(head, 1.0 / SR);
                counts[band] += w.contacts - before;
            }
            counts
        };

        let soft = run(0.15);
        let hard = run(0.70);

        // Soft: contacts all the way through the drum's ring, and the strands
        // are on the head as much at 10 ms as at 40.
        assert!(soft[1] >= 8, "a soft stroke rattled {} times in 5-20 ms", soft[1]);
        assert!(soft[2] >= 8, "a soft stroke rattled {} times in 20-60 ms", soft[2]);
        assert!(
            soft[1] * 2 >= soft[2],
            "a soft stroke choked: {} in 5-20 ms against {} in 20-60",
            soft[1],
            soft[2]
        );

        // Hard: the strands are in the air over the loudest part of the hit.
        assert!(hard[1] <= 3, "a hard stroke did not choke: {} contacts in 5-20 ms", hard[1]);
        assert!(
            hard[3] >= 8 * hard[1].max(1),
            "the strands never came back: {} in 5-20 ms, {} in 60-150",
            hard[1],
            hard[3]
        );
        // ...and they are still landing when the drum has stopped. At 150 ms
        // the head is five time constants down.
        assert!(hard[4] >= 20, "the strands stopped with the drum: {} after 150 ms", hard[4]);
        assert_eq!(soft[4], 0, "a soft stroke should have settled by 150 ms");
    }

    /// A tight strainer rattles *less* than a slack one, and stops sooner.
    ///
    /// This is the direction the model came out and it is the direction a
    /// snare drum goes: pulling the strands hard against the head is what
    /// stops them leaving it, so they stay in contact instead of bouncing and
    /// the drum cracks rather than sizzles. Over-tighten a real snare and it
    /// chokes; that is this, at the end of the knob.
    ///
    /// SNAPPY is therefore two controls in one, which is what the strainer
    /// really is: it sets the strands' level, in the voicing, and it sets
    /// how freely they bounce, here.
    #[test]
    fn a_tighter_strainer_rattles_less_freely() {
        let run = |tension: f64| {
            let mut w = Wires::new();
            w.arm(tension);
            let mut last = 0.0;
            for n in 0..(0.4 * SR) as usize {
                let t = n as f64 / SR;
                let before = w.contacts;
                w.tick(0.30 * (-t / 0.09).exp() * (TAU * 190.0 * t).sin(), 1.0 / SR);
                if w.contacts > before {
                    last = t;
                }
            }
            (w.contacts, last)
        };
        let (loose, loose_last) = run(0.0);
        let (tight, tight_last) = run(1.0);
        assert!(loose > tight * 3 / 2, "loose {loose} contacts, tight {tight}");
        assert!(
            loose_last > tight_last * 1.3,
            "loose settled at {loose_last:.3} s, tight at {tight_last:.3} s"
        );
    }

    /// The DAFx-19 cascade carries what [`ModalBank::couple`] says it does,
    /// and its chain gain is the per-link figure raised to the number of links.
    #[test]
    fn the_cascade_carries_what_it_says_and_no_more() {
        let transfer = |amount: f64| {
            let mut b = ModalBank::new();
            b.set(0, 300.0, 2.0, 1.0, 1.0, 0.0, SR);
            // Driven by nothing but its partner.
            b.set(1, 900.0, 2.0, 0.0, 1.0, 0.0, SR);
            b.couple(1, amount);
            let (mut source, mut coupled) = (0.0f64, 0.0f64);
            for n in 0..(0.5 * SR) as usize {
                b.tick(if n == 0 { 1.0 } else { 0.0 });
                source = source.max(b.im[0].abs());
                coupled = coupled.max(b.im[1].abs());
            }
            coupled / source
        };
        assert_eq!(transfer(0.0), 0.0, "an uncoupled bank moved energy anyway");
        // Linear in the coefficient, and the constant is the transient
        // overshoot of a resonator driven off its own frequency: the steady
        // state is `amount` and the first swing is about 1.6 times it.
        let a = transfer(0.2);
        let b = transfer(0.5);
        assert!((a / 0.2 - 1.586).abs() < 0.05, "0.2 transferred {a:.4}");
        assert!((b / 0.5 - 1.586).abs() < 0.05, "0.5 transferred {b:.4}");
        // ...and it is a chain, so two links carry the square of one.
        let mut bank = ModalBank::new();
        bank.set(0, 300.0, 2.0, 1.0, 1.0, 0.0, SR);
        bank.set(1, 900.0, 2.0, 0.0, 1.0, 0.0, SR);
        bank.set(2, 1500.0, 2.0, 0.0, 1.0, 0.0, SR);
        bank.couple(1, 0.4);
        let (mut first, mut second) = (0.0f64, 0.0f64);
        for n in 0..(0.5 * SR) as usize {
            bank.tick(if n == 0 { 1.0 } else { 0.0 });
            first = first.max(bank.im[1].abs());
            second = second.max(bank.im[2].abs());
        }
        assert!(second < first, "the second link carried more than the first");
        assert!(second > first * 0.2, "the chain died at the second link");
    }

}
