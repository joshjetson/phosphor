//! The mouse on the playground: a click is the key its place stands for
//! (see `ui::hit::Spot`), through the same functions the keys call; the
//! crossfader is dragged or clicked to a place; the wheel scrolls the
//! canvas and nudges the crossfader as h and l do. A circle carried and a
//! wire drawn are `playground_canvas`'s.

use crossterm::event::MouseEvent;

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Spot, Target};

impl App {
    /// A click on a place of the playground; `double` for the second of
    /// two, which on the add list chooses as Enter does.
    pub(super) fn click_playground(&mut self, spot: Spot, double: bool) {
        // A click off the add list puts it away, as Esc does, and acts.
        if !matches!(spot, Spot::AddRow(_)) {
            self.nav.playground_screen.adding = None;
        }
        match spot {
            // A link being made takes the circle clicked, as Enter on it.
            Spot::Circle(index) | Spot::Name(index) if self.nav.playground_screen.linking.is_some() => {
                self.point_at_circle(index);
                self.finish_link(index);
            }
            // The second click of a double is the first's, already
            // launched: launching again would stop or restart what the
            // first click just started.
            Spot::Circle(_) if double => {}
            Spot::Circle(index) => {
                self.point_at_circle(index);
                self.launch_circle(index);
            }
            Spot::Link(index) => {
                self.point_at_circle(index);
                self.hold_link(index);
            }
            Spot::Strip => {
                let at = self.mouse.at.zip(self.mouse.hits.find(Target::Playground(Spot::Strip)));
                if let Some(seconds) = at.and_then(|((x, _), r)| crate::ui::playground::set::strip_seconds(&self.nav, r, x)) {
                    self.put_downbeat(seconds);
                }
            }
            Spot::Rec => self.toggle_set_recording(),
            Spot::Name(index) => self.point_at_circle(index),
            Spot::CircleCue(index) => {
                self.point_at_circle(index);
                self.cue_circle(index);
            }
            Spot::Add => {
                self.point_at_circle(self.nav.playground.slots.len());
                self.open_add_list();
            }
            Spot::DeckCue(deck) => self.cue_deck(deck),
            Spot::DeckStop(deck) => self.stop_deck(deck),
            Spot::Mix => self.toggle_mix(),
            Spot::Quantum => self.step_launch_quantum(true),
            Spot::MixLength => self.step_mix_length(true),
            Spot::CueRoute => self.open_audio_setup(),
            Spot::AddRow(row) => {
                if let Some((_, at)) = self.nav.playground_screen.adding.as_mut() {
                    *at = row;
                }
                if double {
                    self.choose_add_row(row);
                }
            }
            // A port's click is `L` from its circle; its drag is a wire —
            // see `playground_canvas`.
            Spot::Port(index) => {
                self.point_at_circle(index);
                self.start_link(index);
            }
            // Answered on the press — see `press_crossfader`; the empty
            // canvas only takes the wheel.
            Spot::Crossfader | Spot::Canvas => {}
            Spot::Fx => self.take_loop_fx(),
            // An effect on the strip opens, as Tab then Enter on it.
            Spot::FxSlot(n) => {
                self.take_loop_fx();
                if self.nav.loop_fx().is_some() {
                    self.nav.clip_view.fx_cursor = n;
                    self.open_fx_panel(n);
                }
            }
        }
    }

    /// The crossfader pressed: it goes where the pointer is, and follows
    /// the drag. Never an undo step, like its keys.
    pub(super) fn press_crossfader(&mut self, target: Target, event: &MouseEvent) {
        self.crossfader_to(event.column);
        self.take_hold(target, event, (0, 0));
    }

    pub(super) fn drag_crossfader(&mut self, grab: &mut Grab) {
        self.crossfader_to(grab.at.0);
    }

    /// The crossfader at column `x` of the rail as last drawn.
    fn crossfader_to(&mut self, x: u16) {
        let Some(rail) = self.mouse.hits.find(Target::Playground(Spot::Crossfader)) else { return };
        let at = f32::from(x.clamp(rail.x, rail.right() - 1) - rail.x) / f32::from(rail.width.saturating_sub(1).max(1));
        self.put_crossfader(at);
    }

    /// The wheel over the playground: the crossfader nudged, the add list
    /// walked, or the canvas scrolled — across with Shift or a sideways
    /// swipe.
    pub(super) fn wheel_playground(&mut self, spot: Spot, down: bool, sideways: bool) {
        match spot {
            Spot::Crossfader => self.nudge_crossfader(if down { -1 } else { 1 }),
            Spot::AddRow(_) => self.nav.playground_screen.step_add(if down { 1 } else { -1 }),
            _ => self.scroll_canvas(down, sideways),
        }
    }
}
