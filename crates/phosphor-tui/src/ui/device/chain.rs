//! The chain across the top of a device's page: the instrument and each
//! effect as a tile with a small picture of what it is doing, the open one
//! framed and an effect's preset in its bottom edge — or, where the pane is
//! short, one line of their names and the open effect's preset.
//!
//! The tiles' pictures are each device's own picture drawn small, the same
//! functions its panel and its face call, so a tile never shows a sound the
//! device is not making.

use phosphor_app::device::sections::Picture;
use phosphor_app::device::DeviceRef;
use phosphor_app::state::NavState;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use super::inst_pictures::{self as pictures, Sound};
use crate::theme;
use crate::ui::hit::{HitMap, List, Target};
use crate::ui::kit::{put_char, put_str};

/// Rows a pane needs before the chain is drawn as tiles rather than a line.
const TILES_FROM_ROWS: u16 = 24;
/// A tile's rows: its top edge with the name, two of picture, its bottom.
const TILE_ROWS: u16 = 4;

/// What a device is called on the chain.
fn name(nav: &NavState, device: DeviceRef) -> String {
    match device {
        DeviceRef::Instrument => nav.panel().map_or_else(String::new, |v| v.instrument.label().into_owned()),
        DeviceRef::Effect(slot) => nav.fx_chain_here().get(slot).map_or_else(String::new, |fx| fx.fx_type.label().into_owned()),
    }
}

/// The preset an effect was last loaded from, when it was.
fn preset(nav: &NavState, device: DeviceRef) -> Option<String> {
    match device {
        DeviceRef::Instrument => None,
        DeviceRef::Effect(slot) => nav.fx_chain_here().get(slot)?.preset.as_ref().map(phosphor_app::sound_ref::SoundRef::name),
    }
}

/// Whether a device is in the signal path: a bypassed effect is not.
fn active(nav: &NavState, device: DeviceRef) -> bool {
    match device {
        DeviceRef::Instrument => true,
        DeviceRef::Effect(slot) => nav.fx_chain_here().get(slot).is_some_and(|fx| fx.is_active()),
    }
}

/// Draw the chain along the top of `area`, answering how many rows it took.
/// Each device is a place a click opens it, as `{` and `}` walk to it.
pub(crate) fn render(buf: &mut Buffer, area: Rect, nav: &NavState, hits: &mut HitMap) -> u16 {
    let devices = nav.devices();
    if devices.is_empty() || area.height < 3 {
        return 0;
    }
    if area.height >= TILES_FROM_ROWS && area.width >= 40 {
        tiles(buf, area, nav, &devices, hits);
        TILE_ROWS
    } else {
        line(buf, area, nav, &devices, hits);
        1
    }
}

/// `Pad ▸ Juno-60 eq comp`, the open device lit.
fn line(buf: &mut Buffer, area: Rect, nav: &NavState, devices: &[DeviceRef], hits: &mut HitMap) {
    // Whose chain: the circle's, on the playground's fx panel; a Dream
    // layer's, while it has the rack.
    let track = match (nav.loop_fx(), nav.layer_rack()) {
        (Some(circle), _) => circle.name.clone(),
        (None, Some((_, layer))) => format!("layer {}", layer + 1),
        (None, None) => nav.current_track().map_or_else(String::new, |t| t.name.clone()),
    };
    let mut x = put_str(buf, area.x, area.y, &format!("{track} \u{25B8}"), theme::muted());
    for (i, &device) in devices.iter().enumerate() {
        let open = nav.device_open() == Some(device);
        let style = if open {
            Style::default().fg(theme::bg_val()).bg(theme::glow().accent).add_modifier(Modifier::BOLD)
        } else if active(nav, device) {
            theme::normal()
        } else {
            theme::dim()
        };
        let label = phosphor_app::state::elide_right(&name(nav, device), 10);
        if x + label.chars().count() as u16 + 1 > area.right() {
            put_str(buf, x + 1, area.y, "\u{2026}", theme::dim());
            break;
        }
        let start = x + 1;
        x = put_str(buf, start, area.y, &label, style);
        hits.add(Rect::new(start, area.y, x - start, 1), Target::Row(List::Devices, i));
    }
    // The open effect's preset after them all, where there is room.
    if let Some(name) = nav.device_open().and_then(|open| preset(nav, open)) {
        let room = usize::from(area.right().saturating_sub(x + 3));
        if room >= 4 {
            put_str(buf, x + 1, area.y, &format!("\u{00b7} {}", phosphor_app::state::elide_right(&name, room)), theme::muted());
        }
    }
}

/// A row of tiles, each a framed name and a picture.
fn tiles(buf: &mut Buffer, area: Rect, nav: &NavState, devices: &[DeviceRef], hits: &mut HitMap) {
    let n = devices.len() as u16;
    let tile_w = ((area.width.saturating_sub(n)) / n).clamp(8, 22);
    let mut x = area.x;
    for (i, &device) in devices.iter().enumerate() {
        if x + tile_w > area.right() {
            put_str(buf, x, area.y + 1, "\u{2026}", theme::dim());
            break;
        }
        let r = Rect::new(x, area.y, tile_w, TILE_ROWS);
        tile(buf, r, nav, device, i + 1);
        hits.add(r, Target::Row(List::Devices, i));
        x += tile_w;
        if i + 1 < devices.len() {
            put_char(buf, x, area.y + 2, '\u{25B6}', theme::normal());
            x += 1;
        }
    }
}

/// One tile: a box, its number and name in the top edge, `off` when
/// bypassed, and the device's picture inside.
fn tile(buf: &mut Buffer, r: Rect, nav: &NavState, device: DeviceRef, number: usize) {
    let open = nav.device_open() == Some(device);
    let on = active(nav, device);
    let edge = Style::default()
        .fg(if open { theme::glow().accent } else { theme::lighten(theme::bg_val(), 14) })
        .bg(theme::bg_val());
    for x in r.x..r.right() {
        put_char(buf, x, r.y, '\u{2500}', edge);
        put_char(buf, x, r.bottom() - 1, '\u{2500}', edge);
    }
    for y in r.y..r.bottom() {
        put_char(buf, r.x, y, '\u{2502}', edge);
        put_char(buf, r.right() - 1, y, '\u{2502}', edge);
    }
    for (x, y, ch) in [(r.x, r.y, '\u{250C}'), (r.right() - 1, r.y, '\u{2510}'), (r.x, r.bottom() - 1, '\u{2514}'), (r.right() - 1, r.bottom() - 1, '\u{2518}')] {
        put_char(buf, x, y, ch, edge);
    }
    let name_style = if open {
        Style::default().fg(theme::glow().accent).bg(theme::bg_val()).add_modifier(Modifier::BOLD)
    } else if on {
        theme::bright()
    } else {
        theme::dim()
    };
    let room = usize::from(r.width.saturating_sub(4 + if on { 0 } else { 4 }));
    let x = put_str(buf, r.x + 1, r.y, &number.to_string(), theme::dim());
    put_str(buf, x + 1, r.y, &phosphor_app::state::elide_right(&name(nav, device), room.saturating_sub(2)), name_style);
    if !on {
        put_str(buf, r.right() - 4, r.y, "off", theme::dim());
    }
    // The preset it was loaded from, in its bottom edge.
    if let Some(name) = preset(nav, device) {
        let room = usize::from(r.width.saturating_sub(4));
        put_str(buf, r.x + 1, r.bottom() - 1, &phosphor_app::state::elide_right(&name, room), theme::muted());
    }
    let inner = Rect::new(r.x + 1, r.y + 1, r.width.saturating_sub(2), r.height.saturating_sub(2));
    thumb(buf, inner, nav, device);
}

/// A device's picture at the size of a postage stamp.
pub(crate) fn thumb(buf: &mut Buffer, area: Rect, nav: &NavState, device: DeviceRef) {
    let Some(ink) = super::ink_here(nav) else { return };
    match device {
        DeviceRef::Instrument => {
            let Some(view) = nav.panel() else { return };
            if matches!(phosphor_app::device::pictures::pictures(view.instrument, 0), Some(phosphor_app::device::pictures::Pictures::Fm)) {
                super::fm::tile(buf, area, view.params, ink);
                return;
            }
            // The thumbnail draws the first layer: a CS-80's Channel I.
            let sound = Sound {
                instrument: view.instrument,
                params: view.params,
                sample_rate: f64::from(nav.sample_rate.max(8_000)),
                layer: 0,
                curves: nav.wavetable_curves(),
                user: nav.wavetable_user_tables(),
                struck: None,
            };
            pictures::draw(buf, area, sound, Picture::Filter, ink, false, None);
        }
        DeviceRef::Effect(slot) => crate::ui::fx::thumb(buf, area, nav, slot, ink),
    }
}
