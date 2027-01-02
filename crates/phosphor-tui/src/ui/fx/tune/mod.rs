//! UI rendering: Tune's panel — what it follows and how far the voice is
//! from its note, the note strip, the knobs, and the voice's pitch drawn
//! against the notes it may land on.
//!
//! ```text
//!  tun slot 1 · follows Dm7 · D dorian · 4.8 ms · speed 25 ms  (25 .. 400)
//!  notes  C  C#  D  D#  E  F  F# ...             ┌ the curve ─────────────┐
//!  A3 −18c  ─────────|──●──────                  │ D ─────────────        │
//!   ▸sound  natural          ▸key   follow       │ C# ·········           │
//!   ...                                          └────────────────────────┘
//! ```
//!
//! The rows are the controls in order and then the strip, one row that
//! is twelve notes: on it `h`/`l` walk the notes and Enter changes the one
//! under the cursor. The strip and the meter are [`strip`]; the curve,
//! in the terminal's dots and in a window's light, is [`curve`].

mod curve;
mod strip;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::state::FxInstance;
use phosphor_core::chord_vocab::KEY_SCALES;
use phosphor_dsp::fx::tune::{
    fixed_key, label, matches_sound, natural_param, note_rule, uses, NoteRule, PARAM_COUNT, PARAM_FLEX, PARAM_HUMANIZE, PARAM_KEY,
    PARAM_MIX, PARAM_NOTE_C, PARAM_RANGE, PARAM_REFERENCE, PARAM_SCALE, PARAM_SOUND, PARAM_SPEED, PARAM_VIBRATO, PARAM_WARBLE,
};
use phosphor_midi::note::NOTE_NAMES;

pub(super) use curve::picture;

/// The strip's row: the controls before it, one row a control.
pub(crate) const TUNE_ROW_NOTES: usize = PARAM_NOTE_C;
/// How many rows the panel has: the knobs and the strip.
pub(crate) const TUNE_ROWS: usize = TUNE_ROW_NOTES + 1;

/// Whether the cursor (a control's index, a note's on the strip) is on
/// the strip.
#[must_use]
pub(crate) fn tune_on_strip(band: usize) -> bool {
    (PARAM_NOTE_C..PARAM_COUNT).contains(&band)
}

/// The row the cursor is on: a note of the strip is the strip's row.
#[must_use]
pub(crate) fn tune_row(band: usize) -> usize {
    band.min(TUNE_ROW_NOTES)
}

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called.
pub(crate) fn tune_row_name(row: usize) -> &'static str {
    if row >= TUNE_ROW_NOTES {
        return "notes";
    }
    natural_param(row).map_or("", |p| p.name)
}

/// Why a greyed row will not turn.
pub(crate) fn tune_why_not() -> &'static str {
    "scale is a key of Tune's own \u{2014} turn key off follow to use it"
}

/// The delay the range adds, as the bottom bar and a plugin say theirs.
pub(crate) fn delay_words(nav: &NavState, params: &[f32]) -> String {
    let late = phosphor_app::fx::latency_of(phosphor_app::state::FxType::Tune, params, nav.sample_rate);
    phosphor_app::plugins::latency::words(late as u32, nav.sample_rate).unwrap_or_default()
}

/// The strip's overrides in a few words: the notes taken out, made free
/// or put in, or none.
fn notes_summary(params: &[f32]) -> String {
    let mut words: Vec<String> = Vec::new();
    for (rule, mark) in [(NoteRule::On, "+"), (NoteRule::Bypass, "~"), (NoteRule::Remove, "\u{2212}")] {
        let names: Vec<&str> = (0..12).filter(|&c| note_rule(params, c) == rule).map(|c| NOTE_NAMES[c]).collect();
        if !names.is_empty() {
            words.push(format!("{mark}{}", names.join(" ")));
        }
    }
    if words.is_empty() { "as followed".into() } else { words.join("  ") }
}

/// One row, in the unit a person reads it in.
pub(super) fn value(nav: &NavState, params: &[f32], row: usize) -> String {
    if row >= TUNE_ROW_NOTES {
        return notes_summary(params);
    }
    let v = at(params, row);
    if let Some(word) = label(row, v) {
        return match row {
            PARAM_SOUND if !matches_sound(params) => format!("{word} \u{00b7}edited"),
            PARAM_WARBLE if v >= 0.5 => "on \u{00b7} notes flip".into(),
            PARAM_RANGE => format!("{word} \u{00b7} {}", delay_words(nav, params)),
            _ => word.to_string(),
        };
    }
    match row {
        PARAM_KEY => match fixed_key(params) {
            None => "follow the song".into(),
            Some(tonic) => phosphor_app::chords::key_name(tonic).to_string(),
        },
        PARAM_SCALE if !uses(params, PARAM_SCALE) => "the song's".into(),
        PARAM_SCALE => match (v.round() as usize).checked_sub(1).and_then(|i| KEY_SCALES.get(i)) {
            Some((word, _)) => (*word).to_string(),
            None => "every note".into(),
        },
        PARAM_SPEED if v <= 0.0 => "0 ms \u{00b7} instant".into(),
        PARAM_SPEED => format!("{v:.0} ms"),
        PARAM_VIBRATO if v == 0.0 => "as sung".into(),
        PARAM_VIBRATO => format!("\u{00d7}{:.2} {}", 1.0 + v / 100.0, if v > 0.0 { "wider" } else { "steadier" }),
        PARAM_REFERENCE if (v - 440.0).abs() < 0.05 => "440 Hz".into(),
        PARAM_REFERENCE => format!("{v:.0} Hz \u{00b7} {:+.0} c", 1200.0 * (f64::from(v) / 440.0).log2()),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} tuned only".into(),
        PARAM_FLEX | PARAM_HUMANIZE | PARAM_MIX => format!("{v:.0}%"),
        _ => trim_number(v),
    }
}

/// The line that always survives: what Tune follows now and its delay;
/// then the row under the cursor in full and its travel.
fn readout(nav: &NavState, params: &[f32], row: usize, slot_index: usize) -> Line<'static> {
    let following = phosphor_app::fx::tune::following(params, &nav.chords, nav.playhead_ticks);
    let mut spans = vec![
        Span::styled(" tun ", theme::amber_bright().add_modifier(Modifier::BOLD)),
        Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
        Span::styled(format!("\u{00b7} {following} "), theme::muted()),
        Span::styled(format!("\u{00b7} {} \u{00b7} ", delay_words(nav, params)), theme::dim()),
        Span::styled(format!("{} ", tune_row_name(row)), theme::muted()),
        Span::styled(value(nav, params, row), theme::normal().add_modifier(Modifier::BOLD)),
    ];
    if !uses(params, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", tune_why_not()), theme::dim()));
    } else if let Some(info) = natural_param(row).filter(|_| row < TUNE_ROW_NOTES && label(row, 0.0).is_none() && row != PARAM_KEY && row != PARAM_SCALE) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

/// The panel: the readout, the strip and the meter over the knobs, and the
/// curve beside them where the pane is wide enough for both.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    let params = &slot.params;
    let row = tune_row(nav.clip_view.fx.band);
    // The strip on the second row, the list below it.
    frame.render_widget(Paragraph::new(fit_line(readout(nav, params, row, index), usize::from(area.width))), Rect { height: 1, ..area });
    if area.height < 2 {
        return;
    }
    strip::render(frame.buffer_mut(), Rect { y: area.y + 1, height: 1, ..area }, nav, slot, hits);
    let rest = Rect { y: area.y + 2, height: area.height.saturating_sub(2), ..area };
    if rest.height == 0 {
        return;
    }
    render_knob_list(
        frame,
        rest,
        nav,
        (slot, index),
        KnobList {
            readout: strip::meter(slot, usize::from(area.width)),
            count: TUNE_ROWS,
            split_rows: 8,
            width: 20,
            name: &tune_row_name,
            value: &|row| value(nav, params, row),
            live: &|row| uses(params, row),
            alarm: &|row| row == PARAM_SPEED && at(params, PARAM_SPEED) <= 0.0,
            picture: Some(&|buf, r, _hits| picture(buf, r, nav, slot, ink)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// The bottom bar on Tune's panel: on the strip the note's keys, else the
/// list's.
pub(crate) fn tune_hints(nav: &NavState) -> Vec<(&'static str, &'static str)> {
    if tune_on_strip(nav.clip_view.fx.band) {
        vec![("hl", "note"), ("enter", "on/free/out"), ("\u{232b}", "follow"), ("jk", "knob"), ("b", "byp"), ("esc", "back")]
    } else {
        vec![("jk", "knob"), ("hl", "turn"), ("n", "notes"), ("enter", "hold"), ("w", "sounds"), ("b", "byp"), ("esc", "back")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::tune::default_natural_params;

    /// The readings a player sees, every name within the six columns a row
    /// gives it.
    #[test]
    fn the_rows_read_what_they_mean() {
        let nav = NavState::new(Vec::new());
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&nav, &p, PARAM_SOUND), "natural");
        assert_eq!(value(&nav, &p, PARAM_KEY), "follow the song");
        assert_eq!(value(&nav, &p, PARAM_SCALE), "the song's");
        assert_eq!(value(&nav, &p, PARAM_SPEED), "25 ms");
        assert_eq!(value(&nav, &p, PARAM_VIBRATO), "as sung");
        assert_eq!(value(&nav, &p, PARAM_WARBLE), "off");
        assert_eq!(value(&nav, &p, PARAM_REFERENCE), "440 Hz");
        assert_eq!(value(&nav, &p, PARAM_MIX), "100% \u{00b7} tuned only");
        assert_eq!(value(&nav, &p, TUNE_ROW_NOTES), "as followed");
        p[PARAM_SPEED] = 0.0;
        assert_eq!(value(&nav, &p, PARAM_SOUND), "natural \u{00b7}edited");
        assert_eq!(value(&nav, &p, PARAM_SPEED), "0 ms \u{00b7} instant");
        p[PARAM_KEY] = 3.0;
        p[PARAM_SCALE] = 2.0;
        assert_eq!((value(&nav, &p, PARAM_KEY).as_str(), value(&nav, &p, PARAM_SCALE).as_str()), ("D", "minor"));
        p[PARAM_VIBRATO] = -60.0;
        assert_eq!(value(&nav, &p, PARAM_VIBRATO), "\u{00d7}0.40 steadier");
        p[PARAM_REFERENCE] = 432.0;
        assert_eq!(value(&nav, &p, PARAM_REFERENCE), "432 Hz \u{00b7} -32 c");
        p[PARAM_NOTE_C + 4] = 3.0;
        p[PARAM_NOTE_C + 6] = 2.0;
        assert_eq!(value(&nav, &p, TUNE_ROW_NOTES), "~F#  \u{2212}E");
        for row in 0..TUNE_ROWS {
            assert!(tune_row_name(row).len() <= 6, "{}", tune_row_name(row));
        }
        assert!(tune_on_strip(PARAM_NOTE_C + 11) && !tune_on_strip(PARAM_MIX) && !tune_on_strip(PARAM_COUNT));
    }
}
