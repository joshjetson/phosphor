//! UI rendering: the clip view of a strip with no clips — a return, the
//! master, a group.
//!
//! The left column is the `[trk fx]` rack every strip shares (see
//! `fx::render_fx_chain`); the right side is the open effect's panel, or
//! the strip's own page: who feeds a return, the master's levels, what a
//! group holds. See `phosphor_app::state::strip_panel`.

use super::*;

/// The tabs over a strip's clip view: its rack, an open effect, its page.
pub(super) fn render_tabs(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let focused = nav.focused_pane == Pane::ClipView;
    hits.add(area, Target::Pane(Pane::ClipView));
    let tab_style = |active: bool| {
        if active {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if focused {
            theme::normal()
        } else {
            theme::dim()
        }
    };
    let mut spans: Vec<Span> = vec![
        Span::styled("\u{00B3}", if focused { theme::amber_bright() } else { theme::dim() }),
        Span::styled(" ", theme::bg()),
    ];
    let cv = &nav.clip_view;
    let mut tabs = vec![(ViewTab::Side(FxPanelTab::TrackFx), FxPanelTab::TrackFx.label(), cv.focus == ClipViewFocus::FxPanel)];
    if cv.fx.slot.is_some() || cv.fx.midi_slot.is_some() {
        tabs.push((ViewTab::Main(ClipTab::Fx), ClipTab::Fx.label(), cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == ClipTab::Fx));
    }
    let page = cv.focus == ClipViewFocus::PianoRoll && cv.clip_tab == ClipTab::Strip;
    tabs.push((ViewTab::Main(ClipTab::Strip), nav.strip_tab_label(), page));
    for (i, (tab, label, active)) in tabs.into_iter().enumerate() {
        if i == 1 {
            spans.push(Span::styled(" \u{2502} ", theme::border_style()));
        }
        let label = Span::styled(format!("[{label}]"), tab_style(active));
        let x = spans.iter().map(Span::width).sum::<usize>() as u16;
        hits.add(Rect::new(area.x.saturating_add(x), area.y, label.width() as u16, 1).intersection(area), Target::Tab(tab));
        spans.push(label);
        spans.push(Span::styled(" ", theme::bg()));
    }
    if let Some(title) = strip_title(nav) {
        spans.push(Span::styled(format!(" {title}"), theme::normal()));
    }
    frame.render_widget(Paragraph::new(fit_line(Line::from(spans), usize::from(area.width))), area);
}

/// What the strip is, in the words of its tab line: `RVB · return A · send
/// bus`, `MASTER · whole mix`. A return and the master look alike — no
/// clips, a rack, a page — so each says how sound reaches it: a player
/// once filled a return believing it was the master and heard nothing.
fn strip_title(nav: &NavState) -> Option<String> {
    let track = nav.current_track()?;
    Some(match track.return_slot() {
        Some(slot) => {
            let letter = nav.return_letter(slot)?;
            format!("{} \u{00b7} return {letter} \u{00b7} send bus", nav.return_name(slot)?.to_uppercase())
        }
        None if track.is_master() => "MASTER \u{00b7} whole mix".into(),
        None => format!("{} \u{00b7} group", track.name.to_uppercase()),
    })
}

/// The strip's own page.
pub(super) fn render(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (usize::from(area.width), usize::from(area.height));
    if w == 0 || h == 0 {
        return;
    }
    let Some(track) = nav.current_track() else { return };
    if track.is_master() {
        return super::master_panel::render(frame, area, nav, hits);
    }
    let mut lines: Vec<Line> = Vec::new();
    match track.return_slot() {
        Some(slot) => feeders(&mut lines, area, nav, slot, w, hits),
        None => {
            let held = nav.group_members(nav.track_cursor);
            lines.push(Line::from(Span::styled(format!(" {} tracks play into this group", held.len()), theme::normal())));
            for member in held {
                let name = nav.tracks.get(member).map_or("", |t| t.name.as_str());
                hits.line(area, lines.len(), Target::Track(member, TrackElement::Label));
                lines.push(Line::from(Span::styled(format!("   {name}"), theme::dim())));
            }
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(" a adds an effect \u{00b7} h the rack", theme::dim())));
    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
}

/// A return's page: every track that sends to it and how much, so the one
/// question a return raises — who is in the reverb? — is answered where
/// the reverb is.
fn feeders(lines: &mut Vec<Line>, area: Rect, nav: &NavState, slot: phosphor_core::fx::ReturnSlot, w: usize, hits: &mut HitMap) {
    let letter = nav.return_letter(slot).unwrap_or('?');
    let fed: Vec<(usize, f32)> = nav.return_feeds(slot).collect();
    if fed.is_empty() {
        lines.push(Line::from(Span::styled(" nothing sends here yet", theme::normal())));
        lines.push(Line::from(Span::styled(format!(" turn a track's send {letter} up"), theme::dim())));
        return;
    }
    // Where the sends are taken, beside how many: the one thing about them
    // the bars below do not show.
    let pre = nav.return_row(slot).is_some_and(|row| nav.tracks[row].pre_fader);
    let tap = if pre { "before the faders (pre)" } else { "after the faders (post)" };
    lines.push(Line::from(vec![
        Span::styled(format!(" fed by {}", fed.len()), theme::normal()),
        Span::styled(format!(" \u{00b7} {tap}"), theme::dim()),
    ]));
    // Name, a bar and the amount, the bar taking what room is left.
    let bar_w = w.saturating_sub(18).clamp(4, 40);
    for (row, gain) in fed {
        let name = phosphor_app::state::elide_right(&nav.tracks[row].name, 8);
        hits.line(area, lines.len(), Target::Track(row, TrackElement::Label));
        let percent = phosphor_app::sends::percent(gain) / 100.0;
        lines.push(Line::from(vec![
            Span::styled(format!("   {name:<8} "), theme::normal()),
            Span::styled(super::kit::meter::send_bar(percent, bar_w, None), theme::muted()),
            Span::styled(format!(" {:>4}", phosphor_app::sends::words(gain)), theme::dim()),
        ]));
    }
}
