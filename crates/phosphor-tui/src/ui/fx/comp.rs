//! The compressor's panel and face.
//!
//! # The picture
//!
//! The transfer curve — input across, output up — drawn from the
//! compressor's own static curve, with the level its detector is hearing
//! riding it as a dot; beside it the gain it is taking off now, and under it
//! what it has taken off over the last few seconds. The curve says what the
//! settings ask for, the meter and the trail say what the ballistics did
//! with it, which is the half a curve alone cannot show.
//!
//! The dot is the detector's own level, reported by the audio thread with
//! the meter's ballistics, so it sits where the compressor is working rather
//! than where a level worked back from the reduction would put it — the two
//! part company in every attack and release, which is when a player is
//! watching. Under the threshold and doing nothing, there is no dot.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

use phosphor_core::fx::GrMeter;
use phosphor_dsp::fx::compressor::{
    auto_makeup_for, auto_release_of, character_name, matches_character, natural_param as comp_param,
    ratio_label, sense_of, uses as comp_param_uses, AutoRelease, PARAM_ATTACK_MS,
    PARAM_AUTO_MAKEUP, PARAM_AUTO_RELEASE, PARAM_CHARACTER, PARAM_COUNT as COMP_PARAMS, PARAM_KNEE_DB,
    PARAM_MAKEUP_DB, PARAM_MIX as COMP_MIX, PARAM_RATIO, PARAM_RELEASE_MS, PARAM_SC_HPF_HZ, PARAM_SENSE,
    PARAM_THRESHOLD_DB, SC_HPF_MIN_HZ,
};

use crate::ui::kit::meter::{meter_h, Level};
use crate::ui::kit::pictures::fx::{gr_history, transfer};
use crate::ui::kit::put_str;
use crate::ui::meters::{gr_meter_spans, GR_PANEL_WIDTH, GR_SPAN_DB};

/// The two rows on the compressor's panel that are not controls on the
/// effect: which track feeds the detector, and whether that signal is being
/// monitored in place of the track's own output.
///
/// They are drawn here because this is where a player looks for them, and
/// they are not parameters because neither one is the compressor's business:
/// the key is routing that the mixer resolves from a stored track identity
/// every block, and monitoring the key replaces the whole track's output,
/// which a slot cannot do.
pub(crate) const COMP_ROW_KEY: usize = COMP_PARAMS;
pub(crate) const COMP_ROW_KEY_LISTEN: usize = COMP_PARAMS + 1;

/// How many rows the panel has: the twelve controls plus those two.
pub(crate) const COMP_ROWS: usize = COMP_PARAMS + 2;

/// The order the rows are drawn and walked in: the compressor's own
/// controls, then the sidechain under its heading — where the key comes
/// from, the switch that plays it, and the filter on it.
const COMP_ORDER: [usize; COMP_ROWS] =
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, COMP_ROW_KEY, COMP_ROW_KEY_LISTEN, PARAM_SC_HPF_HZ];

/// Where the sidechain heading goes: over the key source.
const SIDECHAIN_AT: usize = COMP_PARAMS - 1;

/// The panel's rows in the order they are drawn, under the sidechain
/// heading.
pub(crate) const COMP_LIST_ORDER: ListOrder<'static> =
    ListOrder { rows: &COMP_ORDER, section: Some((SIDECHAIN_AT, "sidechain")) };

/// What a row is called.
#[must_use]
pub(crate) fn comp_row_name(row: usize) -> &'static str {
    match row {
        COMP_ROW_KEY => "source",
        COMP_ROW_KEY_LISTEN => "listen",
        PARAM_SC_HPF_HZ => "sc hpf",
        _ => comp_param(row).map_or("", |p| p.name),
    }
}

/// What the sidechain is, in the words the readout and the help use.
const SIDECHAIN_WORDS: &str = "another sound turns this one down \u{2014} the classic pumping";

/// Whether a row does anything at these settings.
///
/// Three of them are conditional, and all three grey out rather than
/// disappearing — a control that vanished when a switch moved would make the
/// list jump under the cursor.
///
/// * `makeup` while `mkauto` is on, and `releas` while the automatic release
///   is running: an automatic has taken the control over. **Turning a greyed
///   control takes it back** — the key handler switches the automatic off and
///   seeds the knob with the value it was already producing, so the control
///   never jumps and nothing on this panel is ever simply dead.
/// * `key` and `klistn` on a bus or on the master: those strips are not
///   tracks, they have no place in the track list, and there is nothing for a
///   key to name.
#[must_use]
pub(crate) fn comp_row_live(nav: &NavState, params: &[f32], row: usize) -> bool {
    match row {
        // A loop's compressor hears the loop: there is no track to key it.
        COMP_ROW_KEY | COMP_ROW_KEY_LISTEN => {
            nav.loop_fx().is_none()
                && nav.current_track().is_some_and(|t| t.kind == TrackKind::Instrument || t.kind == TrackKind::Audio)
        }
        _ => comp_param_uses(params, row),
    }
}

/// Why a greyed row is greyed, in the words a player would use.
#[must_use]
pub(crate) fn comp_why_not(nav: &NavState, row: usize) -> &'static str {
    match row {
        PARAM_MAKEUP_DB => "the automatic makeup has it \u{2014} turn it to take it back",
        PARAM_RELEASE_MS => "the automatic release has it \u{2014} turn it to take it back",
        _ if nav.loop_fx().is_some() => "a loop keys off itself",
        _ => "a bus can't be sidechained \u{2014} put it on a track",
    }
}

/// The key this strip is running, as a phrase: `off`, `Drums`,
/// `Drums · kick`.
///
/// A deleted key track reads `Kick (missing)` rather than a bare `(missing)`:
/// the mixer has already fallen back to the track's own sound for this
/// block, and the player needs to know *which* track went so they can put
/// it back or point the key somewhere else. See
/// [`phosphor_app::sidechain::label`].
#[must_use]
pub(crate) fn comp_key_label(nav: &NavState) -> String {
    if nav.loop_fx().is_some() {
        return "off".to_string();
    }
    phosphor_app::sidechain::label(nav, nav.track_cursor)
}

/// One row, in the unit a person reads it in.
#[must_use]
pub(crate) fn comp_value(nav: &NavState, params: &[f32], row: usize) -> String {
    let at = |index: usize| params.get(index).copied().unwrap_or(0.0);
    match row {
        PARAM_CHARACTER => {
            // The selector names a character; the moment a control moves off
            // it, it says so. A selector that keeps naming a preset after the
            // preset has been dialled away from is a selector that lies.
            if matches_character(params) {
                character_name(params).to_string()
            } else {
                format!("{} \u{00b7}edited", character_name(params))
            }
        }
        PARAM_THRESHOLD_DB => format!("{:.1} dB", at(row)),
        PARAM_RATIO => ratio_label(at(row)),
        PARAM_KNEE_DB => {
            if at(row) <= 0.0 {
                "0 dB  hard".to_string()
            } else {
                format!("{:.0} dB  soft", at(row))
            }
        }
        PARAM_ATTACK_MS => {
            let ms = at(row);
            if ms < 1.0 {
                format!("{ms:.2} ms")
            } else {
                format!("{ms:.1} ms")
            }
        }
        PARAM_RELEASE_MS => {
            if auto_release_of(params) == AutoRelease::Off {
                let ms = at(row);
                if ms >= 1000.0 {
                    format!("{:.2} s", f64::from(ms) / 1000.0)
                } else {
                    format!("{ms:.0} ms")
                }
            } else {
                // The automatic owns it. Saying which two time constants are
                // in force is worth more than showing a number that is not.
                "\u{2014} automatic".to_string()
            }
        }
        PARAM_AUTO_RELEASE => match auto_release_of(params) {
            AutoRelease::Off => "off".to_string(),
            AutoRelease::Auto => "auto  100ms/12s".to_string(),
            AutoRelease::Auto2 => "auto 2  50ms/6s".to_string(),
        },
        PARAM_MAKEUP_DB => {
            if at(PARAM_AUTO_MAKEUP) >= 0.5 {
                let db = auto_makeup_for(f64::from(at(PARAM_THRESHOLD_DB)), f64::from(at(PARAM_RATIO)) / 100.0);
                format!("{db:+.1} dB  auto")
            } else {
                format!("{:+.1} dB", at(row))
            }
        }
        PARAM_AUTO_MAKEUP => if at(row) >= 0.5 { "on" } else { "off" }.to_string(),
        COMP_MIX => {
            let mix = at(row);
            if mix >= 99.95 {
                "100%".to_string()
            } else {
                format!("{mix:.0}%  parallel")
            }
        }
        PARAM_SENSE => sense_of(params).label().to_string(),
        PARAM_SC_HPF_HZ => {
            if at(row) < SC_HPF_MIN_HZ {
                "off".to_string()
            } else {
                format!("{} Hz", hz_label(at(row)))
            }
        }
        COMP_ROW_KEY => comp_key_label(nav),
        COMP_ROW_KEY_LISTEN => {
            if listening(nav) { "LISTENING".to_string() } else { "off".to_string() }
        }
        _ => format!("{:.2}", at(row)),
    }
}

/// Whether the cursor track's key is being monitored in place of its own
/// output: the one row on this panel that changes what comes out of the
/// speakers, drawn in the warning colour for the same reason the record
/// light is.
fn listening(nav: &NavState) -> bool {
    nav.loop_fx().is_none() && nav.current_track().and_then(|t| t.mixer_id).is_some_and(|id| nav.key_listen == Some(id))
}

/// The line that always survives: what the row under the cursor is, in full,
/// with its travel — and what the compressor is doing overall.
fn comp_readout(nav: &NavState, params: &[f32], row: usize, slot_index: usize) -> Line<'static> {
    let mut spans = vec![
        Span::styled(" cmp ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(
            format!(
                "\u{00b7} {} {} \u{00b7} latency 0 ",
                ratio_label(params.get(PARAM_RATIO).copied().unwrap_or(0.0)),
                sense_of(params).label(),
            ),
            theme::muted(),
        ),
    ];
    spans.push(Span::styled(format!("\u{00b7} {} ", comp_row_name(row)), theme::muted()));
    spans.push(Span::styled(comp_value(nav, params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if !comp_row_live(nav, params, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", comp_why_not(nav, row)), theme::dim()));
    } else if matches!(row, COMP_ROW_KEY | COMP_ROW_KEY_LISTEN) {
        // What a sidechain is, said where a player meets it: the source
        // row is where the question "what does this do?" gets asked.
        let words = if row == COMP_ROW_KEY {
            format!("  \u{2014} {SIDECHAIN_WORDS} \u{b7} enter picks")
        } else {
            "  \u{2014} hear the key alone \u{b7} enter".to_string()
        };
        spans.push(Span::styled(words, theme::dim()));
    } else if let Some(info) = comp_param(row) {
        // The ratio's travel is a percentage of full limiting, and nobody
        // wants to read that: the two ends of the knob are what it means.
        let travel = if row == PARAM_RATIO {
            "  (1.0:1 .. \u{221e}:1)".to_string()
        } else {
            format!("  ({} .. {})", trim_number(info.min), trim_number(info.max))
        };
        spans.push(Span::styled(travel, theme::dim()));
    }
    Line::from(spans)
}

// ── The gain it has taken off ──

/// How often the trail takes a reading, and how many it keeps: a reading a
/// dot column, about six seconds of them.
const TRAIL_STEP: Duration = Duration::from_millis(25);
const TRAIL_LEN: usize = 256;

/// The last few seconds of one compressor's gain reduction, read off its
/// meter as the panel is drawn. Kept on the drawing thread and nowhere
/// else: it is a view of the meter, not anything the song holds.
struct Trail {
    /// Which meter it is reading; another one starts it afresh.
    meter: usize,
    readings: [f32; TRAIL_LEN],
    head: usize,
    len: usize,
    last: Option<Instant>,
}

thread_local! {
    static TRAIL: RefCell<Trail> =
        const { RefCell::new(Trail { meter: 0, readings: [0.0; TRAIL_LEN], head: 0, len: 0, last: None }) };
}

impl Trail {
    /// Take the readings owed since the last frame, one a step.
    fn read(&mut self, meter: &Arc<GrMeter>, now: Instant) {
        let id = Arc::as_ptr(meter) as usize;
        if id != self.meter {
            *self = Trail { meter: id, readings: [0.0; TRAIL_LEN], head: 0, len: 0, last: None };
        }
        let owed = self.last.map_or(1, |last| (now.saturating_duration_since(last).as_millis() / TRAIL_STEP.as_millis()) as usize);
        if owed == 0 {
            return;
        }
        let reduction = -meter.current_db();
        for _ in 0..owed.min(TRAIL_LEN) {
            self.readings[self.head] = reduction;
            self.head = (self.head + 1) % TRAIL_LEN;
            self.len = (self.len + 1).min(TRAIL_LEN);
        }
        self.last = Some(now);
    }

    /// Oldest first.
    fn iter(&self) -> impl ExactSizeIterator<Item = f32> + '_ {
        let start = (self.head + TRAIL_LEN - self.len) % TRAIL_LEN;
        (0..self.len).map(move |i| self.readings[(start + i) % TRAIL_LEN])
    }
}

/// The detector's level where the dot should go: none from a compressor
/// under its threshold and taking nothing off.
fn dot(params: &[f32], meter: &GrMeter) -> Option<f32> {
    let input = meter.input_db()?;
    let threshold = params.get(PARAM_THRESHOLD_DB).copied().unwrap_or(0.0);
    (input >= threshold || meter.current_db() <= -0.5).then_some(input)
}

/// The compressor drawn small: its curve and the dot.
pub(super) fn thumb(buf: &mut Buffer, area: Rect, fx: &FxInstance, ink: Color) {
    let input = fx.gr.as_deref().and_then(|m| dot(&fx.params, m));
    transfer(buf, area, &fx.params, input, ink, false);
}

/// The whole picture: the curve with its dot on the left, square where the
/// room allows; beside it the reduction now and the levels in and out; under
/// those the trail.
fn picture(buf: &mut Buffer, area: Rect, fx: &FxInstance, ink: Color, hot: bool) {
    if area.width < 12 || area.height < 4 {
        return;
    }
    let params = &fx.params;
    let input = fx.gr.as_deref().and_then(|m| dot(params, m));
    // A cell is about twice as tall as it is wide, so twice the rows across
    // makes the curve's 1:1 line run at 45°.
    let curve_w = (area.height * 2 + 4).min(area.width / 2);
    transfer(buf, Rect { width: curve_w, ..area }, params, input, ink, hot);
    let x = area.x + curve_w + 2;
    let w = area.right().saturating_sub(x);
    let Some(meter) = fx.gr.as_ref().filter(|_| w >= 16) else { return };
    let (current, peak) = meter.get();
    let bar = w.saturating_sub(12).min(32);
    let row = |buf: &mut Buffer, y: u16, label: &str, db: f32, peak_db: f32, value: String| {
        put_str(buf, x, y, label, theme::muted());
        meter_h(buf, x + 4, y, bar, Level { db, peak_db, clipped: false }, theme::bg_val());
        put_str(buf, x + 5 + bar, y, &value, theme::bright());
    };
    let mut y = area.y;
    put_str(buf, x, y, "GR", theme::muted());
    // Reduction as the meter's own bar: nothing taken off is an empty bar,
    // the whole span of the scale a full one, the gradient warming as it
    // works harder.
    let fill = |db: f32| crate::ui::kit::meter::FLOOR_DB * (1.0 - (-db / GR_SPAN_DB).clamp(0.0, 1.0));
    meter_h(buf, x + 4, y, bar, Level { db: fill(current), peak_db: fill(peak), clipped: false }, theme::bg_val());
    put_str(buf, x + 5 + bar, y, &format!("{current:.1} dB"), Style::default().fg(theme::glow().meter_mid).bg(theme::bg_val()).add_modifier(Modifier::BOLD));
    y += 2;
    // What the detector hears: the dot's level, as a meter.
    if let Some(level) = meter.input_db().filter(|_| y < area.bottom()) {
        row(buf, y, "in", level, level, format!("{level:.1}"));
        y += 2;
    }
    if y + 2 <= area.bottom() {
        let trail_rows = (area.bottom() - y - 1).min(6);
        let trail_area = Rect::new(x, y + 1, w, trail_rows);
        let seconds = f64::from(trail_area.width) * 2.0 * TRAIL_STEP.as_secs_f64();
        put_str(buf, x, y, &format!("gain reduction \u{00b7} last {seconds:.0} s"), theme::muted());
        TRAIL.with(|t| {
            let mut t = t.borrow_mut();
            t.read(meter, Instant::now());
            gr_history(buf, trail_area, t.iter(), GR_SPAN_DB);
        });
    }
}

/// The compressor's fourteen rows as a column of knobs, the picture beside.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(COMP_ROWS - 1);
    let draw = |buf: &mut Buffer, r: Rect| picture(buf, r, slot, ink, false);
    // The meter, live off the audio thread's atomics, on the line under the
    // readout: the whole point of looking at a compressor, so it stays when
    // the picture has gone for want of room.
    let (current, peak) = slot.gr.as_ref().map_or((0.0, 0.0), |m| m.get());
    let mut meter = vec![Span::styled("  ", theme::bg())];
    meter.extend(gr_meter_spans("gr", current, peak, GR_PANEL_WIDTH));
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: comp_readout(nav, params, cursor, index),
            count: COMP_ROWS,
            split_rows: 10,
            width: 17,
            name: &comp_row_name,
            value: &|row| comp_value(nav, params, row),
            live: &|row| comp_row_live(nav, params, row),
            alarm: &|row| row == COMP_ROW_KEY_LISTEN && listening(nav),
            picture: Some(&draw),
            meter: Some(Line::from(meter)),
            order: COMP_LIST_ORDER,
        },
        hits,
    );
}

/// The compressor's face: the picture, and its rows on two pages.
pub(super) fn render_face(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let draw = |buf: &mut Buffer, r: Rect| picture(buf, r, slot, ink, false);
    render_list_face(
        frame,
        area,
        nav,
        ink,
        ListFace {
            title: format!(
                "Comp \u{00B7} {}{}",
                comp_value(nav, params, PARAM_CHARACTER),
                if slot.bypass { " \u{00B7} bypassed" } else { "" }
            ),
            pages: &["MAIN", "MORE"],
            count: COMP_ROWS,
            name: &comp_row_name,
            value: &|row| comp_value(nav, params, row),
            live: &|row| comp_row_live(nav, params, row),
            position: &|row| match row {
                COMP_ROW_KEY => (0.0, false),
                COMP_ROW_KEY_LISTEN => (if listening(nav) { 1.0 } else { 0.0 }, false),
                _ => comp_param(row).map_or((0.0, false), |p| natural_position(params.get(row).copied().unwrap_or(0.0), p.min, p.max)),
            },
            picture: &draw,
            order: COMP_LIST_ORDER,
        },
        hits,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trail takes one reading a step, however often it is drawn, keeps
    /// the newest, and starts afresh on another compressor.
    #[test]
    fn the_trail_reads_on_time_not_on_frames() {
        let meter = Arc::new(GrMeter::new());
        let mut trail = Trail { meter: 0, readings: [0.0; TRAIL_LEN], head: 0, len: 0, last: None };
        let t0 = Instant::now();
        trail.read(&meter, t0);
        trail.read(&meter, t0 + Duration::from_millis(5));
        assert_eq!(trail.len, 1, "a frame inside a step took a reading");
        trail.read(&meter, t0 + TRAIL_STEP * 4);
        assert_eq!(trail.len, 5);
        trail.read(&meter, t0 + TRAIL_STEP * 4000);
        assert_eq!(trail.iter().len(), TRAIL_LEN);
        let other = Arc::new(GrMeter::new());
        trail.read(&other, t0);
        assert_eq!(trail.len, 1, "another compressor's trail carried on from this one's");
    }
}
