//! The card for the row under the cursor: its name and where it lives, a
//! sentence of character, tags, a picture of its first patch's envelope
//! drawn from the instrument's own tapers, its patches, and what it is good
//! for — or, on a small terminal, all of that folded into two lines.

use std::cell::RefCell;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use phosphor_app::plugins;
use phosphor_app::state::add_browser::cards::{card_for, Card};
use phosphor_app::state::add_browser::catalog::{self, synth_group};
use phosphor_app::state::add_browser::{Column, InstrumentPick, Item, Pick};
use phosphor_app::state::{elide_right, InstrumentType, NavState};
use phosphor_dsp::synth::EnvShape;

use super::super::kit::pictures;
use super::{family_colour, fill, text};
use crate::theme::{self, blend, lighten};

/// How tall the picture's frame is.
const PICTURE_H: u16 = 8;

/// The card, in `area`.
pub(super) fn render(buf: &mut Buffer, nav: &NavState, area: Rect) {
    let modal = &nav.instrument_modal;
    let plugins_now = nav.add_plugins();
    if area.width < 16 || area.height < 4 {
        return;
    }
    let bg = theme::overlay_bg();
    let row_pick = match modal.selected_item(plugins_now) {
        Some(Item::Pick(pick)) => pick,
        Some(Item::UserKit(index)) => {
            let name = nav.kit_library.get(index).map_or("", |k| k.name.as_str());
            let said = format!("{name}: a kit you saved from a sampler's pads, played by a Drum Rack. Its own samples, so the knobs that shape the machines have nothing to shape; kit and gain apply.");
            wrap_into(buf, area, area.y, &said, theme::normal().bg(bg));
            return;
        }
        _ => {
            let said = "the plugin folders: enter looks again, and each file it skipped says why";
            wrap_into(buf, area, area.y, said, theme::normal().bg(bg));
            return;
        }
    };
    let pick = modal.chosen(plugins_now).unwrap_or(row_pick);
    let card = card_for(row_pick);
    let fc = family_colour(row_pick.family());
    let accent = theme::glow().accent;
    let mut y = area.y;

    // Name, place, and the star.
    let name = heading(row_pick);
    let x = text(buf, area.x, y, &elide_right(&name, usize::from(area.width / 2)), Style::default().fg(lighten(fc, 60)).bg(bg).add_modifier(Modifier::BOLD));
    let place = place(row_pick);
    text(buf, x + 2, y, &elide_right(&place, usize::from(area.right().saturating_sub(x + 14))), theme::muted().bg(bg));
    if modal.prefs.is_favourite(pick) {
        let star = "\u{2605} favourite";
        text(buf, area.right().saturating_sub(11), y, star, Style::default().fg(blend(bg, accent, 80)).bg(bg));
    }
    y += 1;

    // The sentence and the tags: a plugin's are its own.
    let sentence = match row_pick.plugin() {
        Some(id) => plugins::description(id),
        None => card.sentence.to_string(),
    };
    y = wrap_into(buf, area, y, &sentence, Style::default().fg(theme::highlight_val()).bg(bg)) + 1;
    let mut tx = area.x;
    for tag in card.tags {
        let chip = format!(" {tag} ");
        if tx + chip.chars().count() as u16 > area.right() {
            break;
        }
        tx = text(buf, tx, y, &chip, Style::default().fg(lighten(fc, 50)).bg(blend(bg, fc, 25))) + 1;
    }
    if !card.tags.is_empty() {
        y += 2;
    }

    // The picture of the sound Enter adds.
    let instrument = pick.instrument_type();
    let patch = match pick {
        Pick::Sound { instrument, patch } => patch.or_else(|| catalog::first_patch(instrument)),
        _ => None,
    };
    let room_left = area.bottom().saturating_sub(y);
    if let (Some(instrument), Some(patch)) = (instrument, patch) {
        if room_left > PICTURE_H + 8 {
            if let Some((label, shape)) = envelope_of(instrument, patch) {
                let patch_name = catalog::tidy(catalog::patch_name(instrument, patch).unwrap_or(""));
                let title = format!(" {label} \u{b7} {patch_name} ");
                let pw = area.width.min(44);
                picture_frame(buf, Rect::new(area.x, y, pw, PICTURE_H), &title, |b, r| {
                    pictures::envelope(b, r, &shape, fc, None, None);
                });
                y += PICTURE_H + 1;
            }
        }
    }

    // The numbers, then the patches.
    let count = instrument.map_or(0, catalog::patch_count);
    let stats = match row_pick {
        Pick::Sound { instrument: InstrumentType::DrumRack, patch: Some(_) } => format!("drum kit \u{b7} {}", card.voices),
        _ if count > 0 => format!("{count} factory patches \u{b7} {}", card.voices),
        _ => card.voices.to_string(),
    };
    if !stats.is_empty() && y < area.bottom() {
        text(buf, area.x, y, &elide_right(&stats, usize::from(area.width)), theme::normal().bg(bg));
        y += 2;
    }
    let list = modal.patch_list(plugins_now);
    let good_rows = 3;
    if !list.is_empty() && y + 2 < area.bottom() {
        let room = area.bottom().saturating_sub(y + 1 + good_rows + 1);
        y = patches(buf, nav, Rect::new(area.x, y, area.width, room + 1), list.len(), instrument.unwrap_or(InstrumentType::Synth)) + 1;
    }

    // What it is good for.
    if !card.good_for.is_empty() && y + 1 < area.bottom() {
        text(buf, area.x, y, "GOOD FOR", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
        wrap_into(buf, area, y + 1, card.good_for, theme::normal().bg(bg));
    }
}

/// The card's name: a patch's instrument (the patch is named below it),
/// a kit's own name, anything else's label.
fn heading(pick: Pick) -> String {
    match pick {
        Pick::Sound { instrument, patch: Some(_) } if instrument != InstrumentType::DrumRack => instrument.label().into_owned(),
        other => other.label(),
    }
}

/// `Synths › analog poly`.
fn place(pick: Pick) -> String {
    let family = pick.family().label();
    match pick.instrument_type().and_then(synth_group) {
        Some(group) => format!("{family} \u{203A} {group}"),
        None => family.to_string(),
    }
}

/// The patches: the first few, the one Enter loads marked — or, with the
/// patch column open, the whole list scrolling under its cursor. Answers
/// the row after it.
fn patches(buf: &mut Buffer, nav: &NavState, r: Rect, count: usize, instrument: InstrumentType) -> u16 {
    let modal = &nav.instrument_modal;
    let bg = theme::overlay_bg();
    let accent = theme::glow().accent;
    let open = modal.column == Column::Patches;
    text(buf, r.x, r.y, "PATCHES", theme::muted().bg(bg).add_modifier(Modifier::BOLD));
    let cursor = if open { modal.patch_cursor.min(count - 1) } else { 0 };
    let hint = if open { format!("{} of {count}", cursor + 1) } else { format!("l  all {count} \u{2192}") };
    let hx = r.right().saturating_sub(hint.chars().count() as u16);
    text(buf, hx, r.y, &hint, theme::normal().bg(bg));
    if !open {
        text(buf, hx, r.y, "l", Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD));
    }
    let rows = r.height.saturating_sub(1);
    if rows == 0 {
        return r.y + 1;
    }
    let columns: u16 = if r.width >= 40 { 2 } else { 1 };
    let per_page = usize::from(rows * columns);
    let first = if open { (cursor / per_page) * per_page } else { 0 };
    let col_w = r.width / columns;
    for p in (first..count).take(per_page) {
        let (i, at) = (p, (p - first) as u16);
        let (x, y) = (r.x + (at / rows) * col_w, r.y + 1 + at % rows);
        let here = i == cursor;
        let name = catalog::tidy(catalog::patch_name(instrument, p).unwrap_or("?"));
        let fav = modal.prefs.is_favourite(Pick::Sound { instrument, patch: Some(p) });
        let row_bg = if here && open { lighten(theme::bg_val(), 16) } else { bg };
        fill(buf, Rect::new(x, y, col_w.saturating_sub(1), 1), row_bg);
        if here {
            text(buf, x, y, "\u{25B8}", Style::default().fg(accent).bg(row_bg));
        }
        if fav {
            text(buf, x + 1, y, "\u{2605}", Style::default().fg(blend(bg, accent, 80)).bg(row_bg));
        }
        let fg = if here { theme::highlight_val() } else { theme::normal_val() };
        text(buf, x + 2, y, &elide_right(&name, usize::from(col_w.saturating_sub(3))), Style::default().fg(fg).bg(row_bg));
    }
    let shown = count.saturating_sub(first).min(per_page);
    let last = r.y + 1 + (shown as u16).min(rows);
    if !open && count > per_page && last < r.bottom() + 1 {
        text(buf, r.x + 2, last, &format!("\u{25B8} first patch loads \u{b7} {} more", count - per_page), theme::dim().bg(bg));
        return last + 1;
    }
    last
}

/// The card folded to two lines, for a small terminal: the name, its count
/// and tags; then what Enter and `l` do.
pub(super) fn folded(buf: &mut Buffer, nav: &NavState, r: Rect) {
    if r.height < 2 || r.width < 10 {
        return;
    }
    let modal = &nav.instrument_modal;
    let band = lighten(theme::bg_val(), 8);
    fill(buf, r, band);
    let row_pick = match modal.selected_item(nav.add_plugins()) {
        Some(Item::Pick(pick)) => pick,
        Some(Item::UserKit(index)) => {
            let name = nav.kit_library.get(index).map_or("", |k| k.name.as_str());
            text(buf, r.x + 1, r.y, &elide_right(name, usize::from(r.width - 2)), theme::normal().bg(band));
            text(buf, r.x + 1, r.y + 1, "your own kit \u{b7} enter adds it", theme::normal().bg(band));
            return;
        }
        _ => {
            text(buf, r.x + 1, r.y, "plugin folders", theme::normal().bg(band));
            text(buf, r.x + 1, r.y + 1, "enter scans them again", theme::normal().bg(band));
            return;
        }
    };
    let card: Card = card_for(row_pick);
    let fc = family_colour(row_pick.family());
    let name = heading(row_pick);
    let mut x = text(buf, r.x + 1, r.y, &elide_right(&name, 20), Style::default().fg(lighten(fc, 60)).bg(band).add_modifier(Modifier::BOLD)) + 1;
    let count = row_pick.instrument_type().map_or(0, catalog::patch_count);
    if count > 0 && !row_pick.is_patch() {
        x = text(buf, x, r.y, &format!("{count} patches"), Style::default().fg(theme::highlight_val()).bg(band)) + 1;
    }
    let tags: Vec<&str> = card.tags.iter().take(3).copied().collect();
    if !tags.is_empty() {
        let words = format!("\u{b7} {}", tags.join(" \u{b7} "));
        text(buf, x, r.y, &elide_right(&words, usize::from(r.right().saturating_sub(x + 1))), theme::normal().bg(band));
    }
    // What Enter does, short: the sound it lands on.
    let pick = modal.chosen(nav.add_plugins()).unwrap_or(row_pick);
    let verb = if modal.target == InstrumentPick::NewTrack { "adds" } else { "plays" };
    let mut short = match pick {
        _ if !pick.is_available() => "isn't installed \u{b7} rescan from Plugins".to_string(),
        Pick::Group => "groups the selected tracks".to_string(),
        Pick::AudioTrack => "adds an audio track, armed".to_string(),
        Pick::Sound { instrument, patch } => match patch.or_else(|| catalog::first_patch(instrument)) {
            Some(p) if instrument != InstrumentType::DrumRack => {
                format!("{verb} on {}", catalog::tidy(catalog::patch_name(instrument, p).unwrap_or("?")))
            }
            Some(_) => format!("{verb} the {} kit", pick.label()),
            None => format!("{verb} it"),
        },
    };
    if modal.column == Column::List && modal.has_patches(nav.add_plugins()) {
        short.push_str(" \u{b7} l picks a patch");
    }
    let key = if pick.is_available() { "enter" } else { "" };
    let x = text(buf, r.x + 1, r.y + 1, key, Style::default().fg(theme::glow().accent).bg(band).add_modifier(Modifier::BOLD)) + 1;
    text(buf, x, r.y + 1, &elide_right(&short, usize::from(r.right().saturating_sub(x + 1))), Style::default().fg(theme::highlight_val()).bg(band));
}

/// A titled frame, the picture drawn inside it on the screen's own
/// background so its curve reads the way a panel's does.
fn picture_frame(buf: &mut Buffer, r: Rect, title: &str, draw: impl FnOnce(&mut Buffer, Rect)) {
    if r.width < 12 || r.height < 4 {
        return;
    }
    let bg = theme::overlay_bg();
    super::frame_box(buf, r, Style::default().fg(lighten(bg, 12)).bg(bg));
    text(buf, r.x + 2, r.y, &elide_right(title, usize::from(r.width - 4)), theme::bright().bg(bg).add_modifier(Modifier::BOLD));
    let inner = Rect::new(r.x + 1, r.y + 1, r.width - 2, r.height - 2);
    fill(buf, inner, theme::bg_val());
    draw(buf, inner);
}

/// Words wrapped into `area` from row `y`; answers the row after them.
fn wrap_into(buf: &mut Buffer, area: Rect, mut y: u16, words: &str, style: Style) -> u16 {
    let width = usize::from(area.width);
    let mut line = String::new();
    for word in words.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            if y >= area.bottom() {
                return y;
            }
            text(buf, area.x, y, &line, style);
            y += 1;
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() && y < area.bottom() {
        text(buf, area.x, y, &elide_right(&line, width), style);
        y += 1;
    }
    y
}

/// An envelope picture's name and shape.
type Envelope = (&'static str, EnvShape);

/// One patch's envelope, by instrument and place in the bank.
type Remembered = ((InstrumentType, usize), Option<Envelope>);

thread_local! {
    /// The last envelope worked out, by instrument and patch: the card is
    /// drawn every frame, and loading a patch's panel to read it is a
    /// key's worth of work, not a frame's.
    static LAST: RefCell<Option<Remembered>> = const { RefCell::new(None) };
}

/// The amplifier envelope of `instrument` on its patch at `patch`, through
/// the instrument's own tapers, with the name its panel gives it. `None`
/// for an instrument with no ADSR on its panel (the DX7's and the Rhodes'
/// shapes are not four sliders).
fn envelope_of(instrument: InstrumentType, patch: usize) -> Option<Envelope> {
    LAST.with(|last| {
        if let Some((key, shape)) = *last.borrow() {
            if key == (instrument, patch) {
                return shape;
            }
        }
        let shape = phosphor_app::factory::sound(instrument, patch).and_then(|s| amp_envelope(instrument, &s.params));
        *last.borrow_mut() = Some(((instrument, patch), shape));
        shape
    })
}

/// Which sliders are the amplifier envelope, and the times they make. The
/// one place the card maps a panel to a picture; the device pages draw the
/// same envelopes and may take this over.
fn amp_envelope(instrument: InstrumentType, params: &[f32]) -> Option<Envelope> {
    use phosphor_dsp::{juno, jupiter, odyssey, phatty, prophet6, synth, teo5};
    type Seconds = fn(usize, f32) -> Option<f64>;
    let (label, [a, d, s, r], seconds): (&'static str, [usize; 4], Seconds) = match instrument {
        InstrumentType::Juno60 => ("ENV", [juno::P_ATTACK, juno::P_DECAY, juno::P_SUSTAIN, juno::P_RELEASE], juno::param_seconds),
        InstrumentType::Jupiter8 => ("AMP ENV", [jupiter::P_ENV2_A, jupiter::P_ENV2_D, jupiter::P_ENV2_S, jupiter::P_ENV2_R], jupiter::param_seconds),
        InstrumentType::Odyssey => ("ADSR", [odyssey::P_ATTACK, odyssey::P_DECAY, odyssey::P_SUSTAIN, odyssey::P_RELEASE], odyssey::param_seconds),
        InstrumentType::LittlePhatty => ("AMP ENV", [phatty::P_V_ATTACK, phatty::P_V_DECAY, phatty::P_V_SUSTAIN, phatty::P_V_RELEASE], phatty::param_seconds),
        InstrumentType::Synth => ("ENV 1", [synth::P_ATTACK1, synth::P_DECAY1, synth::P_SUSTAIN1, synth::P_RELEASE1], synth::param_seconds),
        InstrumentType::Prophet6 => ("AMP ENV", [prophet6::P_A_ATTACK, prophet6::P_A_DECAY, prophet6::P_A_SUSTAIN, prophet6::P_A_RELEASE], prophet6::param_seconds),
        InstrumentType::Teo5 => ("ENV 1", [teo5::P_E1_ATTACK, teo5::P_E1_DECAY, teo5::P_E1_SUSTAIN, teo5::P_E1_RELEASE], teo5::param_seconds),
        _ => return None,
    };
    let at = |i: usize| params.get(i).copied();
    Some((
        label,
        EnvShape {
            attack: seconds(a, at(a)?)?,
            decay: seconds(d, at(d)?)?,
            sustain: f64::from(at(s)?).clamp(0.0, 1.0),
            release: seconds(r, at(r)?)?,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every synth with four envelope sliders gets a picture on every
    /// patch's place in its bank, with sane times.
    #[test]
    fn the_synths_envelopes_are_read_from_their_panels() {
        for instrument in catalog::synths() {
            for patch in catalog::patches(instrument).step_by(41) {
                let Some(sound) = phosphor_app::factory::sound(instrument, patch) else { continue };
                if let Some((_, shape)) = amp_envelope(instrument, &sound.params) {
                    for t in [shape.attack, shape.decay, shape.release] {
                        assert!(t.is_finite() && (0.0..60.0).contains(&t), "{instrument:?} {patch}: {t}");
                    }
                    assert!((0.0..=1.0).contains(&shape.sustain));
                }
            }
        }
        assert!(amp_envelope(InstrumentType::Juno60, &phosphor_app::preset::defaults(InstrumentType::Juno60)).is_some());
        assert!(amp_envelope(InstrumentType::DX7, &[]).is_none());
    }
}
