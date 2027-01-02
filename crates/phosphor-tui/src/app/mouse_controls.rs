//! The mouse on controls: knobs, faders and the EQ's bands.
//!
//! A click puts the keys' cursor on the control, as j/k would walk it
//! there; a drag turns it by pressing the keys that turn it, h or l once a
//! cell, so every control's own steps, limits and undo come along; a double
//! click types a value where Enter types one. A control the keys must
//! hold before they turn it — a track's fader, the tempo — is held for the
//! turn and let go after, as Enter and Esc would.
//!
//! The wheel turns a control only when the pointer is on the one the keys
//! are already on: a first click picks, then the wheel turns. A wheel run
//! that began scrolling stays a scroll until the wheel rests, so a panel
//! scrolled under a resting pointer never turns the knob it slides there.
//!
//! A drag is the one gesture every drag is (`mouse_drag`): the press takes
//! hold, each settle turns by the cells crossed, and the whole drag folds
//! into one undo step.

use std::time::{Duration, Instant};

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use phosphor_app::device::sections::{section_of, PAGE};

use super::mouse_drag::{Axis, Grab};
use super::*;
use crate::state::TrackElement;
use crate::ui::hit::{Control, List, Target, ViewTab};

/// How long the wheel rests before its next turn is a new run.
const WHEEL_REST: Duration = Duration::from_millis(250);

impl App {
    /// A click on `control`: its tab reached as the mouse reaches a tab,
    /// the cursor put on it; a double click types a value into it.
    pub(super) fn click_control(&mut self, control: Control, double: bool) {
        if Self::tab_of(control).is_some_and(|tab| !self.reach_tab(tab)) {
            return;
        }
        if let Control::Inst(i) | Control::Strip(i) | Control::Bank(i) | Control::StripBank(i) = control {
            let bank = matches!(control, Control::Bank(_) | Control::StripBank(_));
            self.nav.point_at_control(i, bank);
            // Off the source chips, onto the control.
            self.nav.leave_chips();
        }
        let view = &mut self.nav.clip_view;
        match control {
            Control::Inst(_) | Control::Strip(_) | Control::Bank(_) | Control::StripBank(_) => {}
            Control::Fx(i) => {
                if view.fx.band != i {
                    view.fx.locked = false;
                }
                view.fx.band = i;
            }
            // A band held on one of its other controls is let go: a band's
            // number is dragged by its frequency and gain.
            Control::EqBand(band) => {
                view.fx.locked = false;
                view.fx.band = band;
            }
            // Only drawn while the band is held: walked to as j and k walk
            // the held band's controls, below.
            Control::EqHeld(_) => {}
            // A band's number on the readout, or one way its dot drags: the
            // band under the cursor, and on the face the knob for it lit.
            // A double click types into it, the band held on it as Enter
            // and j/k would hold it.
            Control::EqParam(band, control) => {
                if view.fx.band != band {
                    view.fx.locked = false;
                }
                view.fx.band = band;
                if self.nav.face_here().is_some() {
                    self.nav.clip_view.fx.face_knob = control + 1;
                } else if double || self.nav.clip_view.fx.locked {
                    self.nav.clip_view.fx.locked = true;
                    self.nav.clip_view.fx.control = control;
                }
            }
            Control::EqKnob(knob) => view.fx.face_knob = knob,
            Control::Lfo(row) => {
                let row = phosphor_app::lfo::panel::Row::ALL.get(row).copied();
                if let (Some(open), Some(row)) = (self.nav.lfo.open.as_mut(), row) {
                    open.held &= open.row == row;
                    open.row = row;
                }
            }
            Control::Pad(knob) => {
                let pads = &mut view.sampler;
                pads.locked &= pads.knob == knob;
                pads.knob = knob;
            }
            Control::Seq(band, knob) => {
                let seq = &mut view.sequencer;
                seq.locked &= (seq.band, seq.knob) == (band, knob);
                if seq.band != band {
                    seq.digits.clear();
                }
                (seq.band, seq.knob) = (band, knob);
            }
            // The cursor onto the strip, on the chip, as k and h/l walk it.
            Control::Chip(chip) => self.nav.wavetable_mod.chip = Some(chip),
            // An external synth's row, as j/k walk to it.
            Control::Ext(row) => self.nav.midi_out.row = row,
            // A Dream Synth's row or cell, as j/k and h/l walk there; moving
            // off a held cell lets go of it.
            Control::DreamRow(row) => {
                let dream = &mut self.nav.dream;
                dream.held &= dream.row == row;
                dream.row = row;
            }
            Control::DreamCell(layer, column) => {
                let dream = &mut self.nav.dream;
                let row = phosphor_app::state::dream_panel::Row::Layer(layer);
                dream.held &= dream.row == row && dream.column == column;
                (dream.row, dream.column) = (row, column);
            }
            // The rack's cursor onto the send's row.
            Control::Send(slot) => {
                let place = self.nav.return_place(slot).unwrap_or(0);
                self.nav.clip_view.fx_cursor = self.nav.sends_start() + place;
            }
        }
        if let Control::EqHeld(control) = control {
            if self.nav.clip_view.fx.locked {
                self.walk_band_control(control);
            }
        }
        // A note of Tune's strip turns round on every press — on, free,
        // out — as Enter on it does, behind the same gate; a double click's
        // answer, when the button comes up, is not a press of its own.
        if let Control::Fx(i) = control {
            if self.open_fx_type() == Some(crate::state::FxType::Tune) && crate::ui::fx::tune_on_strip(i) {
                if !double {
                    self.press_code(KeyCode::Enter, KeyModifiers::NONE);
                }
                return;
            }
        }
        // A band's double click, and a row's of an external synth or a
        // Dream Synth, are Enter there: the band held, the port list, a
        // layer's picker, its pedal switched.
        let enters = matches!(control, Control::EqBand(band) if band < phosphor_app::state::FxView::TRIM)
            || matches!(control, Control::Ext(_) | Control::DreamRow(_) | Control::DreamCell(..));
        if double && enters {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        } else if double && control.types(&self.nav) {
            match control {
                // A loop's tempo takes a number once held, as Enter holds
                // it and says so; a send types its amount, as Enter on its
                // row does.
                Control::Pad(_) | Control::Send(_) => self.press_code(KeyCode::Enter, KeyModifiers::NONE),
                // Behind the keys' gate, as Enter's typing is.
                _ if self.clip_view_edit_refused() => {}
                // A switch with no number to type — a listen or key row —
                // throws, as Enter on it does.
                _ if self.reading_here().is_none() => self.press_code(KeyCode::Enter, KeyModifiers::NONE),
                _ => self.ask_control_value(),
            }
        }
    }

    /// The clip view's tab whose keys turn `control`.
    fn tab_of(control: Control) -> Option<ViewTab> {
        match control {
            Control::Inst(_) | Control::Bank(_) | Control::Chip(_) => Some(ViewTab::Main(ClipTab::InstConfig)),
            Control::Strip(_) | Control::StripBank(_) => Some(ViewTab::Side(FxPanelTab::Synth)),
            Control::Fx(_) | Control::EqKnob(_) | Control::EqBand(_) | Control::EqHeld(_) | Control::EqParam(..) => {
                Some(ViewTab::Main(ClipTab::Fx))
            }
            Control::Pad(_) => Some(ViewTab::Main(ClipTab::Pads)),
            Control::Seq(..) => Some(ViewTab::Main(ClipTab::Sequencer)),
            // The LFO's panel lies over the screen, its keys already up.
            Control::Lfo(_) => None,
            Control::Send(_) => Some(ViewTab::Side(FxPanelTab::TrackFx)),
            Control::Ext(_) | Control::DreamRow(_) | Control::DreamCell(..) => Some(ViewTab::Main(ClipTab::InstConfig)),
        }
    }

    /// The keys onto the clip view's `tab`, answering whether they are
    /// there. A tab already showing on the other side is stepped straight
    /// across to: Tab round to it would take it away on the way — the
    /// `[inst]` tab beside its index, an effect's panel beside its rack.
    /// Otherwise Tab round. A click has let go of a held control first
    /// (`mouse_modes`); only the chop screen, which Tab will not leave,
    /// keeps the keys where they are.
    pub(super) fn reach_tab(&mut self, tab: ViewTab) -> bool {
        let cv = &self.nav.clip_view;
        let showing = match tab {
            ViewTab::Main(t) => cv.clip_tab == t,
            ViewTab::Side(t) => cv.fx_panel_tab == t,
        };
        let held = cv.synth_locked || cv.fx.locked;
        if showing && !held && self.reach(Pane::ClipView) {
            self.nav.clip_view.focus = match tab {
                ViewTab::Main(_) => ClipViewFocus::PianoRoll,
                ViewTab::Side(_) => ClipViewFocus::FxPanel,
            };
        } else {
            self.open_tab(tab);
        }
        self.on_tab(tab)
    }

    /// Whether the keys have the clip view's `tab` now.
    pub(super) fn on_tab(&self, tab: ViewTab) -> bool {
        let cv = &self.nav.clip_view;
        self.nav.focused_pane == Pane::ClipView
            && match tab {
                ViewTab::Side(t) => cv.focus == ClipViewFocus::FxPanel && cv.fx_panel_tab == t,
                ViewTab::Main(t) => cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == t,
            }
    }

    /// Whether `target` is the control the keys are on now: the one the
    /// wheel may turn.
    pub(super) fn is_picked(&self, target: Target) -> bool {
        let nav = &self.nav;
        let cv = &nav.clip_view;
        match target {
            Target::Control(control) => {
                let cursor_on = match control {
                    Control::Inst(i) | Control::Strip(i) => cv.synth_param_cursor == i && !nav.on_bank_row(),
                    Control::Bank(i) | Control::StripBank(i) => cv.synth_param_cursor == i && nav.on_bank_row(),
                    Control::Fx(i) | Control::EqBand(i) | Control::EqParam(i, _) => cv.fx.band == i,
                    Control::EqHeld(control) => cv.fx.locked && cv.fx.control == control,
                    Control::EqKnob(knob) => cv.fx.face_knob == knob,
                    Control::Lfo(row) => {
                        let row = phosphor_app::lfo::panel::Row::ALL.get(row).copied();
                        nav.lfo.open.is_some_and(|open| Some(open.row) == row)
                    }
                    Control::Pad(knob) => cv.sampler.knob == knob,
                    Control::Seq(band, knob) => (cv.sequencer.band, cv.sequencer.knob) == (band, knob),
                    Control::Chip(chip) => nav.wavetable_mod.chip == Some(chip),
                    Control::Send(slot) => nav.rack_slot_at(cv.fx_cursor) == Some(crate::state::RackSlot::Send(slot)),
                    Control::Ext(row) => nav.midi_out.row == row && nav.midi_out.chooser.is_none(),
                    Control::DreamRow(row) => nav.dream.row == row,
                    Control::DreamCell(layer, column) => {
                        nav.dream.row == phosphor_app::state::dream_panel::Row::Layer(layer) && nav.dream.column == column
                    }
                };
                cursor_on && Self::tab_of(control).is_none_or(|tab| self.on_tab(tab))
            }
            Target::Handle(handle) => self.handle_picked(handle),
            // The strip or the chop screen the keys are in: a press on it
            // keeps them there.
            Target::Wave => self.on_tab(ViewTab::Main(ClipTab::Pads)),
            Target::Track(track, element) => {
                nav.focused_pane == Pane::Tracks
                    && nav.track_selected
                    && nav.track_cursor == track
                    && nav.track_element == element
            }
            // A fade handle of the clip the keys are on — held, its handles
            // are what a press there is for, and the hold stays.
            Target::FadeHandle(track, clip, _) | Target::ClipGain(track, clip) => {
                self.is_picked(Target::Track(track, TrackElement::Clip(clip)))
            }
            Target::Transport(element) => {
                nav.focused_pane == Pane::Transport && nav.transport_ui.element == element
            }
            Target::Mixer(_) => self.mixer_picked(target),
            _ => false,
        }
    }

    /// Whether `target` is a value the wheel or a drag turns. A source
    /// chip is not a value: a drag carries it to a knob (`drop_chip`).
    pub(super) fn turns(target: Target) -> bool {
        use phosphor_app::dream::column::Column;
        use phosphor_app::state::dream_panel::Row;
        // Not a value: a source chip, carried to a knob; a Dream layer's
        // sound, switches and effects, which Enter opens or throws; the
        // "+ layer" row.
        let turns_not = |control: Control| match control {
            Control::Chip(_) | Control::DreamRow(Row::Layer(_)) => true,
            Control::DreamCell(_, column) => matches!(column, Column::Sound | Column::Ped | Column::Hold | Column::Fx),
            _ => false,
        };
        matches!(target, Target::Control(control) if !turns_not(control))
            || matches!(target, Target::Handle(_))
            || Self::mixer_turns(target)
            || matches!(
                target,
                Target::Transport(TransportElement::Bpm)
                    | Target::Track(_, TrackElement::Volume | TrackElement::Pan | TrackElement::SendA | TrackElement::SendB)
            )
    }

    /// Whether a press on `target` takes hold of it for a drag that is not
    /// a turn: a source chip, carried to a knob.
    pub(super) fn carries_chip(target: Target) -> bool {
        matches!(target, Target::Control(Control::Chip(_)))
    }

    /// A chip carried by the mouse and let go: routed onto the knob it was
    /// let go over, as the keys pick it up with Enter, walk to the knob and
    /// press Enter there — the depth then held for the keys or the wheel.
    pub(super) fn drop_chip(&mut self, chip: usize, over: Option<Target>) {
        let Some(Target::Control(Control::Inst(knob))) = over else { return };
        self.nav.wavetable_mod.chip = Some(chip);
        let step = self.nav.pick_up_chip();
        self.send_mod_step(step);
        self.nav.point_at_control(knob, false);
        let step = self.nav.drop_carried();
        self.send_mod_step(step);
    }

    /// Whether the keys hold `target` now, so h and l turn it — what Enter
    /// holds and Esc lets go of: a track's cell or clip, the tempo, a pad's
    /// knob, a step grid's knob. The other panels turn with h and l
    /// unheld.
    pub(super) fn holds(&self, target: Target) -> bool {
        let cv = &self.nav.clip_view;
        match target {
            Target::Track(..) | Target::ClipEdge(..) | Target::FadeHandle(..) | Target::ClipGain(..) => self.nav.element_locked,
            Target::Transport(_) => self.nav.transport_ui.editing,
            Target::Control(Control::Pad(_)) => cv.sampler.locked,
            Target::Control(Control::Seq(..)) => cv.sequencer.locked,
            Target::Control(Control::EqHeld(_)) => cv.fx.locked,
            Target::Control(Control::DreamCell(..)) => self.nav.dream.held,
            Target::Mixer(_) => self.nav.mixer.held,
            _ => true,
        }
    }

    /// Whether a press on `target` is within the hold the keys have: one
    /// of the held EQ band's own controls, which a click walks to as j and
    /// k do rather than letting the band go.
    pub(super) fn within_hold(&self, target: Target) -> bool {
        matches!(target, Target::Control(Control::EqHeld(_)))
            && self.nav.clip_view.fx.locked
            && self.on_tab(ViewTab::Main(ClipTab::Fx))
    }

    /// Turn `target` by `steps` presses of l, or of h when negative —
    /// held first with Enter where the keys must hold it. A turn for the
    /// wheel lets go after with Esc; a drag's (`keep`) stays held for the
    /// grab to let go when the button comes up. Answers whether this turn
    /// took hold.
    pub(super) fn turn(&mut self, target: Target, steps: i32, keep: bool) -> bool {
        // Only the control the keys are on: where the click that picks it
        // was refused, the keys are still somewhere else, and h and l would
        // turn whatever that is.
        if steps == 0 || !Self::turns(target) || !self.is_picked(target) {
            return false;
        }
        let held_before = self.holds(target);
        if !held_before {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
            if !self.holds(target) {
                return false;
            }
        }
        for _ in 0..steps.unsigned_abs() {
            self.press_code(lh(steps > 0), KeyModifiers::NONE);
        }
        if !held_before && !keep {
            self.press_code(KeyCode::Esc, KeyModifiers::NONE);
        }
        !held_before && keep
    }

    /// Whether a press on `target` takes hold of a control for a drag:
    /// the values a drag turns, and a slot the rack moves.
    pub(super) fn drags_control(target: Target) -> bool {
        Self::turns(target) || matches!(target, Target::Row(List::Rack | List::Chop, _))
    }

    /// A press on a control: the click it is, and hold of it for a drag.
    /// A value's double click waits for the button to come up without a
    /// drag — a click to pick and a quick press to turn is a drag, never a
    /// double click (see `put_down`). The grab counts in cells from the
    /// press.
    pub(super) fn press_control(&mut self, target: Target, event: &MouseEvent, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let later = double && Self::turns(target);
        self.click(target, double && !later);
        let at = (i64::from(event.column), i64::from(event.row));
        self.take_hold(target, event, at).double = later;
    }

    /// A held control dragged: the cells crossed since it was last settled
    /// — right and up are more — each a key's worth of turn.
    pub(super) fn drag_control(&mut self, grab: &mut Grab) {
        let total = (i64::from(grab.at.0) - grab.origin.0, grab.origin.1 - i64::from(grab.at.1));
        let (across, up) = ((total.0 - grab.moved.0) as i32, (total.1 - grab.moved.1) as i32);
        grab.moved = total;
        // A knob turns up, as on every DAW's panel; a fader drawn along its
        // row — a panel's, the strip's, the header's level, pan and sends —
        // turns along it; the tempo turns up, as a number dragged in a
        // field does. Each takes whichever way the drag starts, so the hand
        // never has to know which kind it is on: right and up are more.
        let axis = *grab.axis.get_or_insert(if total.0.abs() > total.1.abs() { Axis::Across } else { Axis::Up });
        let along = match axis {
            Axis::Across => across,
            Axis::Up => up,
        };
        match grab.target {
            // The trim has no frequency: it is all gain, a knob like the rest.
            Target::Control(Control::EqBand(band)) if band >= phosphor_app::state::FxView::TRIM => {
                self.drag_eq_band(band, 0, along);
            }
            Target::Control(Control::EqBand(band)) => self.drag_eq_band(band, across, up),
            Target::Control(Control::EqParam(band, control)) => self.turn_eq_band(band, control, along, false),
            target @ (Target::Control(_) | Target::Transport(_) | Target::Track(..) | Target::Mixer(_)) => {
                grab.opened |= self.turn(target, along, true);
            }
            // A slot dragged down the rack moves later in the chain.
            Target::Row(List::Rack, _) => self.drag_rack(-up),
            // A chop setting turns as its row's h/l do, a key a cell.
            Target::Row(List::Chop, _) => {
                let key = if along > 0 { 'l' } else { 'h' };
                for _ in 0..along.unsigned_abs() {
                    self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
                }
            }
            _ => {}
        }
    }

    /// An EQ band's chip dragged: across is its frequency, as h and l move
    /// it; up is its gain, three decibels a row, as the band held on its
    /// gain strides it. A cut or a pass has no gain, so up is its Q a notch
    /// a row instead, as the wheel turns it — the resonance of the slope,
    /// as a cut's dot drags in Ableton's EQ.
    pub(super) fn drag_eq_band(&mut self, band: usize, across: i32, up: i32) {
        if !self.is_picked(Target::Control(Control::EqBand(band))) {
            return;
        }
        // The trim has no frequency: it is all gain.
        if band < phosphor_app::state::FxView::TRIM {
            self.turn_eq_band(band, EQ_FREQ, across, false);
        }
        let gain = self.eq_band_has_gain(band);
        self.turn_eq_band(band, if gain { EQ_GAIN } else { EQ_Q }, up, gain);
    }

    /// Whether the open EQ's `band` has a gain to turn: the trim does, and
    /// a band whose shape lifts or cuts — not a cut or a pass.
    pub(super) fn eq_band_has_gain(&self, band: usize) -> bool {
        use phosphor_app::state::FxView;
        let slot = self.nav.clip_view.fx.slot;
        let shape = slot.and_then(|s| self.nav.fx_chain_here().get(s)?.params.get(band * FxView::CONTROLS).copied());
        band >= FxView::TRIM || shape.is_none_or(|s| phosphor_dsp::fx::eq::BandType::from_index(s as usize).uses_gain())
    }

    /// The held band's cursor walked onto its control `control`, j or k a
    /// control, as far as the band has controls.
    fn walk_band_control(&mut self, control: usize) {
        loop {
            let now = self.nav.clip_view.fx.control;
            if now == control {
                return;
            }
            self.press_code(KeyCode::Char(if control > now { 'j' } else { 'k' }), KeyModifiers::NONE);
            if self.nav.clip_view.fx.control == now {
                return;
            }
        }
    }

    /// A slot in the rack dragged `down` rows: moved along the chain as
    /// `[` and `]` move it, a row a press.
    pub(super) fn drag_rack(&mut self, down: i32) {
        if !self.on_tab(ViewTab::Side(FxPanelTab::TrackFx)) {
            return;
        }
        let key = KeyCode::Char(if down > 0 { ']' } else { '[' });
        for _ in 0..down.unsigned_abs() {
            self.press_code(key, KeyModifiers::NONE);
        }
    }

    /// The wheel over `target`: turns it a step a notch when it is a value
    /// the keys are already on, and the run did not begin as a scroll.
    /// Answers whether the wheel was the control's.
    pub(super) fn wheel_turns(&mut self, target: Target, up: bool) -> bool {
        let now = Instant::now();
        let picked = Self::turns(target) && self.is_picked(target);
        let turning = match self.mouse.wheel_run {
            Some((at, turning)) if now.duration_since(at) < WHEEL_REST => turning,
            _ => picked,
        };
        self.mouse.wheel_run = Some((now, turning));
        if !turning {
            return false;
        }
        if picked {
            let step = if up { 1 } else { -1 };
            match target {
                // A band's chip: its Q, a notch a step.
                Target::Control(Control::EqBand(band)) => self.turn_eq_band(band, EQ_Q, step, false),
                Target::Control(Control::EqParam(band, control)) => self.turn_eq_band(band, control, step, false),
                Target::Handle(handle) => self.wheel_handle(handle, step),
                _ => {
                    self.turn(target, step, false);
                }
            }
        }
        true
    }

    /// The wheel on the picked song key: its tonic a semitone, as `l` and
    /// `h` step it while Enter holds it — held for the step and let go
    /// after, as the wheel turns every held control.
    pub(super) fn wheel_song_key(&mut self, up: bool) {
        let held = self.nav.transport_ui.editing;
        if !held {
            self.press_code(KeyCode::Enter, KeyModifiers::NONE);
        }
        if self.nav.transport_ui.editing {
            self.press_code(lh(up), KeyModifiers::NONE);
            if !held {
                self.press_code(KeyCode::Esc, KeyModifiers::NONE);
            }
        }
    }

    /// Face page `page`: `[` or `]` pressed until it is the page shown.
    pub(super) fn click_page(&mut self, page: usize) {
        // The face's own tab first, as its devices are reached: `[` and
        // `]` anywhere else reorder the chain or slide the lanes.
        if !self.reach_list(List::Devices) {
            return;
        }
        for _ in 0..64 {
            let now = self.page_shown();
            if now == page {
                return;
            }
            self.press_code(KeyCode::Char(if page > now { ']' } else { '[' }), KeyModifiers::NONE);
            if self.page_shown() == now {
                return;
            }
        }
    }

    /// The page of the face shown: the instrument's section under the
    /// cursor, or the effect's eight knobs it is among.
    fn page_shown(&self) -> usize {
        if self.nav.organ_face_here() {
            return phosphor_app::device::organ::OrganPage::of(self.nav.clip_view.synth_param_cursor).index();
        }
        if self.nav.clip_view.clip_tab == ClipTab::InstConfig {
            section_of(&self.nav.panel_sections(), self.nav.clip_view.synth_param_cursor).unwrap_or(0)
        } else {
            self.nav.clip_view.fx.band / PAGE
        }
    }
}

/// A band's frequency, gain and Q, in the order its held controls go.
const EQ_FREQ: usize = phosphor_app::state::FxView::FREQ;
const EQ_GAIN: usize = phosphor_app::state::FxView::GAIN;
const EQ_Q: usize = phosphor_app::state::FxView::Q;

/// The key that turns a control one step: `l` for more, `h` for less.
fn lh(more: bool) -> KeyCode {
    KeyCode::Char(if more { 'l' } else { 'h' })
}
