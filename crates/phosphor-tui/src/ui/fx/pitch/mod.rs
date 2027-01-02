//! UI rendering: the pitch shifter's panel, and its picture — the pitch
//! strip, an octave and a semitone either side of the note, with the note
//! as it goes in, where the controls send it, and where the glide has got
//! to.
//!
//! Where there is room the panel is a front panel ([`panel`]): the sound and
//! the mode across the top with the delay the mode adds, the strip, and the
//! controls in boxes — the pitch, the harmonizer's three, the output. Where
//! there is not, it is the house column of knobs. Both read every control
//! the same way, and both name what the shift does in the player's words:
//! the key a song in C major lands in, or the interval when the shifted
//! copy sits beside the original.

mod panel;
mod strip;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::chords::SongKey;
use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::pitch::{
    label, matches_sound, mode_of, natural_param, uses, Mode, PARAM_CENTS, PARAM_COUNT, PARAM_DELAY, PARAM_DETUNE,
    PARAM_FEEDBACK, PARAM_FORMANT, PARAM_GLIDE, PARAM_MIX, PARAM_SEMI, PARAM_SOUND,
};

pub(super) use strip::{picture, picture_held};

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// Why a greyed row will not turn, said the way the delay says it.
pub(crate) fn pitch_why_not(control: usize) -> &'static str {
    match control {
        PARAM_FORMANT => "formant is clean's \u{2014} mode clean to use it",
        PARAM_FEEDBACK => "feedbk is the harmonizer's \u{2014} mode harmonizer to use it",
        PARAM_DELAY => "delay is the harmonizer's \u{2014} mode harmonizer to use it",
        _ => "detune is the harmonizer's \u{2014} mode harmonizer to use it",
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(PARAM_COUNT - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, params, cursor, index, true),
            count: PARAM_COUNT,
            split_rows: 10,
            width: 19,
            name: &|control| natural_param(control).map_or("", |p| p.name),
            value: &|control| value(params, control),
            live: &|control| uses(params, control),
            alarm: &|_| false,
            picture: Some(&|buf, r, hits| picture_held(buf, r, slot, ink, hits)),
            meter: None,
            order: ListOrder::PLAIN,
        },
        hits,
    );
}

/// One control, in the unit a person reads it in, and what it means.
pub(super) fn value(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    if let Some(word) = label(control, v) {
        return if control == PARAM_SOUND && !matches_sound(params) { format!("{word} \u{00b7}edited") } else { word.to_string() };
    }
    match control {
        PARAM_SEMI if v == 0.0 => "0 st \u{00b7} unison".into(),
        PARAM_SEMI => format!("{v:+.0} st \u{00b7} {}", interval(v.round() as i32)),
        PARAM_CENTS if v == 0.0 => "0 c".into(),
        PARAM_CENTS => format!("{v:+.0} c"),
        PARAM_GLIDE => seconds(v),
        PARAM_DELAY => format!("{v:.0} ms"),
        PARAM_DETUNE if v == 0.0 => "off".into(),
        PARAM_DETUNE => format!("\u{00b1}{v:.0} c"),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        PARAM_FEEDBACK | PARAM_MIX => format!("{v:.0}%"),
        _ => trim_number(v),
    }
}

/// A knob's value in the six cells a ring's gap has.
pub(super) fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_SEMI if v == 0.0 => "0st".into(),
        PARAM_SEMI => format!("{v:+.0}st"),
        PARAM_CENTS if v == 0.0 => "0c".into(),
        PARAM_CENTS => format!("{v:+.0}c"),
        PARAM_GLIDE if v >= 1000.0 => format!("{:.1}s", v / 1000.0),
        PARAM_GLIDE | PARAM_DELAY => format!("{v:.0}ms"),
        PARAM_DETUNE if v == 0.0 => "off".into(),
        PARAM_DETUNE => format!("\u{00b1}{v:.0}c"),
        _ => format!("{v:.0}%"),
    }
}

/// A time the way a person reads it: milliseconds under a second.
fn seconds(ms: f32) -> String {
    if ms >= 1000.0 { format!("{:.1} s", ms / 1000.0) } else { format!("{ms:.0} ms") }
}

/// What a shift of `semitones` is called, up or down.
fn interval(semitones: i32) -> String {
    const NAMES: [&str; 13] = [
        "unison", "semitone", "whole tone", "minor third", "major third", "fourth", "tritone", "fifth", "minor sixth",
        "major sixth", "minor seventh", "major seventh", "octave",
    ];
    let name = NAMES[semitones.unsigned_abs().min(12) as usize];
    match semitones.signum() {
        0 => name.to_string(),
        1 => format!("{name} up"),
        _ => format!("{name} down"),
    }
}

/// What the shift does, in the player's words: with the song in a key and
/// the shifted signal all there is, the key it lands in — `C major → E♭
/// major` — and otherwise, the shifted copy sitting beside the original,
/// the interval between them.
pub(super) fn landing(nav: &NavState, params: &[f32]) -> String {
    let semitones = at(params, PARAM_SEMI).round() as i32;
    let beside = at(params, PARAM_MIX) < 100.0 || (mode_of(params) == Mode::Harmonizer && at(params, PARAM_FEEDBACK) > 0.0);
    match nav.chords.key() {
        Some(key) if !beside && semitones != 0 => {
            let landed = SongKey { tonic: (i32::from(key.tonic) + semitones).rem_euclid(12) as u8, scale: key.scale };
            format!("{} \u{2192} {}", key.name(), landed.name())
        }
        _ => interval(semitones),
    }
}

/// The whole shift, semitones and cents: `+3 st`, `+3 st +20 c`.
pub(super) fn shift_words(params: &[f32]) -> String {
    let (semi, cents) = (at(params, PARAM_SEMI), at(params, PARAM_CENTS));
    match (semi == 0.0, cents == 0.0) {
        (true, true) => "0 st".into(),
        (false, true) => format!("{semi:+.0} st"),
        (true, false) => format!("{cents:+.0} c"),
        (false, false) => format!("{semi:+.0} st {cents:+.0} c"),
    }
}

/// The delay the mode adds, as the bottom bar and a plugin say theirs.
pub(super) fn delay_words(nav: &NavState, params: &[f32]) -> String {
    let late = phosphor_app::fx::latency_of(phosphor_app::state::FxType::PitchShifter, params, nav.sample_rate);
    phosphor_app::plugins::latency::words(late as u32, nav.sample_rate).unwrap_or_default()
}

/// The line that always survives: in the list, the shift and what it does
/// and the delay (the front panel's title says those); then the knob under
/// the cursor in full and its travel.
fn readout(nav: &NavState, params: &[f32], control: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" pit ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} \u{00b7} {} ", shift_words(params), landing(nav, params)), theme::muted()),
            Span::styled(format!("\u{00b7} {} ", delay_words(nav, params)), theme::dim()),
        ]);
    }
    let Some(info) = natural_param(control) else {
        return Line::from(spans);
    };
    spans.push(Span::styled(format!("{} {} ", if summary { "\u{00b7}" } else { "" }, info.name), theme::muted()));
    spans.push(Span::styled(value(params, control), theme::normal().add_modifier(Modifier::BOLD)));
    if label(control, 0.0).is_none() {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

/// Where the glide has the pitch now, in semitones, from the meter the
/// effect publishes to; the controls' own shift where it has said nothing.
fn shift_now(slot: &FxInstance) -> f64 {
    let set = f64::from(at(&slot.params, PARAM_SEMI)) + f64::from(at(&slot.params, PARAM_CENTS)) / 100.0;
    slot.gr.as_ref().and_then(|m| m.position()).map_or(set, f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::pitch::{default_natural_params, PARAM_MODE};

    /// The readings a player sees, and the words for what a shift does.
    #[test]
    fn the_rows_read_what_they_mean() {
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&p, PARAM_SOUND), "plain");
        assert_eq!(value(&p, PARAM_SEMI), "0 st \u{00b7} unison");
        assert_eq!(value(&p, PARAM_MIX), "100% \u{00b7} wet only");
        p[PARAM_SEMI] = 3.0;
        assert_eq!(value(&p, PARAM_SOUND), "plain \u{00b7}edited");
        assert_eq!(value(&p, PARAM_SEMI), "+3 st \u{00b7} minor third up");
        assert_eq!(short(&p, PARAM_SEMI), "+3st");
        assert_eq!(shift_words(&p), "+3 st");
        p[PARAM_CENTS] = 20.0;
        assert_eq!(shift_words(&p), "+3 st +20 c");
        p[PARAM_SEMI] = 0.0;
        assert_eq!(shift_words(&p), "+20 c");
        p[PARAM_CENTS] = 0.0;
        assert_eq!(shift_words(&p), "0 st");
        p[PARAM_GLIDE] = 2000.0;
        assert_eq!((value(&p, PARAM_GLIDE).as_str(), short(&p, PARAM_GLIDE).as_str()), ("2.0 s", "2.0s"));
        assert_eq!(interval(-12), "octave down");
        assert_eq!(interval(7), "fifth up");
        p[PARAM_MODE] = 0.0;
        assert!(!uses(&p, PARAM_FEEDBACK) && !uses(&p, PARAM_FORMANT));
        p[PARAM_MODE] = 2.0;
        assert!(uses(&p, PARAM_FORMANT));
    }
}
