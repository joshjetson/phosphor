//! The mixer (Space 4): every strip side by side, as a console stands —
//! the tracks, then the returns, the master pinned at the right.
//!
//! ```text
//!  1 bass      2 keys      3 drums    ┃ A rvb       B dly      ┃ M master
//!  DX7 · Bass  Juno · Pad  808 kit    ┃ ↩ return    ↩ return   ┃ the mix
//!  EQ   LC     EQ   LC     EQ   LC    ┃ EQ   LC     EQ   LC    ┃  MONO
//!  ⢀⡤⠤⢤⡀ HIGH  ⢀⡤⠤⢤⡀ HIGH  …          ┃                        ┃ S -14.2
//!  ⡇ +2 ⢸ 12k   …                      …                         I -15.1
//!  …MID, its FREQ, LOW…
//!  A ▇▇▍··· 35 A ······  ·            ┃ post                   ┃
//!  B ······  · …
//!  ⢀⡤⠤⢤⡀ PAN …
//!   M   S   ●  M   S   ●              ┃  M                     ┃  M
//!      ● ●                                                        ● ●
//!  +6 ┃  ▏ ▏   (the fader on the ruler a stereo meter shares)
//!   0━━━  █ █
//! -12 ┃   █ █
//!  -2.5   -12
//! ```
//!
//! Wide screens give a strip twelve columns and room enough draws the EQ
//! and the pan as braille knob rings; narrow or short, a strip is seven
//! columns of text knobs (`H +2.5`) over a meter that stays. Every control
//! is drawn at every size, as the tracks pane draws every cell. Drawing is
//! the strips in sight only — what scrolled off costs nothing. See
//! `phosphor_app::state::mixer_view` for the keys' side.

mod strip;

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::Frame;

use super::hit::{HitMap, MixHit, Target};
use super::kit::put_char;
use crate::state::NavState;
use crate::theme;

/// A strip's columns, and the master's, on a wide screen and a narrow one.
const WIDE: (u16, u16) = (12, 16);
const NARROW: (u16, u16) = (7, 9);

/// The widest a strip grows when every strip fits with room to spare, and
/// the widest the master does: past these a strip is wasted air, and what
/// is left over centres the strips instead.
const MOST_STRIP: u16 = 20;
const MOST_MASTER: u16 = 22;

/// How a screen lays the strips out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shape {
    /// A strip's own columns, and the master's.
    pub strip_w: u16,
    pub master_w: u16,
    /// Braille rings for the knobs, or a row of text each.
    pub tall: bool,
    /// The rows the sends take: one a return, or one for them all.
    pub sends_rows: u16,
    /// How many strips the part that scrolls shows.
    pub fit: usize,
    /// Columns before the first strip: what centres a song with few
    /// strips on a wide screen.
    pub lead: u16,
}

impl Shape {
    /// The wide layout's strip.
    pub(crate) fn wide(self) -> bool {
        self.strip_w >= WIDE.0
    }
}

/// The rows a strip takes above its meter, at its tallest: the header, the
/// device line, the switches, three rings, the pan's ring, the buttons and
/// the readout under the meter. The sends come on top.
const TALL_FIXED: u16 = 1 + 1 + 1 + 9 + 3 + 1 + 1;
/// The same with text knobs: the header, the switches, four EQ rows, the
/// pan, the buttons, the readout.
const SHORT_FIXED: u16 = 1 + 1 + 4 + 1 + 1 + 1;
/// The fewest rows a meter is given before the layout gives up rings, or
/// folds the sends into one row.
const TALL_METER: u16 = 8;
const SHORT_METER: u16 = 4;

/// The shape of the mixer in `area`.
#[must_use]
pub(crate) fn shape(nav: &NavState, area: Rect) -> Shape {
    let (mut strip_w, mut master_w) = if area.width >= 100 { WIDE } else { NARROW };
    let returns = nav.return_count().max(1) as u16;
    let tall = strip_w >= WIDE.0 && area.height >= TALL_FIXED + returns + TALL_METER;
    let fixed = if tall { TALL_FIXED } else { SHORT_FIXED };
    let sends_rows = if area.height >= fixed + returns + SHORT_METER { returns } else { 1 };
    // The master and the rule before it are pinned; the rest is strips a
    // column apart. When every strip fits a wide screen, the spare columns
    // are shared out — a wider fader, fatter meters — up to a point, and
    // what is still over centres them.
    let strips = nav.scrolling_strips().max(1) as u16;
    let room = |master_w: u16| area.width.saturating_sub(master_w + 1);
    if strip_w == WIDE.0 && strips * (strip_w + 1) <= room(master_w) {
        let share = |room: u16| (room / strips).saturating_sub(1).clamp(WIDE.0, MOST_STRIP);
        master_w = (share(room(master_w)) + 2).clamp(WIDE.1, MOST_MASTER);
        strip_w = share(room(master_w));
    }
    let fit = usize::from(room(master_w) / (strip_w + 1)).max(1);
    let used = (fit.min(usize::from(strips)) as u16) * (strip_w + 1);
    let lead = room(master_w).saturating_sub(used) / 2;
    Shape { strip_w, master_w, tall, sends_rows, fit, lead }
}

/// The hint bar's line about a place in the mixer: what it is, what a
/// click does and the key that does the same.
pub(crate) fn tip(place: MixHit, nav: &NavState) -> Option<String> {
    use phosphor_app::state::mixer_view::MixControl as C;
    let d = "\u{00b7}";
    Some(match place {
        MixHit::Room => return None,
        MixHit::Scroll(_) => format!("more strips {d} click scrolls {d} key H/L"),
        MixHit::Strip(row) => format!("{} {} {d} click selects {d} key h/l", nav.row_tag(row), nav.strip_name(row)),
        MixHit::Control(row, control) => {
            let key = match control {
                C::EqIn => "e",
                C::Mute => "m",
                C::Solo => "s",
                C::Arm => "r",
                _ => "enter",
            };
            if control.is_switch() {
                return Some(format!("{} {d} click switches {d} key {key}", control.name()));
            }
            let what = match control {
                C::Send(place) => nav.return_at_place(place).map_or_else(|| "send".into(), |slot| nav.send_label(slot)),
                C::Eq(knob) => nav.tracks.get(row).map_or_else(|| knob.label().into(), |t| knob.status(&t.eq)),
                _ => control.name().to_string(),
            };
            format!("{what} {d} drag turns {d} dbl-click resets {d} key enter")
        }
    })
}

/// How many strips fit a `w` × `h` screen: what the keys scroll by.
#[must_use]
pub(crate) fn strips_fit(nav: &NavState, w: u16, h: u16) -> usize {
    let area = super::room_rows(nav, Rect::new(0, 0, w, h))[1];
    shape(nav, area).fit
}

/// The mixer.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    if area.width < 20 || area.height < 8 {
        return;
    }
    let shape = shape(nav, area);
    hits.add(area, Target::Mixer(MixHit::Room));
    let master = nav.tracks.iter().position(|t| t.is_master());
    let strips = nav.scrolling_strips();
    let first = nav.mixer.first.min(strips.saturating_sub(shape.fit));
    let buf = frame.buffer_mut();
    let rule = Style::default().fg(theme::border_style().fg.unwrap_or(theme::dim_val())).bg(theme::bg_val());

    // The strips in sight, a column before each: the rule between the
    // tracks and the returns, a group's colour beside its tracks. Only
    // those in sight are visited past the skip.
    let left = area.x + shape.lead;
    let mut x = left;
    let in_sight = (0..nav.tracks.len()).filter(|&i| Some(i) != master).skip(first).take(shape.fit);
    for row in in_sight {
        let starts_returns = nav.tracks[row].return_slot().is_some() && row > 0 && nav.tracks[row - 1].return_slot().is_none();
        if starts_returns {
            for y in area.y..area.bottom() {
                put_char(buf, x, y, '\u{2503}', rule);
            }
        }
        strip::render(buf, Rect::new(x + 1, area.y, shape.strip_w, area.height), nav, row, shape, hits);
        x += shape.strip_w + 1;
    }

    // The master's rule, and the scroll cues where strips are out of sight
    // either side, standing down a column of their own so they never cover
    // a strip's name: the first strip's gutter, and the master's rule.
    let master_x = area.right() - shape.master_w;
    for y in area.y..area.bottom() {
        put_char(buf, master_x - 1, y, '\u{2503}', rule);
    }
    let hidden_right = strips.saturating_sub(first + shape.fit);
    for (hidden, at, arrow, right) in [(first, left, '\u{25C2}', false), (hidden_right, master_x - 1, '\u{25B8}', true)] {
        if hidden == 0 {
            continue;
        }
        let cue = theme::amber_bright();
        put_char(buf, at, area.y, arrow, cue);
        let n = hidden.min(99) as u32;
        let mut y = area.y + 1;
        for digit in [n / 10, n % 10].into_iter().skip(usize::from(n < 10)) {
            put_char(buf, at, y, char::from_digit(digit, 10).unwrap_or('?'), cue);
            y += 1;
        }
        hits.add(Rect::new(at, area.y, 1, y - area.y), Target::Mixer(MixHit::Scroll(right)));
    }
    if let Some(row) = master {
        strip::render(buf, Rect::new(master_x, area.y, shape.master_w, area.height), nav, row, shape, hits);
    }
}
