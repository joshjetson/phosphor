//! One strip compared, in the order a musician reads a channel: the
//! instrument and its patch, the effects, the mixer, the clips, the
//! automation.

use phosphor_core::fx::ReturnSlot;

use crate::envelope::Param;
use crate::lfo::Target;
use crate::session::SessionTrack;
use crate::state::TrackState;

use super::song::changed;
use super::{Change, Side};

/// How many turned controls a patch line names before `+n more`.
const NAMED: usize = 4;

/// A pan as the strip shows it: `C`, `L30`, `R25`.
fn pan(value: f32) -> String {
    let percent = (value * 100.0).round() as i32;
    match percent {
        0 => "C".into(),
        p if p < 0 => format!("L{}", -p),
        p => format!("R{p}"),
    }
}

/// A fader or a send in dB, `−inf` for off.
fn level(gain: f32) -> String {
    crate::song_tools::db(phosphor_dsp::meter::db_of(gain).map(f64::from))
}

/// Whether two parts of a saved track differ as the file writes them.
fn differs<T: serde::Serialize>(a: &T, b: &T) -> bool {
    serde_json::to_value(a).ok() != serde_json::to_value(b).ok()
}

/// What the player calls a lane's control on `track`.
fn lane_name(side: &Side<'_>, track: &TrackState, param: Param) -> String {
    match param {
        Param::Control(target) => side.nav.lfo_name(track, target),
        Param::Mute => "mute".into(),
    }
}

/// The instrument, its patch, and everything else the saved track keeps
/// about its sound.
fn instrument(a: &TrackState, b: &TrackState, sa: Option<&SessionTrack>, sb: Option<&SessionTrack>) -> Vec<Change> {
    let mut changes = Vec::new();
    if a.instrument_type != b.instrument_type {
        let label = |t: &TrackState| t.instrument_type.map_or_else(|| "none".to_string(), |i| i.label().into_owned());
        changes.push(Change::new("instrument", format!("instrument {} \u{2192} {}", label(a), label(b))));
        return changes;
    }
    let name = |t: &TrackState| crate::song_tools::patch(t).unwrap_or_else(|| "none".into());
    let (from, to) = (name(a), name(b));
    let repatched = from != to;
    if repatched {
        changes.push(Change::new("instrument", format!("patch {from} \u{2192} {to}")));
    }
    // Controls turned on the same patch; a new patch turns them all, and
    // is said once, above.
    let mut turned = Vec::new();
    let mut more = 0;
    if !repatched && a.synth_params.len() == b.synth_params.len() {
        for (param, _) in a.synth_params.iter().zip(&b.synth_params).enumerate().filter(|(_, (x, y))| x != y) {
            if turned.len() < NAMED {
                turned.push(crate::lfo::name(b, Target::Instrument(param)));
            } else {
                more += 1;
            }
        }
    }
    if !turned.is_empty() {
        let extra = if more > 0 { format!(", +{more} more") } else { String::new() };
        changes.push(Change::new("instrument", format!("patch: {} turned{extra}", turned.join(", "))));
    }
    // A plugin's state with its panel unmoved is a re-save, said as one;
    // with controls turned, the line above says what.
    if a.plugin != b.plugin && a.synth_params == b.synth_params {
        changes.push(Change::new("instrument", super::chain::RESAVED));
    } else if a.plugin != b.plugin && turned.is_empty() {
        changes.push(Change::new("instrument", "plugin settings changed"));
    }
    // What the file keeps beside the panel, compared as it is saved.
    if let (Some(sa), Some(sb)) = (sa, sb) {
        for (what, moved) in [
            ("sampler pads changed", differs(&sa.sampler, &sb.sampler)),
            ("drum kit sounds changed", differs(&sa.kit, &sb.kit)),
            ("Dream patch changed", differs(&sa.dream, &sb.dream)),
            ("step pattern changed", differs(&sa.sequencer, &sb.sequencer)),
            ("channel EQ changed", differs(&sa.eq, &sb.eq)),
            ("external synth settings changed", differs(&sa.external, &sb.external)),
        ] {
            if moved {
                changes.push(Change::new("instrument", what));
            }
        }
        let kinds = |t: &SessionTrack| t.midi_fx.iter().map(|fx| fx.kind.clone()).collect::<Vec<_>>();
        let (ka, kb) = (kinds(sa), kinds(sb));
        if ka != kb {
            let shown = |k: Vec<String>| if k.is_empty() { "none".to_string() } else { k.join(", ") };
            changes.push(Change::new("midi effect", format!("MIDI effects {} \u{2192} {}", shown(ka), shown(kb))));
        } else if differs(&sa.midi_fx, &sb.midi_fx) {
            changes.push(Change::new("midi effect", "MIDI effect settings changed"));
        }
        if sa.lfos.len() != sb.lfos.len() {
            changes.push(Change::new("lfo", format!("LFOs {} \u{2192} {}", sa.lfos.len(), sb.lfos.len())));
        } else if differs(&sa.lfos, &sb.lfos) {
            changes.push(Change::new("lfo", "LFO settings changed"));
        }
    }
    changes
}

/// The fader, pan, switches, group and sends.
fn mixer(a: &Side<'_>, ta: &TrackState, b: &Side<'_>, tb: &TrackState) -> Vec<Change> {
    let mut changes = Vec::new();
    if ta.volume != tb.volume {
        changes.push(Change::new("mixer", format!("volume {} \u{2192} {} dB", level(ta.volume), level(tb.volume))));
    }
    changes.extend(changed("mixer", "pan", pan(ta.pan), pan(tb.pan), ""));
    let on = |v: bool| if v { "on" } else { "off" };
    changes.extend(changed("mixer", "mute", on(ta.muted), on(tb.muted), ""));
    changes.extend(changed("mixer", "solo", on(ta.soloed), on(tb.soloed), ""));
    let group = |side: &Side<'_>, t: &TrackState| {
        t.group.and_then(|id| side.tracks().iter().find(|g| g.mixer_id == Some(id))).map_or_else(|| "none".to_string(), |g| g.name.clone())
    };
    changes.extend(changed("mixer", "group", group(a, ta), group(b, tb), ""));
    for slot in ReturnSlot::all() {
        let (x, y) = (ta.send(slot), tb.send(slot));
        if x != y {
            let letter = b.nav.return_letter(slot).or_else(|| a.nav.return_letter(slot)).unwrap_or('?');
            changes.push(Change::new("send", format!("send {letter} {} \u{2192} {} dB", level(x), level(y))));
        }
    }
    changes
}

/// The automation lanes: added, removed, and redrawn.
fn automation(a: &Side<'_>, ta: &TrackState, b: &Side<'_>, tb: &TrackState) -> Vec<Change> {
    let mut changes = Vec::new();
    for lane in tb.automation.iter() {
        let name = lane_name(b, tb, lane.param);
        match ta.automation.find(lane.param).and_then(|at| ta.automation.get(at)) {
            None => changes.push(Change::new("automation", format!("+ automation on {name} ({})", crate::song_tools::count(lane.points.len(), "point")))),
            Some(old) if old.points.len() != lane.points.len() => {
                changes.push(Change::new("automation", format!("automation on {name}: {} \u{2192} {} points", old.points.len(), lane.points.len())));
            }
            Some(old) if old.points != lane.points => changes.push(Change::new("automation", format!("automation on {name} redrawn"))),
            Some(_) => {}
        }
    }
    for lane in ta.automation.iter().filter(|lane| tb.automation.find(lane.param).is_none()) {
        changes.push(Change::new("automation", format!("\u{2212} automation on {}", lane_name(a, ta, lane.param))));
    }
    changes
}

/// Every change to the strip at `row` of `a`, which is `at` in `b`.
pub(super) fn compare(a: &Side<'_>, row: usize, b: &Side<'_>, at: usize) -> Vec<Change> {
    let (ta, tb) = (&a.tracks()[row], &b.tracks()[at]);
    let mut changes = instrument(ta, tb, a.saved(row), b.saved(at));
    changes.extend(super::chain::compare(tb, &ta.fx_chain, &tb.fx_chain));
    changes.extend(mixer(a, ta, b, tb));
    changes.extend(super::clips::compare(&a.opened.song.tempo, &ta.clips, &b.opened.song.tempo, &tb.clips));
    changes.extend(automation(a, ta, b, tb));
    changes
}

/// A strip in a few words, for one added or removed: `Juno-60 · 3 clips ·
/// 64 notes · 2 effects`.
pub(super) fn summary(side: &Side<'_>, row: usize) -> String {
    use crate::song_tools::count;
    let track = &side.tracks()[row];
    let mut parts = Vec::new();
    if let Some(kind) = track.instrument_type {
        parts.push(kind.label().into_owned());
    } else if track.is_audio() {
        parts.push("audio".into());
    }
    if !track.clips.is_empty() {
        parts.push(count(track.clips.len(), "clip"));
        let notes: usize = track.clips.iter().map(|c| c.notes.len()).sum();
        if notes > 0 {
            parts.push(count(notes, "note"));
        }
    }
    let effects: Vec<String> = track.fx_chain.iter().map(|fx| fx.fx_type.label().into_owned()).collect();
    if !effects.is_empty() {
        parts.push(effects.join(", "));
    }
    if parts.is_empty() {
        parts.push(format!("volume {} dB", level(track.volume)));
    }
    parts.join(" \u{00b7} ")
}
