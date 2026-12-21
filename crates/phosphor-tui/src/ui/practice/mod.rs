//! The practice room's screen: the drill list, and the drill itself — a
//! keyboard with the fingering written on the keys, a target lane in the
//! typing-tutor shape (what to play above, how you played below), and the
//! numbers drawn as pictures: where each note landed around the beat, the
//! rep so far, the streak toward the next tempo and the tempo ladder.
//!
//! The colours mean one thing each, in every theme: the right hand is the
//! accent and the left a cool colour while a note is still to come; once
//! played, a note is the meter's green when it was in time, the off-beat
//! colour when early or late, and the clip red when wrong or missed.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use phosphor_app::practice::judge::{HitState, Mode, Verdict};
use phosphor_app::practice::{Hand, Run, TargetNote, NOTE_NAMES};

use crate::state::NavState;
use crate::theme;
use super::hit::HitMap;
use crate::theme::key_ink;

mod browse;
mod drill;
mod gauges;
mod hands;

pub(super) fn render_practice(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let room = &nav.practice;
    let lines = if room.run.is_some() { drill::lines(area, room) } else { browse::drawn(area, room, hits) };
    frame.render_widget(Paragraph::new(lines), area);
}

/// The room's colours, by what they mean.
pub(super) struct Inks {
    pub right: Color,
    pub left: Color,
    /// In time — perfect.
    pub hit: Color,
    /// In time, near the edge of perfect: the same green, quieter.
    pub good: Color,
    /// Early or late.
    pub off: Color,
    /// A wrong note, a missed one.
    pub wrong: Color,
}

impl Inks {
    pub fn new() -> Self {
        let g = theme::glow();
        Self {
            right: g.accent,
            left: g.left_hand,
            hit: g.meter_lo,
            good: theme::blend(theme::bg_val(), g.meter_lo, 60),
            off: g.off_beat,
            wrong: g.clip,
        }
    }

    pub fn hand(&self, hand: Hand) -> Color {
        if hand == Hand::Left { self.left } else { self.right }
    }

    pub fn verdict(&self, v: Verdict) -> Color {
        match v {
            Verdict::Perfect(_) => self.hit,
            Verdict::Good(_) => self.good,
            Verdict::Early(_) | Verdict::Late(_) => self.off,
            Verdict::Wrong(_) => self.wrong,
        }
    }

    /// A target's colour once it has been played or let go by; `None` while
    /// it is still to come.
    pub fn state(&self, state: HitState, window_ms: f32) -> Option<Color> {
        match state {
            HitState::Hit(dev) => Some(self.verdict(Verdict::of_hit(dev, window_ms))),
            HitState::Missed => Some(self.wrong),
            HitState::Pending => None,
        }
    }
}

/// The mode, as a pill that cannot be missed: the two modes are two
/// different games, and which one is running decides what every number
/// on the screen means.
pub(super) fn mode_pill(mode: Mode, inks: &Inks) -> Span<'static> {
    let (word, bg) = match mode {
        Mode::Wait => (" WAIT ", inks.left),
        Mode::Flow => (" FLOW ", theme::glow().beat),
    };
    Span::styled(word, Style::default().bg(bg).fg(key_ink()).add_modifier(Modifier::BOLD))
}

/// Center a block of lines on a FIXED page width, under `top` blank lines.
///
/// Fixed, not measured: measuring the widest line re-centers the page
/// every time a verdict changes length, and the whole screen jitters
/// under the player's eyes. The page width is decided once per view, so
/// the margin holds still while the content inside it changes.
pub(super) fn centered(mut lines: Vec<Line<'static>>, area: Rect, page_w: usize, top: usize) -> Vec<Line<'static>> {
    let pad = usize::from(area.width).saturating_sub(page_w) / 2;
    if pad > 0 {
        let indent = " ".repeat(pad);
        for line in &mut lines {
            line.spans.insert(0, Span::raw(indent.clone()));
        }
    }
    let mut out = vec![Line::from(""); top];
    out.extend(lines.into_iter().map(|line| super::fit_line(line, usize::from(area.width))));
    out.truncate(usize::from(area.height));
    out
}

/// A note's name the way the drills spell them — flats, the jazz way.
pub(super) fn note_label(note: u8) -> String {
    format!("{}{}", NOTE_NAMES[usize::from(note % 12)], i32::from(note) / 12 - 1)
}

/// Which target the lane centres on.
pub(super) fn lane_focus(run: &Run) -> usize {
    let judge = &run.judge;
    let targets = judge.targets();
    match judge.mode {
        Mode::Wait => judge.cursor.min(targets.len().saturating_sub(1)),
        Mode::Flow => (0..targets.len())
            .find(|&i| matches!(judge.status(i), HitState::Pending))
            .unwrap_or(targets.len().saturating_sub(1)),
    }
}

/// The keys the player should have down *now*: the wait group, or the
/// pending flow targets on the focus tick.
pub(super) fn wanted_now(run: &Run, focus: usize) -> Vec<(u8, u8, Hand)> {
    let targets = run.judge.targets();
    let focus_tick = targets.get(focus).map_or(0, |t| t.tick);
    targets
        .iter()
        .enumerate()
        .filter(|(i, t)| t.tick == focus_tick && matches!(run.judge.status(*i), HitState::Pending))
        .map(|(_, t)| (t.note, t.finger, t.hand))
        .collect()
}

/// The keys the drill spans, padded to whole octaves with a little air.
pub(super) fn keyboard_range(targets: &[TargetNote]) -> (u8, u8) {
    let lo = targets.iter().map(|t| t.note).min().unwrap_or(48);
    let hi = targets.iter().map(|t| t.note).max().unwrap_or(72);
    let lo = (lo.saturating_sub(2) / 12) * 12;
    let hi = ((hi + 13) / 12) * 12;
    (lo.max(21), hi.min(108))
}
