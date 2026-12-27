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
use super::kit::{put_char, put_str};
use crate::state::NavState;
use crate::theme;

/// A strip's columns, and the master's, on a wide screen and a narrow one.
const WIDE: (u16, u16) = (12, 16);
const NARROW: (u16, u16) = (7, 9);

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
    let (strip_w, master_w) = if area.width >= 100 { WIDE } else { NARROW };
    let returns = nav.return_count().max(1) as u16;
    let tall = strip_w >= WIDE.0 && area.height >= TALL_FIXED + returns + TALL_METER;
    let fixed = if tall { TALL_FIXED } else { SHORT_FIXED };
    let sends_rows = if area.height >= fixed + returns + SHORT_METER { returns } else { 1 };
    // The master and the rule before it are pinned; the rest is strips a
    // column apart.
    let room = area.width.saturating_sub(master_w + 1);
    let fit = usize::from(room / (strip_w + 1)).max(1);
    Shape { strip_w, master_w, tall, sends_rows, fit }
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
    let scrolling: Vec<usize> = (0..nav.tracks.len()).filter(|&i| Some(i) != master).collect();
    let first = nav.mixer.first.min(scrolling.len().saturating_sub(shape.fit));
    let buf = frame.buffer_mut();
    let rule = Style::default().fg(theme::border_style().fg.unwrap_or(theme::dim_val())).bg(theme::bg_val());

    // The strips in sight, a column before each: the rule between the
    // tracks and the returns, a group's colour beside its tracks.
    let mut x = area.x;
    for &row in scrolling.iter().skip(first).take(shape.fit) {
        let starts_returns = nav.tracks[row].return_slot().is_some() && row > 0 && nav.tracks[row - 1].return_slot().is_none();
        if starts_returns {
            for y in area.y..area.bottom() {
                put_char(buf, x, y, '\u{2503}', rule);
            }
        }
        strip::render(buf, Rect::new(x + 1, area.y, shape.strip_w, area.height), nav, row, shape, hits);
        x += shape.strip_w + 1;
    }

    // The scroll cues, where strips are out of sight either side.
    let hidden_left = first;
    let hidden_right = scrolling.len().saturating_sub(first + shape.fit);
    let master_x = area.right() - shape.master_w;
    let cue = theme::amber_bright();
    if hidden_left > 0 {
        let words = format!("\u{25C2}{hidden_left}");
        put_str(buf, area.x, area.y, &words, cue);
        hits.add(Rect::new(area.x, area.y, words.chars().count() as u16, 1), Target::Mixer(MixHit::Scroll(false)));
    }
    // The master's rule, and the cue on it.
    for y in area.y..area.bottom() {
        put_char(buf, master_x - 1, y, '\u{2503}', rule);
    }
    if hidden_right > 0 {
        let words = format!("{hidden_right}\u{25B8}");
        let w = words.chars().count() as u16;
        put_str(buf, master_x - 1 - w, area.y, &words, cue);
        hits.add(Rect::new(master_x - 1 - w, area.y, w, 1), Target::Mixer(MixHit::Scroll(true)));
    }
    if let Some(row) = master {
        strip::render(buf, Rect::new(master_x, area.y, shape.master_w, area.height), nav, row, shape, hits);
    }
}
