//! UI rendering: clip view — the side column (the synth's controls or the
//! track's chain) beside whatever the main tab shows. Its strip of tabs is
//! [`tabs`].

use super::*;

mod tabs;
#[cfg(test)]
mod panel_labels;

pub(super) use tabs::render_clip_view_tabs;

pub(super) fn render_clip_view(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot, hits: &mut HitMap) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(FX_PANEL_W), // FX panel
            Constraint::Length(1),          // separator
            Constraint::Min(10),           // piano roll / clip content
        ])
        .split(area);
    // Either side is its tab: a click there goes to what it shows.
    hits.add(cols[0], Target::Tab(ViewTab::Side(nav.clip_view.fx_panel_tab)));
    hits.add(cols[2], Target::Tab(ViewTab::Main(nav.clip_view.clip_tab)));

    render_fx_panel(frame, cols[0], nav, hits);

    let sep: Vec<Line> = (0..area.height)
        .map(|_| Line::from(Span::styled("\u{2502}", theme::border_style())))
        .collect();
    frame.render_widget(Paragraph::new(sep), cols[1]);

    match nav.clip_view.clip_tab {
        ClipTab::InstConfig => match (nav.current_track().and_then(|t| t.external_out()), nav.current_track().and_then(|t| t.dream_track())) {
            (Some(ext), _) => super::device::external::render(frame, cols[2], nav, ext, hits),
            (_, Some(dream)) => super::device::dream::render(frame, cols[2], nav, dream, hits),
            (None, None) => super::device::inst::render(frame, cols[2], nav, hits),
        },
        ClipTab::Settings => render_settings(frame, cols[2], nav),
        // An audio track has no notes: its clip view is the recording's.
        // Its take editor, while it is open on the clip shown.
        ClipTab::PianoRoll if nav.clip_view_is_audio() => {
            if nav.pitch_is_shown() {
                super::pitch_view::render_pitch_view(frame, cols[2], nav, snap, hits);
            } else {
                render_audio_panel(frame, cols[2], nav, hits);
            }
        }
        ClipTab::PianoRoll => {
            // The note inspector, on a screen wide enough to spare it.
            let side = super::note_inspector::inspector_width(area.width);
            let roll = Rect { width: cols[2].width.saturating_sub(side), ..cols[2] };
            render_piano_roll(frame, roll, nav, snap, hits);
            if side > 0 {
                super::note_inspector::render(frame, Rect { x: roll.right(), width: side, ..cols[2] }, nav, snap);
            }
        }
        ClipTab::Sequencer => render_sequencer(frame, cols[2], nav, snap, hits),
        ClipTab::Pads => sampler::render_pads(frame, cols[2], nav, hits),
        ClipTab::Fx => fx::render_fx_panel(frame, cols[2], nav, hits),
        ClipTab::Strip => super::strip_panel::render(frame, cols[2], nav, hits),
    }
}

pub(super) fn render_fx_panel(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let h = area.height as usize;
    let w = area.width as usize;
    if h == 0 || w == 0 { return; }

    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::FxPanel;

    let mut lines: Vec<Line> = Vec::new();

    // Synth tab: the same parameters the [inst] tab draws, in the width this
    // column has. How each one reads is `params`' answer, not this panel's —
    // two panels showing the same control differently is how one of them
    // ends up wrong.
    // While the `[inst]` tab beside this column shows the controls, the
    // column is their index rather than a second copy of them.
    if nav.synth_column_is_index() {
        super::device::inst::render_index(frame, area, nav, focused, hits);
        return;
    }
    if nav.clip_view.fx_panel_tab == FxPanelTab::Synth {
        // Whose controls these are is `NavState::panel`'s answer, not this
        // strip's: while source mode has the track's plugin slot on loan, the
        // instrument in the slot is the one a pad is being recorded from, and
        // a strip still drawing the sampler's two globals would be editing
        // one instrument under another one's labels.
        let view = nav.panel();
        let instrument = view.as_ref().map(|v| v.instrument);
        let values: &[f32] = view.as_ref().map_or(&[], |v| v.params);
        let plugin = view.as_ref().and_then(|v| v.plugin);

        if let Some(reason) = instrument.and_then(InstrumentType::plugin).and_then(|id| crate::ui::missing_reason(id, plugin)) {
            lines.extend(crate::ui::missing_lines(&reason, w));
        } else if let Some(ext) = nav.current_track().and_then(|t| t.external_out()) {
            // An external synth's sound is the synth's: what this column can
            // say is where its notes go, and where to change that.
            let word = format!("  MIDI out \u{b7} {} ch {}", ext.port_label(), ext.channel + 1);
            lines.push(Line::from(Span::styled(phosphor_app::state::elide_right(&word, w), theme::dim())));
            lines.push(Line::from(Span::styled(phosphor_app::state::elide_right("  [inst] tab: port, program", w), theme::dim())));
        } else if let Some(dream) = nav.current_track().and_then(|t| t.dream_track()) {
            // A Dream Synth's sound is its patch's layers: this column
            // names the patch and says where its table is.
            let name = dream.patch.as_ref().map_or("no patch yet", |p| p.name.as_str());
            let layers = dream.patch.as_ref().map_or(0, |p| p.layers.len());
            let word = format!("  DREAM \u{b7} {name} \u{b7} {layers} layers");
            lines.push(Line::from(Span::styled(phosphor_app::state::elide_right(&word, w), theme::dim())));
            lines.push(Line::from(Span::styled(phosphor_app::state::elide_right("  [inst] tab: banks, layers", w), theme::dim())));
        } else if values.is_empty() {
            let audio = nav.current_track().is_some_and(|t| t.is_audio());
            let word = if audio { "  audio track \u{b7} no instrument" } else { "  (no instrument)" };
            lines.push(Line::from(Span::styled(word, theme::dim())));
        } else {
            let names = phosphor_app::param_names::panel_names(instrument);
            let count = values.len().min(names.len());

            let visible_rows = h.saturating_sub(2);
            let cursor = nav.clip_view.synth_param_cursor;
            // The bank row over a one-knob program control is a row of its
            // own here too, the row the cursor is on counted with it.
            let bank = params::bank_row(instrument, &values[..count]);
            let bank_at = bank.as_ref().map(|b| b.program);
            let on_bank = nav.on_bank_row();
            let cursor_row = cursor + usize::from(bank_at.is_some_and(|b| b < cursor || (b == cursor && !on_bank)));
            let scroll_offset = (cursor_row + 1).saturating_sub(visible_rows);
            let rows = (0..count).flat_map(|i| (bank_at == Some(i)).then_some(None).into_iter().chain([Some(i)]));

            let reading_w = params::reading_width(w);
            for row in rows.skip(scroll_offset).take(visible_rows) {
                let Some(i) = row else {
                    let program = bank_at.unwrap_or(0);
                    let is_cur = focused && cursor == program && on_bank;
                    hits.line(area, lines.len(), Target::Control(Control::StripBank(program)));
                    let indicator = if is_cur { "\u{25B6}" } else { " " };
                    let name_s = if is_cur { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
                    // The line's own room: past the marker (3), the name
                    // (8) and the space before the reading.
                    let room = w.saturating_sub(12);
                    let reading = bank.as_ref().map_or(String::new(), |b| b.reading(room));
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {indicator} "), name_s),
                        Span::styled(format!("{:<8}", params::BANK_ROW_NAME), name_s),
                        Span::styled(format!(" {reading}"), if is_cur { theme::amber() } else { theme::dim() }),
                    ]));
                    continue;
                };
                let val = values[i];
                let is_cur = focused && cursor == i && !on_bank;
                hits.line(area, lines.len(), Target::Control(Control::Strip(i)));
                if is_cur {
                    crate::pixels::light(Rect { y: area.y + lines.len() as u16, height: 1, ..area }.intersection(area), crate::pixels::FOCUS);
                }
                let name = params::control_name(&names, instrument, values, i);
                let name = name.as_str();

                let indicator = if is_cur { "\u{25B6}" } else { " " };
                let name_s = if is_cur { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
                let dim_s = if is_cur { theme::amber() } else { theme::dim() };

                if let Some(label) = params::selector_label(nav, instrument, values, i) {
                    // A table the song names that could not be found reads
                    // red here as on the panel.
                    let label_s = if params::missing_table(nav, i) { crate::ui::missing_style() } else { dim_s };
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {indicator} "), name_s),
                        Span::styled(format!("{name:<8}"), name_s),
                        Span::styled(format!(" {label}"), label_s),
                    ]));
                } else {
                    // Marker, name, a space either side of the bar and
                    // the reading's room: the bar is the same width on
                    // every row, whatever its number says, so the rows
                    // line up as a column of faders.
                    let bar_w = w.saturating_sub(13 + reading_w).min(10);
                    let reading = params::fit_reading(&params::value_text(instrument, values, i, plugin), reading_w);
                    // A number that still will not fit takes its room from the bar.
                    let bar_w = bar_w.min(w.saturating_sub(13 + reading.chars().count()));
                    let mark = super::lfo::Mark::on_panel(nav, i);
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {indicator} "), name_s),
                        Span::styled(mark.name(name, 8), name_s),
                        Span::styled(" ", theme::bg()),
                        Span::styled(params::bar(val, bar_w, mark.swing), if is_cur { theme::amber() } else { theme::muted() }),
                        Span::styled(format!(" {reading}"), dim_s),
                    ]));
                }
            }

            if params::user_kit_note(nav).is_some() {
                lines.push(Line::from(Span::styled("  plays its own samples", theme::muted())));
            }

            // Controls hint
            if focused {
                lines.push(Line::from(""));
                lines.push(Line::from(vec![
                    Span::styled("  h/l", theme::quiet()),
                    Span::styled(" adjust  ", theme::muted()),
                    Span::styled("jk", theme::quiet()),
                    Span::styled(" select", theme::muted()),
                ]));
            }
        }
    } else {
        // TrackFx tab: the chain. Its own module, because a slot list and
        // the panels behind the slots are one feature and belong together.
        lines.truncate(h);
        if !lines.is_empty() {
            frame.render_widget(Paragraph::new(lines), area);
        }
        fx::render_fx_chain(frame, area, nav, focused, hits);
        return;
    }

    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
    super::kit::slider_px::sliders(frame.buffer_mut(), area);
}

// ── Settings Panel ──

fn render_settings(frame: &mut Frame, area: Rect, nav: &NavState) {
    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    let pr = &nav.clip_view.piano_roll;
    let cursor = pr.settings_cursor;

    let items: Vec<(&str, String)> = vec![
        ("Grid", pr.grid.label().to_string()),
        ("Snap", if pr.snap_enabled { "on".into() } else { "off".into() }),
        ("Velocity", format!("{}", pr.default_velocity)),
        ("Rec quant", pr.record_quantize.map_or("off".to_string(), |g| g.label().to_string())),
        ("Follow", if pr.follow { "on".into() } else { "off".into() }),
    ];

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        "  Piano Roll Settings",
        if focused { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::dim() },
    )));
    lines.push(Line::from(""));

    for (i, (label, value)) in items.iter().enumerate() {
        let is_cur = focused && i == cursor;
        let label_style = if is_cur { theme::amber_bright() } else { theme::normal() };
        let value_style = if is_cur {
            Style::default().fg(theme::glow().amber_ink).bg(theme::amber_val())
        } else {
            theme::muted()
        };
        let arrow = if is_cur { "\u{25B8} " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(arrow, label_style),
            Span::styled(format!("{:<10}", label), label_style),
            Span::styled(format!(" {}", value), value_style),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("  h/l to adjust, j/k to navigate", theme::dim())));
    if focused {
        lines.push(Line::from(Span::styled(
            format!("  Edit mode: Space+E ({})", if pr.edit_mode { "active" } else { "off" }),
            theme::muted(),
        )));
    }

    frame.render_widget(Paragraph::new(lines), area);
}
