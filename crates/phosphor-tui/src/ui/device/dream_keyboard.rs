//! The Dream panel's keyboard: A0 to C8 across the pane, a bar a layer in
//! the layer's colour under the keys its zone answers, and the keys held
//! now lit on every bar they sound — where each synth lives, at a glance.
//!
//! One cell a semitone when the pane is 88 cells wide or more, otherwise
//! as many semitones a cell as it takes to fit; a cell is a layer's when
//! any key in it is.

use super::*;

use phosphor_app::dream::Layer;

/// The keys drawn: a piano's, A0 to C8.
const LOW: usize = 21;
const HIGH: usize = 108;

/// The ruler and a bar a layer, onto `lines`; with `labelled`, each bar
/// carries its layer's name inside its zone — the stage view's big labels.
pub(in crate::ui) fn lines(lines: &mut Vec<Line<'static>>, nav: &NavState, layers: &[Layer], w: usize, labelled: bool) {
    let room = w.saturating_sub(4).max(1);
    let keys = HIGH - LOW + 1;
    let per = keys.div_ceil(room);
    let cells = keys.div_ceil(per);
    let held = nav.live_keys.bits();
    let cell_keys = |c: usize| (LOW + c * per)..(LOW + (c + 1) * per).min(HIGH + 1);
    let lit = |c: usize| cell_keys(c).any(|k| held & (1u128 << k) != 0);
    // The ruler: the C's named where they fit, held keys lit.
    let mut ruler = vec![' '; cells];
    for c in 0..cells {
        if let Some(k) = cell_keys(c).find(|k| k % 12 == 0) {
            let name = phosphor_app::dream::note_name(k as i32);
            if name.chars().count() <= cells - c && ruler[c..].iter().take(name.len() + 1).all(|&ch| ch == ' ') {
                for (i, ch) in name.chars().enumerate() {
                    ruler[c + i] = ch;
                }
            }
        }
    }
    let mut spans = vec![Span::raw("    ")];
    for (c, ch) in ruler.into_iter().enumerate() {
        let style = if lit(c) { theme::amber_bright().add_modifier(Modifier::REVERSED) } else { theme::dim() };
        spans.push(Span::styled(ch.to_string(), style));
    }
    lines.push(Line::from(spans));
    for (i, layer) in layers.iter().enumerate() {
        let colour = super::dream::layer_colour(i);
        let mut spans = vec![Span::styled(format!("  {} ", i + 1), Style::default().fg(colour))];
        let (lo, hi) = (usize::from(layer.zone.low), usize::from(layer.zone.high));
        let mine = |c: usize| cell_keys(c).any(|k| (lo..=hi).contains(&k));
        // The label, from the zone's first cell on, as far as the zone goes.
        let first = (0..cells).find(|&c| mine(c));
        // A layer that holds says so first, read from across the stage.
        let hold = if layer.mix.hold { "HOLD \u{b7} " } else { "" };
        let label: Vec<char> = if labelled { format!(" {hold}{} ", layer.label()).chars().collect() } else { Vec::new() };
        for c in 0..cells {
            let mine = mine(c);
            let style = match (mine, layer.mix.muted, lit(c)) {
                (false, ..) => theme::dim(),
                (true, true, _) => theme::dim(),
                (true, false, true) => Style::default().fg(colour).add_modifier(Modifier::REVERSED | Modifier::BOLD),
                (true, false, false) if labelled => Style::default().fg(theme::bg_val()).bg(colour).add_modifier(Modifier::BOLD),
                (true, false, false) => Style::default().fg(colour),
            };
            let text = match first.and_then(|f| c.checked_sub(f)).and_then(|i| label.get(i)) {
                Some(ch) if mine => ch.to_string(),
                _ if mine && labelled => " ".to_string(),
                _ if mine => "\u{2580}".to_string(),
                _ => "\u{00b7}".to_string(),
            };
            spans.push(Span::styled(text, style));
        }
        lines.push(Line::from(spans));
    }
}
