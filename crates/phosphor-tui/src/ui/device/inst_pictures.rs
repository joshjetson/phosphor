//! An instrument's pictures, drawn from its own arithmetic: the envelope,
//! the filter, the LFO — or, on the DX7, the algorithm and an operator's
//! envelope. One function per picture, shared by the panel's strip, the
//! face and the chain's thumbnails, so the three can never draw the same
//! sound three ways.

use phosphor_app::device::env_picture::EnvLayout;
use phosphor_app::device::pictures::{Pictures, Subtractive, WavetableLayer};
use phosphor_app::device::sections::Picture;
use phosphor_app::state::InstrumentType;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::ui::hit::{Control, Handle, Pull};
use crate::ui::kit::pictures::{self as pic, Stage};

/// What a picture is drawn from: the instrument, its panel, the rate the
/// engine runs at, and which of its layers (a CS-80's channel; 0 for every
/// other instrument).
#[derive(Clone, Copy)]
pub(crate) struct Sound<'a> {
    pub instrument: InstrumentType,
    pub params: &'a [f32],
    pub sample_rate: f64,
    pub layer: usize,
    /// A wavetable synth's drawn LFO curves, where it has any.
    pub curves: Option<&'a [phosphor_plugin::curve::Curve]>,
    /// A wavetable synth's own tables.
    pub user: Option<&'a phosphor_app::wavetable::user::UserTables>,
    /// The newest note the track's clip played, while the song plays with
    /// motion on: where its voice is is marked on the envelopes.
    pub struck: Option<phosphor_app::motion::sounding::Struck>,
}

/// The four-stage envelope stage a control of an `a d s r` section is, by
/// its place in the section; `None` in a section laid out any other way.
#[must_use]
pub(crate) fn stage_of(section_len: usize, offset: usize) -> Option<Stage> {
    (section_len == 4).then(|| [Stage::Attack, Stage::Decay, Stage::Sustain, Stage::Release][offset.min(3)])
}

/// Draw picture `kind` of `sound` into `area`. `hot` lights it as the one
/// the cursor's controls change, `stage` the envelope stage under the
/// cursor. Draws nothing for an instrument without that picture. Answers
/// its handles — the filter's corner, an envelope's corners — each with the
/// controls a drag on it turns, for the caller that lets them be dragged.
pub(crate) fn draw(buf: &mut Buffer, area: Rect, sound: Sound, kind: Picture, ink: Color, hot: bool, stage: Option<Stage>) -> Vec<((u16, u16), Handle)> {
    match phosphor_app::device::pictures::pictures(sound.instrument, sound.layer) {
        Some(Pictures::Subtractive(set)) => subtractive(buf, area, sound, set, kind, ink, hot, stage),
        Some(Pictures::Fm) => {
            super::fm::draw(buf, area, sound, kind, ink, hot);
            Vec::new()
        }
        // The organ's picture is its drawbars, drawn by its own face and
        // strip (`organ_face`), not one of these four.
        Some(Pictures::Organ) | None => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn subtractive(buf: &mut Buffer, area: Rect, sound: Sound, set: &Subtractive, kind: Picture, ink: Color, hot: bool, stage: Option<Stage>) -> Vec<((u16, u16), Handle)> {
    let p = sound.params;
    let controls = (set.controls)(p);
    match kind {
        Picture::FilterEnv | Picture::AmpEnv => {
            let shape = if kind == Picture::FilterEnv { (set.filter_env)(p) } else { (set.amp_env)(p) };
            let live = sound.struck.and_then(|s| EnvLayout::of(&shape).place(s.since, s.held));
            let cells = pic::envelope(buf, area, &shape, ink, stage.filter(|_| hot), live);
            let stages = if kind == Picture::FilterEnv { controls.filter_env } else { controls.amp_env };
            return cells.map_or_else(Vec::new, |cells| envelope_handles(cells, stages));
        }
        Picture::Filter => {
            let response = |hz: f64| (set.filter_db)(p, hz, sound.sample_rate);
            let corner = pic::filter(buf, area, ((set.corner_hz)(p), &response), ink, hot, None);
            // Across the cutoff, following the pointer on the picture's
            // fixed frequency scale; up the resonance, a step a row.
            let handle = Handle {
                across: controls.cutoff.map(|i| Pull::follow(Control::Inst(i))),
                up: controls.resonance.map(|i| Pull::step(Control::Inst(i))),
                wheel: None,
            };
            // The rule's rows: the plot's, above the ticks' row.
            let rows = area.y..area.bottom().saturating_sub(1);
            return corner.filter(|_| handle.first().is_some()).map_or_else(Vec::new, |at| crate::ui::hit::along_rule(at, rows, handle));
        }
        Picture::Lfo => {
            let ink = if hot { crate::theme::glow().accent } else { ink };
            if let Some(curve) = drawn_lfo(sound) {
                super::curve::picture(buf, area, &curve, 2.0, ink, None);
                return Vec::new();
            }
            let lfo = (set.lfo)(p);
            // Three cycles after the delay, or a second's worth of a slow
            // one, so the delay and the wave both have room to be seen.
            let span = lfo.hold + lfo.fade + (3.0 / lfo.hz.max(0.05)).min(4.0);
            pic::wave(buf, area, &|x| lfo.level(x * span), ink, None);
        }
        Picture::Table => {
            use phosphor_dsp::wavetable::panel::{osc, osc_param};
            let Some((table, position)) = wavetable(sound) else { return Vec::new() };
            let Some((middle, stacked)) = pic::table::table(buf, area, &table, position, ink, hot) else { return Vec::new() };
            // The frame being played is a handle for the position: up the
            // stack it follows the pointer frame by frame, as Vital's
            // picture scrubs; a lone frame drags across, a step a cell.
            let pos = Control::Inst(osc_param(sound.layer, osc::POS));
            let handle = if stacked {
                Handle { across: None, up: Some(Pull::follow(pos)), wheel: Some(pos) }
            } else {
                Handle { across: Some(Pull::step(pos)), up: None, wheel: Some(pos) }
            };
            return vec![(middle, handle)];
        }
        Picture::Osc(n) => {
            if let Some(osc) = set.osc {
                pic::oscillator(buf, area, &osc(p, usize::from(n)), ink, hot);
            }
        }
    }
    Vec::new()
}

/// An envelope's four handles and the controls each drags, from its
/// attack, decay, sustain and release controls: the attack's top across
/// the attack; the decay's end across the decay and up the sustain; the
/// sustain's end up the sustain; the release's end across the release. A
/// cell a key's step, since the picture is drawn to its own length and
/// rescales as any of them turns. A handle with no control of its own to
/// turn is not one. Listed last stage first, so where two share a cell —
/// a short attack's top on its decay's start — the earlier one is on top:
/// the attack is pulled out first, and the decay is free to hold after.
fn envelope_handles(cells: [(u16, u16); 4], [a, d, s, r]: [Option<usize>; 4]) -> Vec<((u16, u16), Handle)> {
    let pull = |i: Option<usize>| i.map(|i| Pull::step(Control::Inst(i)));
    let handles = [(pull(a), None), (pull(d), pull(s)), (None, pull(s)), (pull(r), None)];
    cells
        .into_iter()
        .zip(handles)
        .rev()
        .filter(|(_, (across, up))| across.is_some() || up.is_some())
        .map(|(at, (across, up))| (at, Handle { across, up, wheel: None }))
        .collect()
}

/// The table the page's oscillator plays and where its position knob is,
/// on a wavetable synth — the oscillator being the section's layer.
fn wavetable(sound: Sound) -> Option<(std::sync::Arc<phosphor_plugin::wavetable::Wavetable>, f32)> {
    use phosphor_dsp::wavetable::panel::{osc, osc_param};
    if sound.instrument != InstrumentType::Wavetable {
        return None;
    }
    let o = sound.layer;
    let none = Default::default();
    let table = phosphor_app::wavetable::user::tables_of(sound.params, sound.user.unwrap_or(&none)).get(o)?.clone();
    Some((table, sound.params.get(osc_param(o, osc::POS)).copied().unwrap_or(0.0)))
}

/// A picture's title words: what it is and the numbers that shape it.
#[must_use]
pub(crate) fn caption(sound: Sound, kind: Picture) -> String {
    let set = match phosphor_app::device::pictures::pictures(sound.instrument, sound.layer) {
        Some(Pictures::Subtractive(set)) => set,
        Some(Pictures::Fm) => return super::fm::caption(sound, kind),
        Some(Pictures::Organ) | None => return String::new(),
    };
    let p = sound.params;
    let secs = |s: f64| if s < 1.0 { format!("{:.0}ms", s * 1000.0) } else { format!("{s:.1}s") };
    match kind {
        Picture::FilterEnv | Picture::AmpEnv => {
            let shape = if kind == Picture::FilterEnv { (set.filter_env)(p) } else { (set.amp_env)(p) };
            let name = match wavetable_layer(sound) {
                // The wavetable synth's envelopes go where the matrix sends
                // them, so each is named by its number.
                Some(row) => format!("ENV {}", 1 + if kind == Picture::FilterEnv { row.filter_env } else { row.amp_env }),
                None if kind == Picture::FilterEnv => "FILTER ENV".into(),
                None => "AMP ENV".into(),
            };
            format!(
                "{name}  A {} D {} S {:.0}% R {}",
                secs(shape.attack),
                secs(shape.decay),
                shape.sustain * 100.0,
                secs(shape.release)
            )
        }
        Picture::Filter if sound.instrument == InstrumentType::Wavetable => wavetable_filter(sound),
        Picture::Filter => format!("FILTER  {} Hz", crate::ui::fx::hz_label((set.corner_hz)(p) as f32)),
        Picture::Lfo => {
            let lfo = (set.lfo)(p);
            let delay = lfo.hold + lfo.fade;
            let rate = crate::ui::fx::freq_label(lfo.hz);
            let drawn = if drawn_lfo(sound).is_some() { " drawn" } else { "" };
            let name = wavetable_layer(sound).map_or_else(|| "LFO".to_string(), |row| format!("LFO {}{drawn}", row.lfo + 1));
            if delay > 0.0 {
                format!("{name}  {rate} \u{00b7} delay {}", secs(delay))
            } else {
                format!("{name}  {rate}")
            }
        }
        Picture::Table => wavetable(sound).map_or_else(String::new, |(table, position)| {
            let at = phosphor_dsp::wavetable::frame_number(position, table.frames());
            format!("TABLE  {}  {at}/{}{}", table.name(), table.frames(), read_unheard(sound))
        }),
        Picture::Osc(n) => set.osc.map_or_else(String::new, |osc| {
            let picture = osc(p, usize::from(n));
            let off = if picture.heard { "" } else { " \u{b7} not heard" };
            format!("WAVE  {}{off}", picture.words)
        }),
    }
}

/// The drawn curve the layer's LFO plays, on a wavetable synth whose LFO
/// there is custom.
fn drawn_lfo(sound: Sound) -> Option<phosphor_plugin::curve::Curve> {
    use phosphor_dsp::wavetable::lfo::Shape;
    let l = wavetable_layer(sound)?.lfo;
    (Shape::of(sound.params, l) == Shape::Custom)
        .then(|| sound.curves.and_then(|c| c.get(l).copied()).unwrap_or_default())
}

/// On a wavetable synth, which of its blocks the section's layer draws.
fn wavetable_layer(sound: Sound) -> Option<WavetableLayer> {
    (sound.instrument == InstrumentType::Wavetable).then(|| phosphor_app::device::pictures::wavetable_layer(sound.layer))
}

/// The wavetable synth's filter picture's title: which filter the layer
/// draws and its corner read as the knob reads it — hertz, a comb's pitch,
/// or a formant filter's vowel.
fn wavetable_filter(sound: Sound) -> String {
    use phosphor_dsp::wavetable::panel::{filt, filter_param};
    let n = wavetable_layer(sound).map_or(0, |row| row.filter);
    let corner = phosphor_dsp::wavetable::reading(sound.params, filter_param(n, filt::CUTOFF));
    format!("FILTER {}  {}", n + 1, corner.map_or_else(String::new, crate::ui::params::reading_text))
}

/// A cue on an oscillator that is off but still runs, because the other's
/// warp reads it: so a silent oscillator's knobs are not a puzzle.
fn read_unheard(sound: Sound) -> &'static str {
    use phosphor_dsp::wavetable::panel::{on, osc, osc_param, warp_of, OSCS};
    let (o, other) = (sound.layer, OSCS - 1 - sound.layer);
    let switched_on = |o: usize| sound.params.get(osc_param(o, osc::ON)).is_some_and(|&v| on(v));
    if !switched_on(o) && switched_on(other) && warp_of(sound.params, other).uses_other() {
        [" \u{b7} off, read by a", " \u{b7} off, read by b"][other]
    } else {
        ""
    }
}
