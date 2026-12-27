//! The mixer (Space 4): every strip side by side, as a console stands —
//! the tracks, then the returns, the master pinned at the right.
//!
//! UI-free: which controls a strip has, top to bottom; where the cursor is
//! and how it walks; which strips are in sight. The strip the cursor is on
//! *is* the tracks pane's cursor, so the mixer opens on the track the
//! player was on and leaves them on the one they moved to. The control the
//! cursor is on stays where it is as the cursor walks across the strips —
//! run along every strip's HIGH, as a control surface's scribble strip
//! does — and falls to the nearest one a strip has where it lacks it.

use phosphor_core::project::{TrackConfig, TrackKind};
use phosphor_dsp::fx::channel_eq::EqSettings;

use super::channel_eq::EqKnob;
use super::{NavState, TrackState};

/// One control on a strip, top to bottom in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixControl {
    /// EQ IN: the knobs heard, or kept and not heard.
    EqIn,
    /// The 80 Hz low cut.
    LowCut,
    Eq(EqKnob),
    /// The send into the return in this place among the returns, A being 0.
    Send(usize),
    /// A return's: its sends taken before the tracks' faders, or after.
    PrePost,
    Pan,
    Mute,
    Solo,
    Arm,
    /// The master's mono check.
    Mono,
    Fader,
}

impl MixControl {
    /// Whether Enter throws it rather than holds it.
    #[must_use]
    pub fn is_switch(self) -> bool {
        matches!(self, Self::EqIn | Self::LowCut | Self::PrePost | Self::Mute | Self::Solo | Self::Arm | Self::Mono)
    }

    /// Its name, as the bar and the hints say it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::EqIn => "EQ in",
            Self::LowCut => "low cut",
            Self::Eq(knob) => knob.label(),
            Self::Send(_) => "send",
            Self::PrePost => "pre/post",
            Self::Pan => "pan",
            Self::Mute => "mute",
            Self::Solo => "solo",
            Self::Arm => "arm",
            Self::Mono => "mono",
            Self::Fader => "fader",
        }
    }
}

/// The mixer's own state: open or not, the control under the cursor,
/// whether it is held, and which strips are in sight.
#[derive(Debug, Clone, Default)]
pub struct MixerView {
    pub open: bool,
    /// The control the cursor is on, `None` until one is picked: the
    /// fader, where a mixer's hand goes first.
    pub control: Option<MixControl>,
    /// Enter has the control: h/l and j/k turn it.
    pub held: bool,
    /// The first strip in sight in the part that scrolls (every strip but
    /// the master, which is always in sight), and how many fit — the
    /// front end sets that from the screen, as it lays the strips out.
    pub first: usize,
    pub fit: usize,
    /// An EQ copied with `y`, for `p` on another strip.
    pub clipboard: Option<EqSettings>,
}

impl TrackState {
    /// Where its fader goes back to: unity on a return and the master —
    /// a return's level is a rule about returns — and a source's default
    /// couple of decibels down.
    #[must_use]
    pub fn default_volume(&self) -> f32 {
        if self.is_bus() { TrackConfig::UNITY_VOLUME } else { TrackConfig::DEFAULT_VOLUME }
    }

    /// Whether this strip has `control` in the mixer, with `returns`
    /// returns in the song.
    #[must_use]
    pub fn has_mix_control(&self, control: MixControl, returns: usize) -> bool {
        use MixControl as C;
        let master = self.is_master();
        let ret = self.return_slot().is_some();
        match control {
            C::EqIn | C::LowCut | C::Eq(_) | C::Pan => !master,
            C::Send(place) => !self.is_bus() && place < returns,
            C::PrePost => ret,
            C::Mute | C::Fader => true,
            // Returns are always heard; the master is the mix.
            C::Solo => !self.is_bus(),
            C::Arm => matches!(self.kind, TrackKind::Instrument | TrackKind::Audio),
            C::Mono => master,
        }
    }
}

/// Every control a strip can have, in the order they stand, with sends
/// for `returns` returns.
///
/// An iterator over fixed tables, so walking it allocates nothing: the
/// drawing asks it once a strip a frame.
pub fn all_controls(returns: usize) -> impl Iterator<Item = MixControl> + Clone {
    const TOP: [MixControl; 6] = [
        MixControl::EqIn,
        MixControl::LowCut,
        MixControl::Eq(EqKnob::High),
        MixControl::Eq(EqKnob::Mid),
        MixControl::Eq(EqKnob::Freq),
        MixControl::Eq(EqKnob::Low),
    ];
    const FOOT: [MixControl; 7] = [
        MixControl::PrePost,
        MixControl::Pan,
        MixControl::Mute,
        MixControl::Solo,
        MixControl::Arm,
        MixControl::Mono,
        MixControl::Fader,
    ];
    TOP.into_iter().chain((0..returns).map(MixControl::Send)).chain(FOOT)
}

impl NavState {
    /// How many returns the song has.
    #[must_use]
    pub fn return_count(&self) -> usize {
        self.returns().count()
    }

    /// The controls strip `row` has, top to bottom.
    pub fn mix_controls(&self, row: usize) -> impl Iterator<Item = MixControl> + Clone + '_ {
        let returns = self.return_count();
        let track = self.tracks.get(row);
        all_controls(returns).filter(move |&c| track.is_some_and(|t| t.has_mix_control(c, returns)))
    }

    /// The control the cursor is on, as strip `row` has it: the one picked
    /// where the strip has it, else the nearest below it — or above, at the
    /// bottom — in the order they stand.
    #[must_use]
    pub fn mix_control_on(&self, row: usize) -> MixControl {
        let want = self.mixer.control.unwrap_or(MixControl::Fader);
        let returns = self.return_count();
        let Some(track) = self.tracks.get(row) else { return MixControl::Fader };
        let has = |c: MixControl| track.has_mix_control(c, returns);
        if has(want) {
            return want;
        }
        let at = all_controls(returns).position(|c| c == want).unwrap_or(usize::MAX);
        all_controls(returns)
            .skip(at)
            .find(|&c| has(c))
            .or_else(|| all_controls(returns).take(at).filter(|&c| has(c)).last())
            .unwrap_or(MixControl::Fader)
    }

    /// The control under the cursor on the cursor's own strip.
    #[must_use]
    pub fn mix_control(&self) -> MixControl {
        self.mix_control_on(self.track_cursor)
    }

    /// j/k: the cursor `step` controls down the strip (up when negative),
    /// stopping at the ends.
    pub fn step_mix_control(&mut self, step: i32) {
        let now = self.mix_control();
        let control = {
            let has = self.mix_controls(self.track_cursor);
            let count = has.clone().count() as i32;
            let at = has.clone().position(|c| c == now).unwrap_or(0) as i32;
            let to = (at + step).clamp(0, (count - 1).max(0));
            has.clone().nth(to as usize)
        };
        self.mixer.control = control;
    }

    /// h/l: the cursor `step` strips along (left when negative), the master
    /// the last; the strips scrolled to keep it in sight.
    pub fn step_mix_strip(&mut self, step: i32) {
        let last = self.tracks.len().saturating_sub(1) as i32;
        self.track_cursor = (self.track_cursor as i32 + step).clamp(0, last) as usize;
        self.keep_strip_in_view();
    }

    /// The strips that scroll: every one but the master.
    #[must_use]
    pub fn scrolling_strips(&self) -> usize {
        self.tracks.iter().filter(|t| !t.is_master()).count()
    }

    /// The scroll moved so the cursor's strip is in sight, as little as it
    /// takes; the master is always in sight.
    pub fn keep_strip_in_view(&mut self) {
        let fit = self.mixer.fit.max(1);
        let cursor = self.track_cursor;
        if self.tracks.get(cursor).is_some_and(TrackState::is_master) {
            return self.clamp_strips();
        }
        if cursor < self.mixer.first {
            self.mixer.first = cursor;
        } else if cursor >= self.mixer.first + fit {
            self.mixer.first = cursor + 1 - fit;
        }
        self.clamp_strips();
    }

    /// The scroll moved `step` strips by the wheel or a page, the cursor
    /// left where it is.
    pub fn scroll_strips(&mut self, step: i32) {
        self.mixer.first = (self.mixer.first as i32 + step).max(0) as usize;
        self.clamp_strips();
    }

    /// Strip `row`'s fader back to its default, one undo step.
    pub fn reset_fader(&mut self, row: usize) {
        let before = self.undo_checkpoint(super::undo::UndoScope::TrackMix { track_idx: row });
        if let Some(track) = self.tracks.get_mut(row) {
            track.volume = track.default_volume();
            track.sync_to_audio();
        }
        self.commit_undo(before, "fader");
    }

    /// The scroll kept inside the strips: never past the last screenful.
    fn clamp_strips(&mut self) {
        let most = self.scrolling_strips().saturating_sub(self.mixer.fit.max(1));
        self.mixer.first = self.mixer.first.min(most);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::fx::ReturnSlot;

    fn nav() -> NavState {
        let mut nav = NavState::new(vec![
            TrackState::new("a", 0, false, TrackKind::Instrument, vec![]),
            TrackState::new("b", 1, false, TrackKind::Audio, vec![]),
        ]);
        nav.tracks.extend(super::super::initial_tracks().into_iter().filter(TrackState::is_bus));
        nav
    }

    /// A track has every control and a send a return; a return no arm, no
    /// solo, no sends, but its pre/post; the master its fader, mute and
    /// mono check.
    #[test]
    fn each_strip_has_its_own_controls() {
        let nav = nav();
        let track: Vec<_> = nav.mix_controls(0).collect();
        assert!(track.contains(&MixControl::Send(1)) && track.contains(&MixControl::Arm));
        assert!(!track.contains(&MixControl::PrePost));
        let ret = nav.return_row(ReturnSlot::at(0)).unwrap();
        let ret: Vec<_> = nav.mix_controls(ret).collect();
        assert!(ret.contains(&MixControl::PrePost) && ret.contains(&MixControl::Eq(EqKnob::Low)));
        assert!(!ret.iter().any(|c| matches!(c, MixControl::Send(_) | MixControl::Solo | MixControl::Arm)));
        let master = nav.tracks.len() - 1;
        assert_eq!(nav.mix_controls(master).collect::<Vec<_>>(), vec![MixControl::Mute, MixControl::Mono, MixControl::Fader]);
    }

    /// The control stays where it is across the strips, and falls to the
    /// nearest a strip has where it lacks it.
    #[test]
    fn the_control_follows_across_the_strips() {
        let mut nav = nav();
        nav.track_cursor = 0;
        nav.mixer.control = Some(MixControl::Eq(EqKnob::High));
        nav.step_mix_strip(1);
        assert_eq!(nav.mix_control(), MixControl::Eq(EqKnob::High));
        nav.mixer.control = Some(MixControl::Arm);
        nav.step_mix_strip(1);
        assert_eq!(nav.mix_control(), MixControl::Fader, "a return without arm");
        nav.step_mix_strip(100);
        assert!(nav.tracks[nav.track_cursor].is_master());
        assert_eq!(nav.mix_control(), MixControl::Mono, "the master's nearest to arm");
        nav.step_mix_control(-10);
        assert_eq!(nav.mix_control(), MixControl::Mute);
    }

    /// The scroll keeps the cursor in sight and never runs past the end.
    #[test]
    fn the_strips_scroll_with_the_cursor() {
        let mut nav = nav();
        nav.mixer.fit = 2;
        nav.track_cursor = 0;
        nav.step_mix_strip(3);
        assert_eq!(nav.mixer.first, 2);
        nav.scroll_strips(50);
        assert_eq!(nav.mixer.first, nav.scrolling_strips() - 2);
        nav.step_mix_strip(-5);
        assert_eq!(nav.mixer.first, 0);
    }
}
