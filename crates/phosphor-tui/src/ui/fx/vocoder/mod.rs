//! UI rendering: the vocoder's panel, and its picture — a bar a band, the
//! voice's level bright over the carrier's dim, the consonants in amber
//! and a held voice in the cool colour.
//!
//! Where there is room the panel is a front panel ([`panel`]): the sound
//! and the carrier across the top with where the voice and the carrier
//! come from, the bands, and the controls in boxes — the voice, the bands,
//! the tone, the output. Where there is not, it is the house column of
//! knobs beside the bands. Both read every control the same way.
//!
//! One row is not a parameter: where the slot's key comes from. On a synth
//! track the key is the voice (`voice  Vocal 1`); on the mic's own track,
//! with the carrier set to `track`, it is the carrier (`source  Synth`).
//! Enter on it opens the list of tracks, as the compressor's source row
//! does.

mod bands;
mod panel;

use super::{render_knob_list, trim_number, KnobList};
use super::*;

use phosphor_app::sidechain::KeyAt;
use phosphor_app::state::FxInstance;
use phosphor_dsp::fx::vocoder::{
    carrier_of, label, matches_sound, natural_param, role_of, uses, Carrier, Role, PARAM_ATTACK_MS, PARAM_BANDS,
    PARAM_CARRIER, PARAM_CHORUS, PARAM_COUNT, PARAM_EVEN, PARAM_FORMANT, PARAM_GATE_DB, PARAM_HIGH_HZ, PARAM_HISS,
    PARAM_HOLD, PARAM_LOW_HZ, PARAM_MIX, PARAM_NOISE, PARAM_NOTE, PARAM_OUT_DB, PARAM_RELEASE_MS, PARAM_SIBILANCE,
    PARAM_SIB_GATE, PARAM_SOUND, PARAM_SPREAD, PARAM_VOICE, PARAM_VOICE_DB, PARAM_WIDTH, VOICE_OFF_DB,
};

pub(super) use bands::picture;

/// The row that picks the slot's key: the voice, or on the mic's own
/// track the carrier.
pub(crate) const VOC_ROW_KEY: usize = PARAM_COUNT;

/// How many rows the panel has: the controls and the key.
pub(crate) const VOC_ROWS: usize = PARAM_COUNT + 1;

/// The order the rows are drawn and walked in: the front panel's reading
/// order — the two switches in the title, then each box's knobs before its
/// switches, box by box from the left. The list reads the same way.
const VOC_ORDER: [usize; VOC_ROWS] = [
    PARAM_SOUND,
    PARAM_CARRIER,
    PARAM_GATE_DB,
    PARAM_ATTACK_MS,
    PARAM_RELEASE_MS,
    PARAM_HOLD,
    PARAM_VOICE,
    VOC_ROW_KEY,
    PARAM_LOW_HZ,
    PARAM_HIGH_HZ,
    PARAM_WIDTH,
    PARAM_FORMANT,
    PARAM_BANDS,
    PARAM_EVEN,
    PARAM_NOISE,
    PARAM_HISS,
    PARAM_SIBILANCE,
    PARAM_NOTE,
    PARAM_SIB_GATE,
    PARAM_VOICE_DB,
    PARAM_MIX,
    PARAM_OUT_DB,
    PARAM_SPREAD,
    PARAM_CHORUS,
];

/// The panel's rows in the order they are drawn and walked.
pub(crate) const VOC_LIST_ORDER: ListOrder<'static> = ListOrder { rows: &VOC_ORDER, section: None };

fn at(params: &[f32], control: usize) -> f32 {
    params.get(control).copied().or_else(|| natural_param(control).map(|p| p.default)).unwrap_or(0.0)
}

/// What a row is called. The key row is named for what it brings: the
/// voice, or the carrier's source.
pub(crate) fn voc_row_name(params: &[f32], row: usize) -> &'static str {
    match row {
        VOC_ROW_KEY if role_of(params) == Role::Track => "source",
        VOC_ROW_KEY => "voice",
        // The role switch says whose sound the voice is.
        PARAM_VOICE => "sings",
        _ => natural_param(row).map_or("", |p| p.name),
    }
}

/// Whether the slot's key is heard at these settings: always as the
/// voice; as the carrier only when the carrier is a track.
fn key_used(params: &[f32]) -> bool {
    role_of(params) == Role::Key || carrier_of(params) == Carrier::Track
}

/// Whether a row does anything here: the controls by the engine's rule,
/// the key row where a track can be named and the key is heard.
pub(crate) fn voc_row_live(nav: &NavState, params: &[f32], row: usize) -> bool {
    match row {
        VOC_ROW_KEY => {
            key_used(params)
                && nav.loop_fx().is_none()
                && nav.current_track().is_some_and(phosphor_app::sidechain::keys)
        }
        _ => uses(params, row),
    }
}

/// Why a greyed row will not turn, said the way the others say it.
pub(crate) fn voc_why_not(nav: &NavState, params: &[f32], row: usize) -> &'static str {
    match row {
        PARAM_NOTE => "note tunes the robot \u{2014} carr robot to use it",
        PARAM_SIB_GATE => "sgate gates a track carrier \u{2014} carr track to use it",
        _ if nav.loop_fx().is_some() => "a loop has no other track to key it",
        _ if !key_used(params) => "the carrier is built in \u{2014} carr track to key one",
        _ => "a bus can't be keyed \u{2014} put it on a track",
    }
}

/// The key the slot runs, as its row reads it.
fn key_words(nav: &NavState) -> String {
    match KeyAt::panel(nav).map(|at| phosphor_app::sidechain::label(nav, at)) {
        Some(label) if label != "off" => label,
        Some(_) => "none \u{00b7} enter picks".into(),
        None => "this loop".into(),
    }
}

/// Where the voice and the carrier come from, in a player's words:
/// `voice: Vocal 1 ▸ carrier: this track`.
pub(super) fn signal_words(nav: &NavState, params: &[f32]) -> String {
    let key = || match KeyAt::panel(nav).map(|at| phosphor_app::sidechain::label(nav, at)) {
        Some(label) if label != "off" => label,
        _ => "none".into(),
    };
    let carrier = carrier_of(params);
    let carrier_words = |own: &str| if carrier == Carrier::Track { own.to_string() } else { value(nav, params, PARAM_CARRIER) };
    match role_of(params) {
        Role::Key => format!("voice: {} \u{25B8} carrier: {}", key(), carrier_words("this track")),
        Role::Track => format!("voice: this track \u{25B8} carrier: {}", carrier_words(&key())),
    }
}

/// The bottom bar on the vocoder's panel: on the key row, the list Enter
/// opens; anywhere, `f` the hold.
pub(crate) fn vocoder_hints(nav: &NavState) -> Vec<(&'static str, &'static str)> {
    let live = nav.clip_view.fx.slot.and_then(|s| nav.fx_chain_here().get(s)).is_some_and(|fx| voc_row_live(nav, &fx.params, VOC_ROW_KEY));
    if nav.clip_view.fx.band == VOC_ROW_KEY && live {
        return vec![("enter", "pick"), ("hl", "step"), ("jk", "knob"), ("f", "hold voice"), ("b", "byp"), ("esc", "back")];
    }
    vec![("jk", "knob"), ("hl", "turn"), ("H/L", "stride"), ("enter", "hold"), ("f", "hold voice"), ("~", "lfo"), ("b", "byp"), ("esc", "back")]
}

/// One row, in the unit a person reads it in.
pub(crate) fn value(nav: &NavState, params: &[f32], row: usize) -> String {
    if row == VOC_ROW_KEY {
        return key_words(nav);
    }
    let v = at(params, row);
    match row {
        PARAM_SOUND if !matches_sound(params) => format!("{} \u{00b7}edited", label(row, v).unwrap_or("")),
        PARAM_CARRIER => match carrier_of(params) {
            Carrier::Track => "track".into(),
            Carrier::Noise => "noise \u{00b7} whisper".into(),
            Carrier::Robot => "robot \u{00b7} one note".into(),
            Carrier::Follow => "follow \u{00b7} your pitch".into(),
            Carrier::Tuned => "tuned \u{00b7} your pitch, in tune".into(),
        },
        PARAM_VOICE => match role_of(params) {
            Role::Key => "the key".into(),
            Role::Track => "this track".into(),
        },
        _ if label(row, v).is_some() => label(row, v).unwrap_or("").to_string(),
        PARAM_GATE_DB => format!("{v:.0} dB"),
        PARAM_ATTACK_MS | PARAM_RELEASE_MS => milliseconds(v),
        PARAM_BANDS => format!("{v:.0}"),
        PARAM_LOW_HZ | PARAM_HIGH_HZ => format!("{} Hz", hz_label(v)),
        PARAM_WIDTH => format!("{v:.2}\u{d7}"),
        PARAM_FORMANT if v == 0.0 => "0 st".into(),
        PARAM_FORMANT => format!("{v:+.0} st \u{00b7} {}", if v > 0.0 { "smaller" } else { "bigger" }),
        PARAM_NOTE => phosphor_midi::note::note_name(v.round() as u8),
        PARAM_VOICE_DB if v <= VOICE_OFF_DB => "off".into(),
        PARAM_VOICE_DB => format!("{v:.0} dB"),
        PARAM_OUT_DB => format!("{v:+.1} dB"),
        PARAM_MIX if v >= 100.0 => "100% \u{00b7} wet only".into(),
        _ => format!("{v:.0}%"),
    }
}

/// A knob's value in the six cells a ring's gap has.
pub(super) fn short(params: &[f32], control: usize) -> String {
    let v = at(params, control);
    match control {
        PARAM_GATE_DB => format!("{v:.0}dB"),
        PARAM_ATTACK_MS if v < 10.0 => format!("{v:.1}ms"),
        PARAM_RELEASE_MS if v >= 1000.0 => format!("{:.1}s", v / 1000.0),
        PARAM_ATTACK_MS | PARAM_RELEASE_MS => format!("{v:.0}ms"),
        PARAM_BANDS => format!("{v:.0}"),
        PARAM_LOW_HZ | PARAM_HIGH_HZ => hz_label(v),
        PARAM_WIDTH => format!("{v:.1}\u{d7}"),
        PARAM_FORMANT if v == 0.0 => "0st".into(),
        PARAM_FORMANT => format!("{v:+.0}st"),
        PARAM_NOTE => phosphor_midi::note::note_name(v.round() as u8),
        PARAM_VOICE_DB if v <= VOICE_OFF_DB => "off".into(),
        PARAM_VOICE_DB => format!("{v:.0}dB"),
        PARAM_OUT_DB => format!("{v:+.0}dB"),
        _ => format!("{v:.0}%"),
    }
}

/// A time the way a person reads it: tenths under ten milliseconds,
/// seconds from one.
fn milliseconds(ms: f32) -> String {
    if ms >= 1000.0 {
        format!("{:.1} s", ms / 1000.0)
    } else if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, slot: &FxInstance, index: usize, ink: Color, hits: &mut HitMap) {
    if panel::fits(area) {
        return panel::render(frame, area, nav, (slot, index), ink, hits);
    }
    let params = &slot.params;
    let cursor = nav.clip_view.fx.band.min(VOC_ROWS - 1);
    render_knob_list(
        frame,
        area,
        nav,
        (slot, index),
        KnobList {
            readout: readout(nav, params, cursor, index, true),
            count: VOC_ROWS,
            split_rows: 14,
            width: 22,
            name: &|row| voc_row_name(params, row),
            value: &|row| value(nav, params, row),
            live: &|row| voc_row_live(nav, params, row),
            alarm: &|_| false,
            picture: Some(&|buf, r| picture(buf, r, slot, ink)),
            meter: None,
            order: VOC_LIST_ORDER,
        },
        hits,
    );
}

/// The line that always survives: in the list, where the voice and the
/// carrier come from (the front panel's title says it); then the row under
/// the cursor in full, and its travel or why it is greyed.
fn readout(nav: &NavState, params: &[f32], row: usize, slot_index: usize, summary: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if summary {
        spans.extend([
            Span::styled(" voc ", theme::amber_bright().add_modifier(Modifier::BOLD)),
            Span::styled(format!("slot {} ", slot_index + 1), theme::dim()),
            Span::styled(format!("\u{00b7} {} \u{00b7} ", signal_words(nav, params)), theme::muted()),
        ]);
    }
    spans.push(Span::styled(format!("{} ", voc_row_name(params, row)), theme::muted()));
    spans.push(Span::styled(value(nav, params, row), theme::normal().add_modifier(Modifier::BOLD)));
    if !voc_row_live(nav, params, row) {
        spans.push(Span::styled(format!("  \u{2014} {}", voc_why_not(nav, params, row)), theme::dim()));
    } else if row == VOC_ROW_KEY {
        let what = if role_of(params) == Role::Key { "the track that sings" } else { "the track it plays" };
        spans.push(Span::styled(format!("  \u{2014} {what} \u{00b7} enter picks"), theme::dim()));
    } else if row == PARAM_HOLD {
        spans.push(Span::styled("  \u{2014} f freezes the voice".to_string(), theme::dim()));
    } else if let Some(info) = natural_param(row).filter(|_| label(row, 0.0).is_none()) {
        spans.push(Span::styled(format!("  ({} .. {})", trim_number(info.min), trim_number(info.max)), theme::dim()));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::vocoder::default_natural_params;

    /// Every row is walked once, the key row among the voice's.
    #[test]
    fn every_row_is_walked_once() {
        let mut seen = VOC_ORDER.to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..VOC_ROWS).collect::<Vec<_>>());
    }

    /// The readings a player sees.
    #[test]
    fn the_rows_read_what_they_mean() {
        let nav = NavState::new(Vec::new());
        let mut p = default_natural_params().to_vec();
        assert_eq!(value(&nav, &p, PARAM_SOUND), "plain");
        assert_eq!(value(&nav, &p, PARAM_GATE_DB), "-55 dB");
        assert_eq!(value(&nav, &p, PARAM_ATTACK_MS), "1.0 ms");
        assert_eq!(value(&nav, &p, PARAM_HIGH_HZ), "8k Hz");
        assert_eq!(value(&nav, &p, PARAM_NOTE), "C3");
        assert_eq!(value(&nav, &p, PARAM_VOICE_DB), "off");
        assert_eq!(short(&p, PARAM_WIDTH), "1.2\u{d7}");
        assert_eq!(voc_row_name(&p, VOC_ROW_KEY), "voice");
        p[PARAM_FORMANT] = 3.0;
        assert_eq!(value(&nav, &p, PARAM_FORMANT), "+3 st \u{00b7} smaller");
        assert_eq!(value(&nav, &p, PARAM_SOUND), "plain \u{00b7}edited");
        p[PARAM_VOICE] = 1.0;
        assert_eq!(voc_row_name(&p, VOC_ROW_KEY), "source");
        // Every name fits the six columns a row gives it.
        for row in 0..VOC_ROWS {
            assert!(voc_row_name(&p, row).len() <= 6, "{}", voc_row_name(&p, row));
        }
    }
}
