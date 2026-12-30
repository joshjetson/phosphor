//! How an instrument's controls read, in one place.
//!
//! Two panels draw the same parameters: the narrow strip on the left of the
//! clip view, and the full panel in the `[inst]` tab beside it. They differ
//! only in how much room they have, so the answer to "what is this control
//! called, and what does it say" lives here rather than being written twice
//! and drifting.
//!
//! Nothing here decides anything. Every question is forwarded to the
//! instrument that owns the parameter — the same functions the session
//! format and the discrete-step logic consult — so a panel cannot disagree
//! with the sound. What each control is *called* is
//! [`phosphor_app::param_names::panel_names`]'s answer, shared with the
//! presets and MIDI learn — and read through
//! [`phosphor_app::param_names::control_name`], which names a drum kit's
//! strips the way that kit does.

use super::*;

/// The word a control shows when it is a selector rather than a knob — a
/// patch name, a waveform, a switch position — or `None` when it is a knob.
///
/// Some instruments answer from the one value; two of them (the DX7's voice,
/// the Prophet-6's program) need the whole block, because the name depends on
/// a bank selector as well as on the knob itself.
pub(super) fn discrete_label(
    instrument: Option<InstrumentType>,
    params: &[f32],
    index: usize,
) -> Option<&'static str> {
    let value = params.get(index).copied().unwrap_or(0.0);
    match instrument {
        Some(InstrumentType::DrumRack) => phosphor_dsp::drum_rack::discrete_label(index, value),
        Some(InstrumentType::DX7) => phosphor_dsp::dx7::discrete_label(params, index),
        Some(InstrumentType::Jupiter8) => phosphor_dsp::jupiter::discrete_label(index, value),
        Some(InstrumentType::Odyssey) => phosphor_dsp::odyssey::discrete_label(index, value),
        Some(InstrumentType::Juno60) => phosphor_dsp::juno::discrete_label(index, value),
        Some(InstrumentType::Juno106) => phosphor_dsp::juno::j106::discrete_label(index, value),
        Some(InstrumentType::Rhodes) => phosphor_dsp::rhodes::discrete_label(index, value),
        Some(InstrumentType::LittlePhatty) => phosphor_dsp::phatty::discrete_label(index, value),
        Some(InstrumentType::Prophet6) => phosphor_dsp::prophet6::discrete_label(params, index),
        Some(InstrumentType::Teo5) => phosphor_dsp::teo5::discrete_label(params, index),
        Some(InstrumentType::B3) => phosphor_dsp::organ::discrete_label(index, value),
        Some(InstrumentType::Cs80) => phosphor_dsp::cs80::discrete_label(index, value),
        Some(InstrumentType::Wavetable) => phosphor_dsp::wavetable::discrete_label(index, value),
        // No selectors on the sampler's panel — falling through to the
        // synth here made the level knob wear a patch name. A plugin's
        // stepped controls read as numbers until it says otherwise.
        Some(InstrumentType::Sampler | InstrumentType::Plugin(_)) => None,
        _ => phosphor_dsp::synth::discrete_label(index, value),
    }
}

/// [`discrete_label`], with the one selector whose word is not the
/// instrument's to give: a Drum Rack's kit knob stepped past the machines
/// into one of the player's own kits reads as that kit's name. (A program's
/// number in its bank is in the control's name, not here, so the label
/// keeps every column for the program's name.)
pub(crate) fn selector_label(
    nav: &NavState,
    instrument: Option<InstrumentType>,
    params: &[f32],
    index: usize,
) -> Option<String> {
    if instrument == Some(InstrumentType::DrumRack) && index == phosphor_dsp::drum_rack::P_KIT {
        if let Some(kit) = nav.panel_user_kit() {
            return Some(kit.name.clone());
        }
    }
    // A wavetable oscillator's own table reads in place of the factory one.
    if let Some((o, phosphor_dsp::wavetable::panel::osc::TABLE)) = phosphor_dsp::wavetable::panel::osc_of(index) {
        if let Some((reading, _)) = nav.user_table_reading(o) {
            return Some(reading);
        }
    }
    // The patch control says what the sound is: the player's preset by its
    // name where the panel was loaded from one, and a star where it is a
    // favourite.
    let own = instrument.and_then(phosphor_app::factory::patch_selector) == Some(index) && nav.panel_source().is_none();
    let star = if own && nav.panel_starred(nav.track_cursor) { "\u{2605} " } else { "" };
    let preset = nav.tracks.get(nav.track_cursor).and_then(|t| t.preset.as_deref()).filter(|_| own);
    if let Some(name) = preset {
        return Some(format!("{star}user: {name}"));
    }
    let label = discrete_label(instrument, params, index)?;
    Some(if star.is_empty() { label.to_string() } else { format!("{star}{label}") })
}

/// Whether control `index` is a wavetable oscillator's table knob reading a
/// table the song names that could not be found: drawn red wherever the
/// reading is.
pub(crate) fn missing_table(nav: &NavState, index: usize) -> bool {
    matches!(phosphor_dsp::wavetable::panel::osc_of(index), Some((o, phosphor_dsp::wavetable::panel::osc::TABLE))
        if nav.user_table_reading(o).is_some_and(|(_, missing)| missing))
}

/// The line a Juno-106 panel carries while it is on a factory patch voiced
/// to be played a particular way — in unison, an octave up or down, as low
/// chords. Advice only: the instrument never stored it, so nothing here
/// changes the panel. The unison note goes once assign is on UNISON.
pub(super) fn patch_note(nav: &NavState) -> Option<String> {
    use phosphor_dsp::juno::j106;
    let view = nav.panel().filter(|view| view.instrument == InstrumentType::Juno106)?;
    let knob = |index: usize| view.params.get(index).copied().unwrap_or(0.0);
    let patch = j106::patch_index(knob(j106::P_PATCH));
    let hint = j106::patch_hint(patch)?;
    if hint == j106::Hint::Unison && j106::Assign::from_knob(knob(j106::P_ASSIGN)) == j106::Assign::Unison {
        return None;
    }
    Some(format!("  {} \u{00b7} {}", j106::PATCH_NUMBERS[patch], hint.advice()))
}

/// The line a Drum Rack's panel carries while it plays one of the player's
/// own kits: the knobs that shape the machines have nothing to shape.
pub(super) fn user_kit_note(nav: &NavState) -> Option<String> {
    nav.panel_user_kit()
        .map(|kit| format!("  {} plays its own samples \u{00b7} only kit and gain apply", kit.name))
}

/// What a knob reads as: a time where the instrument says the control is one,
/// and a percentage otherwise.
///
/// No instrument's time controls are linear in time and no two of them sit at
/// the same indices, so each reports its own seconds. The DX7 is the one
/// panel with no time slider on it — its rates are the operators' own — so it
/// is the only instrument that falls through to a percentage everywhere.
pub(crate) fn value_text(
    instrument: Option<InstrumentType>,
    params: &[f32],
    index: usize,
    plugin: Option<u64>,
) -> String {
    let value = params.get(index).copied().unwrap_or(0.0);
    // A plugin's control reads in its own units, in its own words where the
    // live plugin behind the panel has them.
    if let Some(layout) = instrument.and_then(InstrumentType::plugin).and_then(phosphor_app::plugins::layout) {
        if let Some(param) = layout.params.get(index) {
            return super::plugin_value_text(plugin, index, param, param.plain(value));
        }
    }
    // The organ's and the wavetable synth's controls read in their own
    // units: a drawbar's position, decibels, cents, hertz, a frame.
    let reading = match instrument {
        Some(InstrumentType::B3) => Some(phosphor_dsp::organ::reading(index, value)),
        Some(InstrumentType::Wavetable) => Some(phosphor_dsp::wavetable::reading(params, index)),
        _ => None,
    };
    if let Some(reading) = reading {
        return reading.map_or_else(|| format!("{:.0}%", value * 100.0), reading_text);
    }
    let seconds = match instrument {
        Some(InstrumentType::DX7) => None,
        // Level and velocity depth are both percentages; the synth's
        // answer for the same indices is a time. A plugin's controls are a
        // percentage of their travel here.
        Some(InstrumentType::Sampler | InstrumentType::Plugin(_)) => None,
        Some(InstrumentType::Prophet6) => phosphor_dsp::prophet6::param_seconds(index, value),
        Some(InstrumentType::Teo5) => phosphor_dsp::teo5::param_seconds(index, value),
        Some(InstrumentType::Juno60) => phosphor_dsp::juno::param_seconds(index, value),
        Some(InstrumentType::Juno106) => {
            // The 106's rate and cutoff read in hertz, through the laws the
            // instrument plays them by, in the five columns the narrow strip
            // leaves a reading.
            if let Some(hz) = phosphor_dsp::juno::j106::param_hz(index, value) {
                return super::fx::freq_label(hz);
            }
            phosphor_dsp::juno::j106::param_seconds(index, value)
        }
        Some(InstrumentType::Cs80) => {
            use phosphor_dsp::cs80;
            // The speeds and the filter levers read in hertz; the centre-zero
            // levers read either side of their middle.
            if let Some(hz) = cs80::param_hz(index, value) {
                return super::fx::freq_label(hz);
            }
            if cs80::is_bipolar(index) {
                return format!("{:+.0}%", (value - 0.5) * 200.0);
            }
            cs80::param_seconds(index, value)
        }
        Some(InstrumentType::LittlePhatty) => phosphor_dsp::phatty::param_seconds(index, value),
        Some(InstrumentType::Rhodes) => phosphor_dsp::rhodes::param_seconds(index, value),
        Some(InstrumentType::Odyssey) => phosphor_dsp::odyssey::param_seconds(index, value),
        Some(InstrumentType::Jupiter8) => phosphor_dsp::jupiter::param_seconds(index, value),
        Some(InstrumentType::DrumRack) => {
            // The rack's decay times belong to the selected machine, not to
            // one machine's answer for all fifteen, so the kit selector is
            // read as well as the knob.
            let kit = phosphor_dsp::drum_rack::DrumKit::from_param(
                params.get(phosphor_dsp::drum_rack::P_KIT).copied().unwrap_or(0.0),
            );
            // A decay that can only shorten reads as what it keeps.
            if let Some(share) = phosphor_dsp::drum_rack::param_share(kit, index, value) {
                return if share >= 1.0 { "full".to_string() } else { format!("{:.0}%", share * 100.0) };
            }
            phosphor_dsp::drum_rack::param_seconds(kit, index, value)
        }
        _ => phosphor_dsp::synth::param_seconds(index, value),
    };
    match seconds {
        Some(seconds) if seconds < 1.0 => format!("{:.0}ms", seconds * 1000.0),
        Some(seconds) => format!("{seconds:.1}s"),
        None => format!("{:.0}%", value * 100.0),
    }
}

/// A control's reading in words, in the readouts' own spellings: a drawbar
/// as its position — `8`, or `3.4` part way — a time as the other panels
/// write one, a pan as the strip does, and the rest with their units.
pub(crate) fn reading_text(reading: phosphor_dsp::reading::Reading) -> String {
    use phosphor_dsp::reading::Reading;
    match reading {
        Reading::Drawbar(at) if (at - at.round()).abs() < 0.05 => format!("{at:.0}"),
        Reading::Drawbar(at) => format!("{at:.1}"),
        Reading::Decibels(db) => format!("{db:+.1}dB"),
        Reading::Cents(cents) => format!("{cents:+.0}c"),
        Reading::Degrees(degrees) => format!("{degrees:.0}\u{b0}"),
        Reading::Times(times) => format!("\u{d7}{times:.2}"),
        Reading::Note(note) => phosphor_app::format::note_name(note),
        Reading::Off => "off".to_string(),
        Reading::Seconds(seconds) if seconds < 1.0 => format!("{:.0}ms", seconds * 1000.0),
        Reading::Seconds(seconds) => format!("{seconds:.1}s"),
        Reading::Hertz(hz) => super::fx::freq_label(hz),
        Reading::Signed(share) => format!("{:+.0}%", share * 100.0),
        Reading::Pan(pan) => phosphor_app::format::pan_label(pan as f32),
        Reading::Frame { at, of } => format!("{at}/{of}"),
        Reading::Share(share) => format!("{:.0}%", share * 100.0),
        Reading::Steps(steps) => format!("{steps} st"),
        // Lower case, as the panel's every other word: `e>i 40%`.
        Reading::Vowel { from, to, toward } => {
            format!("{}>{} {:.0}%", from.to_ascii_lowercase(), to.to_ascii_lowercase(), toward * 100.0)
        }
    }
}

/// The bank row drawn over a one-knob program control — the Junos', the
/// Jupiter's, the phosphor synth's, the CS-80's, the Wavetable's: the
/// control it turns a bank at a time, the bank's name and how many banks
/// there are. See `phosphor_app::program_bank::bank_row`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BankRow {
    pub program: usize,
    pub name: String,
    pub count: usize,
}

impl BankRow {
    /// What it reads in `room` columns: `A1 of 16`, or where that is too
    /// wide, `texture/10`, the name shortened before the count is — a count
    /// cut short would read as another count.
    pub fn reading(&self, room: usize) -> String {
        let long = format!("{} of {}", self.name, self.count);
        if long.chars().count() <= room {
            return long;
        }
        let count = format!("/{}", self.count);
        let name = phosphor_app::state::elide_right(&self.name, room.saturating_sub(count.chars().count()));
        format!("{name}{count}")
    }
}

pub(super) fn bank_row(instrument: Option<InstrumentType>, params: &[f32]) -> Option<BankRow> {
    use phosphor_app::program_bank;
    let instrument = instrument?;
    let program = program_bank::bank_row(instrument)?;
    let (bank, count) = program_bank::bank_of(instrument, params)?;
    Some(BankRow { program, name: program_bank::bank_name(instrument, bank), count })
}

/// The bank row's name, in the name column.
pub(super) const BANK_ROW_NAME: &str = "bank";

/// What a panel calls control `index`: [`phosphor_app::param_names::control_name`],
/// or — for a panel with no instrument of its own behind it — the name the
/// panel lists there.
pub(super) fn control_name(
    names: &phosphor_app::param_names::Names,
    instrument: Option<InstrumentType>,
    values: &[f32],
    index: usize,
) -> String {
    instrument
        .and_then(|instrument| phosphor_app::param_names::control_name(instrument, values, index))
        .unwrap_or_else(|| names.get(index).unwrap_or("?").to_string())
}

/// The cells a knob's reading gets in a control `width` wide — the same in
/// every row, so every bar in a panel is one width. Five holds `800ms`,
/// `100%` and `-12.0`; a wider panel gives a little more, never past eight.
pub(super) fn reading_width(width: usize) -> usize {
    (width / 5).clamp(5, 8)
}

/// A knob's travel as a bar `width` cells wide — filled to the setting,
/// with a `▒` where an LFO has the control now, when one does (`swing`, a
/// knob position).
///
/// Filled with `▇` rather than the full block: knobs stand in rows one
/// above the other, and full blocks met the row below and fused a panel of
/// them into one slab. The eighth left over is the line between two knobs.
pub(super) fn bar(value: f32, width: usize, swing: Option<f32>) -> String {
    let filled = ((value.clamp(0.0, 1.0) * width as f32) as usize).min(width);
    let marker = swing.map(|p| ((p.clamp(0.0, 1.0) * width as f32) as usize).min(width.saturating_sub(1)));
    (0..width)
        .map(|cell| match cell {
            _ if Some(cell) == marker => '\u{2592}',
            _ if cell < filled => '\u{2587}',
            _ => '\u{2591}',
        })
        .collect()
}

/// A control's reading made to fit `room` cells without ever cutting a
/// number: a unit goes first, then decimals one at a time (`-50.00 %` →
/// `-50.00` → `-50.0` → `-50`). A number that still does not fit is given
/// whole, and the caller makes room for it; words are shortened with `…`.
pub(crate) fn fit_reading(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_string();
    }
    let number_len = text
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && i == 0)))
        .map_or(text.len(), |(i, _)| i);
    // A number, then nothing or its unit: not words that begin with one,
    // like a patch called "5th Sweep Pad".
    let unit = &text[number_len..];
    let number = text[..number_len].parse::<f64>().ok().filter(|_| unit.is_empty() || unit.starts_with([' ', '%']));
    let Some(number) = number else {
        return elide_right(text, room);
    };
    let decimals = text[..number_len].split_once('.').map_or(0, |(_, d)| d.len());
    let plus = if text.starts_with('+') { "+" } else { "" };
    let written = |places: usize| {
        let shown = format!("{number:.places$}");
        // A value that rounds to zero reads 0, never -0 or +0.
        if shown.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
            shown.trim_start_matches('-').to_string()
        } else {
            format!("{plus}{shown}")
        }
    };
    (0..=decimals)
        .rev()
        .map(written)
        .find(|shorter| shorter.chars().count() <= room)
        .unwrap_or_else(|| written(0))
}

#[cfg(test)]
mod tests {
    use super::fit_reading;

    #[test]
    fn a_reading_loses_its_unit_and_decimals_before_any_digit() {
        assert_eq!(fit_reading("-50.00", 6), "-50.00");
        assert_eq!(fit_reading("-50.00", 5), "-50.0");
        assert_eq!(fit_reading("-50.00", 3), "-50");
        assert_eq!(fit_reading("-50.00", 2), "-50", "never cut: the caller makes room");
        assert_eq!(fit_reading("18000.0 Hz", 7), "18000.0");
        assert_eq!(fit_reading("-6.0 dB", 4), "-6.0");
        assert_eq!(fit_reading("Poly-Legato", 6).chars().count(), 6, "words are shortened");
        assert_eq!(fit_reading("5th Sweep Pad", 6).chars().count(), 6, "a name that starts with a number is words");
        assert_eq!(fit_reading("100%", 3), "100");
        assert_eq!(fit_reading("+12.0 dB", 4), "+12", "a plus is kept");
        assert_eq!(fit_reading("-0.04", 2), "0", "never -0");
    }
}
