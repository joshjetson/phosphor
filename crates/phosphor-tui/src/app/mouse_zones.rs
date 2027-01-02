//! The sampler's zone rule under the mouse: a press on a zone's brace
//! takes hold of its nearer end, and a drag moves that end to the key
//! under the pointer a key at a time — `h`/`l` and `H`/`L` on a held span,
//! through the same edit (`App::nudge_zone_edge`), so a zone meets its
//! neighbours and the bed's ends as the keys find them. One undo step a
//! drag; a frozen track asks first.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Target, ViewTab};
use phosphor_app::sampler::{SamplerState, ZoneEdge};

/// The most keys a drag moves an edge in one pass: the whole bed.
const MOST_KEYS: usize = phosphor_app::sampler::NUM_PADS;

impl App {
    /// A press on the zone rule drawn from key `lo`.
    pub(super) fn press_zone_rule(&mut self, target: Target, event: &MouseEvent, lo: u8) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.reach_tab(ViewTab::Main(ClipTab::Pads)) {
            return;
        }
        if self.clip_view_edit_refused() {
            return;
        }
        let Some(pad) = self.zone_rule_pad(lo, event.column) else { return };
        let Some(sampler) = self.cursor_sampler() else { return };
        let Some(zone) = sampler.zones.iter().find(|z| z.lo <= pad && pad <= z.hi) else { return };
        let (low, high) = (zone.lo, zone.hi);
        let edge = if pad - low <= high - pad { ZoneEdge::Low } else { ZoneEdge::High };
        // The caret on the end that stays, so the zone under it is the one
        // the keys move however far the other end goes.
        let anchor = if edge == ZoneEdge::Low { high } else { low };
        self.sampler_follow_note(SamplerState::note_of_pad(anchor));
        self.take_hold(target, event, (i64::from(edge == ZoneEdge::High), 0));
    }

    /// The pad under column `x` of the zone rule drawn from key `lo`.
    fn zone_rule_pad(&self, lo: u8, x: u16) -> Option<usize> {
        let rect = self.mouse.hits.find(Target::ZoneRule { lo })?;
        Some(crate::ui::band_pad_at(lo, usize::from(x.saturating_sub(rect.x))))
    }

    /// The held end dragged: moved a key at a time toward the key under the
    /// pointer, stopping where the keys stop it.
    pub(super) fn drag_zone_rule(&mut self, grab: &mut Grab) {
        let Target::ZoneRule { lo } = grab.target else { return };
        let Some(to) = self.zone_rule_pad(lo, grab.at.0) else { return };
        let edge = if grab.origin.0 == 1 { ZoneEdge::High } else { ZoneEdge::Low };
        let at = |app: &Self| {
            let sampler = app.cursor_sampler()?;
            let zone = &sampler.zones[sampler.cursor_zone()?];
            Some(if edge == ZoneEdge::Low { zone.lo } else { zone.hi })
        };
        for _ in 0..MOST_KEYS {
            let Some(now) = at(self) else { return };
            if now == to {
                break;
            }
            self.nudge_zone_edge(edge, if to > now { 1 } else { -1 });
            if at(self) == Some(now) {
                break;
            }
        }
        self.fold_grab(grab);
    }
}
