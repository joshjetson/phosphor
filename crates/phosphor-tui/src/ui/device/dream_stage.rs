//! The Dream Synth's stage view (`v` on its panel, `-- STAGE --`): what a
//! player glances at between songs. The patch's name, large; the patches
//! either side in the running order; and the keyboard with each zone
//! labelled with its sound, so which hand plays which synth is plain from
//! across the stage. At 60×16 the name, the next patch and the keyboard.

use super::*;

use phosphor_app::dream::snapshot::DreamTrack;
use phosphor_app::state::elide_right;

/// The stage view for track `dream`.
pub(in crate::ui) fn render(frame: &mut Frame, area: Rect, nav: &NavState, dream: &DreamTrack, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w < 8 || h == 0 {
        return;
    }
    let panel = &nav.dream;
    let bank = panel.bank();
    let patch = dream.patch.as_ref();
    let place = patch.and_then(|p| panel.library.find(&p.id)).filter(|p| Some(p.bank) == Some(panel.bank));
    let neighbour = |step: isize| -> Option<String> {
        let at = place?.patch.checked_add_signed(step)?;
        bank?.patches.get(at).map(|p| p.name.clone())
    };
    let mut lines = Vec::new();
    let where_ = match (bank, place) {
        (Some(b), Some(p)) => format!("{} \u{b7} patch {} of {}", b.name, p.patch + 1, b.patches.len()),
        (Some(b), None) => format!("{} \u{b7} the song's own patch", b.name),
        _ => "the song's own patch".to_string(),
    };
    lines.push(Line::from(Span::styled(elide_right(&format!("  STAGE \u{b7} {where_}"), w), theme::dim())));
    let name = patch.map_or("no patch", |p| p.name.as_str());
    // Spaced capitals when they fit: the nearest a terminal has to a big
    // name.
    let spaced: String = name.to_uppercase().chars().flat_map(|c| [c, ' ']).collect();
    let big = if spaced.chars().count() + 6 <= w { spaced } else { name.to_uppercase() };
    // A favourite wears its star beside its name, as on the panel.
    let starred = patch.is_some_and(|p| nav.favourites().contains(&phosphor_app::sound_ref::SoundRef::dream(p)));
    let big = if starred { format!("\u{2605} {big}") } else { big };
    let rule = "\u{2500}".repeat(w.saturating_sub(4));
    let tall = h >= 12;
    if tall {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!("  {rule}"), theme::border_style())));
    }
    lines.push(Line::from(Span::styled(elide_right(&format!("   {big}"), w), theme::amber_bright().add_modifier(Modifier::BOLD))));
    if tall {
        lines.push(Line::from(Span::styled(format!("  {rule}"), theme::border_style())));
    }
    let before = neighbour(-1).map(|n| format!("\u{25C2} {n}")).unwrap_or_default();
    let after = neighbour(1).map(|n| format!("{n} \u{25B8}")).unwrap_or_default();
    let gap = w.saturating_sub(before.chars().count() + after.chars().count() + 4).max(1);
    let either_side = if tall { format!("  {before}{}{after}", " ".repeat(gap)) } else { format!("  next: {}", neighbour(1).unwrap_or_else(|| "\u{2014}".into())) };
    // The patch before and after: a click steps to it, as h and l do on
    // the stage.
    if let Ok(y) = u16::try_from(lines.len()).map(|y| area.y + y) {
        let patch_row = Control::DreamRow(phosphor_app::state::dream_panel::Row::Patch);
        let (b, a) = (before.chars().count() as u16, after.chars().count() as u16);
        if tall && b > 0 {
            hits.add(Rect::new(area.x + 2, y, b, 1).intersection(area), Target::Nudge(patch_row, false));
        }
        if a > 0 || !tall {
            let x = if tall { area.x + 2 + b + gap as u16 } else { area.x + 2 };
            let width = if tall { a } else { either_side.chars().count() as u16 };
            hits.add(Rect::new(x, y, width, 1).intersection(area), Target::Nudge(patch_row, true));
        }
    }
    lines.push(Line::from(Span::styled(elide_right(&either_side, w), theme::normal())));
    if let Some(p) = patch.filter(|p| !p.layers.is_empty()) {
        if h > lines.len() + 2 {
            lines.push(Line::from(""));
        }
        super::dream_keyboard::lines(&mut lines, nav, &p.layers, w, true);
    }
    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
}
