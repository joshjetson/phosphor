//! UI rendering: clip view.

use super::*;

pub(super) fn render_clip_view_tabs(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    // A return, the master or a group has a rack and a page, no more.
    if nav.strip_view() {
        return super::strip_panel::render_tabs(frame, area, nav, hits);
    }
    let focused = nav.focused_pane == Pane::ClipView;

    // The strip focuses the clip view; each tab lies on top, where its
    // label lands.
    hits.add(area, Target::Pane(Pane::ClipView));
    let mut tab_hit = |spans: &[Span], label: &Span, tab: ViewTab| {
        let x = spans.iter().map(Span::width).sum::<usize>() as u16;
        let rect = Rect::new(area.x.saturating_add(x), area.y, label.width() as u16, 1).intersection(area);
        hits.add(rect, Target::Tab(tab));
    };

    // Left tabs (FX panel)
    let mut spans: Vec<Span> = Vec::new();
    let buf3_style = if focused { theme::amber_bright() } else { theme::dim() };
    spans.push(Span::styled("\u{00B3}", buf3_style)); // superscript 3
    spans.push(Span::styled(" ", theme::bg()));

    for tab in [FxPanelTab::TrackFx, FxPanelTab::Synth] {
        let active = nav.clip_view.fx_panel_tab == tab && nav.clip_view.focus == ClipViewFocus::FxPanel;
        let s = if active { theme::amber_bright().add_modifier(Modifier::BOLD) }
            else if focused { theme::normal() }
            else { theme::dim() };
        let label = Span::styled(format!("[{}]", tab.label()), s);
        tab_hit(&spans, &label, ViewTab::Side(tab));
        spans.push(label);
        spans.push(Span::styled(" ", theme::bg()));
    }

    spans.push(Span::styled(" \u{2502} ", theme::border_style()));

    // Right tabs (step grid / inst config / piano / settings). The grid is
    // only a tab on a track that has a sequencer on it, and it comes first
    // because on those tracks it is the tab being worked in.
    let has_sequencer = nav.current_track().is_some_and(|t| t.sequencer.is_some());
    let mut tabs: Vec<ClipTab> = Vec::new();
    if has_sequencer {
        tabs.push(ClipTab::Sequencer);
    }
    // And the pad map on the same terms: a sampler's kit is what that
    // track is worked on, so its tab leads too.
    if nav.current_track().is_some_and(|t| t.sampler.is_some()) {
        tabs.push(ClipTab::Pads);
    }
    // An effect's panel is a tab only while a slot is open in it: a tab for a
    // panel with no effect behind it is a tab that shows nothing.
    if nav.clip_view.fx.slot.is_some() || nav.clip_view.fx.midi_slot.is_some() {
        tabs.push(ClipTab::Fx);
    }
    tabs.extend(ClipTab::ALL.iter().copied());

    // On an audio track the roll's tab holds its takes, and says so.
    let audio = nav.current_track().is_some_and(TrackState::is_audio);
    for tab in &tabs {
        let active = nav.clip_view.clip_tab == *tab && nav.clip_view.focus == ClipViewFocus::PianoRoll;
        let s = if active { theme::amber_bright().add_modifier(Modifier::BOLD) }
            else if focused { theme::normal() }
            else { theme::dim() };
        let label = if audio && *tab == ClipTab::PianoRoll { "takes" } else { tab.label() };
        let label = Span::styled(format!("[{label}]"), s);
        tab_hit(&spans, &label, ViewTab::Main(*tab));
        spans.push(label);
        spans.push(Span::styled(" ", theme::bg()));
    }

    // The roll's clip is named where the roll's track is the one in view:
    // on the roll itself, or on a tab of that track. A tab of another
    // track — its effect's panel, its settings — names that track instead,
    // not a clip it does not hold.
    let roll_track = nav.clip_view_target.map(|(t, _)| t);
    let names_clip = nav.clip_view.clip_tab == ClipTab::PianoRoll || roll_track == Some(nav.track_cursor);
    // (The step grid names its track itself, below.)
    if !names_clip && nav.clip_view.clip_tab != ClipTab::Sequencer {
        if let Some(t) = nav.current_track() {
            spans.push(Span::styled(format!(" {}", t.name.to_uppercase()), theme::normal()));
        }
    }
    if let Some(t) = nav.active_clip_track().filter(|_| names_clip) {
        let total_clips = t.clips.len();
        if let Some(c) = nav.active_clip() {
            let clip_num = nav.clip_view_target.map(|(_, ci)| ci + 1).unwrap_or(c.number);
            let on_roll = nav.clip_view.clip_tab == ClipTab::PianoRoll && !audio;
            // ◀ and ▶ either side step to the track's clip before and
            // after, as ( and ) do, without leaving the roll; then which
            // bars the roll shows, how far it is zoomed, and a follow the
            // player's scroll has paused. Too narrow for the words — a
            // 60-column screen — it says the same in figures.
            let arrows = on_roll && total_clips > 1;
            let (prev, next) = if arrows { (Some(Target::RollClip(false)), Some(Target::RollClip(true))) } else { (None, None) };
            let glyph = |on: bool, g: &'static str| if on { g } else { "" };
            let pr = &nav.clip_view.piano_roll;
            let mut words = String::new();
            if on_roll {
                words = format!(" \u{00B7} {}", nav.roll_view_words().unwrap_or_default());
                if let Some(zoom) = pr.zoom.words() {
                    words = format!("{words} \u{00B7} zoom {zoom}");
                }
                if pr.follow_is_paused() {
                    words = format!("{words} \u{00B7} follow paused: g");
                }
            }
            let full: [(String, Option<Target>); 5] = [
                (format!(" {} \u{00B7} ", t.name.to_uppercase()), None),
                (glyph(arrows, "\u{25C0} ").to_string(), prev),
                (format!("clip {clip_num}/{total_clips}"), None),
                (glyph(arrows, " \u{25B6}").to_string(), next),
                (words, None),
            ];
            let figures = match nav.roll_view_bars().filter(|_| on_roll) {
                Some((a, b, _, _)) if a == b => format!(" {a}"),
                Some((a, b, _, _)) => format!(" {a}-{b}"),
                None => String::new(),
            };
            let short: [(String, Option<Target>); 5] = [
                (String::new(), None),
                (glyph(arrows, "\u{25C0}").to_string(), prev),
                (format!("{clip_num}/{total_clips}"), None),
                (glyph(arrows, "\u{25B6}").to_string(), next),
                (figures, None),
            ];
            let used: usize = spans.iter().map(Span::width).sum();
            let wide: usize = full.iter().map(|(s, _)| s.chars().count()).sum();
            let parts = if on_roll && used + wide > usize::from(area.width) { short } else { full };
            for (text, target) in parts {
                if text.is_empty() {
                    continue;
                }
                if let Some(target) = target {
                    // The glyph's own cell, past any space before it.
                    let x = spans.iter().map(Span::width).sum::<usize>() + text.find(|c: char| c != ' ').unwrap_or(0);
                    let rect = Rect::new(area.x.saturating_add(x as u16), area.y, 1, 1).intersection(area);
                    hits.add(rect, target);
                }
                let style = if target.is_some() { theme::amber() } else { theme::normal() };
                spans.push(Span::styled(text, style));
            }
            // A looped clip's roll is one time round; the header says how
            // long that is and how often the span plays it.
            if let Some(period) = c.loop_ticks {
                let words = crate::state::span_words(&nav.tempo, c.start_tick, c.start_tick + period);
                spans.push(Span::styled(format!(" \u{00B7} loop {words} {}", c.repeats_words()), theme::normal()));
            }
            // A pattern clip names its text, and `"` edits it.
            if let Some(text) = c.pattern_text() {
                spans.push(Span::styled(format!(" \u{00B7} \"{text}\""), theme::amber()));
            }
            // A linked clip says how many places an edit here lands in.
            if let Some((t, i)) = nav.clip_view_target {
                let copies = nav.link_copies(t, i).len();
                if copies > 0 {
                    spans.push(Span::styled(format!(" \u{00B7} linked \u{00d7}{}", copies + 1), theme::normal()));
                }
            }
            // A grooved clip says so, and a click on the words opens the
            // groove card, as `;` does.
            let narrow = area.width < 90;
            let groove = c.playing_groove().filter(|_| on_roll);
            if let Some(words) = groove.and_then(|g| phosphor_app::state::groove::groove_words(&g, narrow)) {
                let x = spans.iter().map(Span::width).sum::<usize>() as u16 + 3;
                let rect = Rect::new(area.x.saturating_add(x), area.y, words.chars().count() as u16, 1).intersection(area);
                hits.add(rect, Target::Key(crossterm::event::KeyCode::Char(';'), crossterm::event::KeyModifiers::NONE));
                spans.push(Span::styled(format!(" \u{00B7} {words}"), theme::amber()));
            }
            if nav.clip_view.piano_roll.edit_mode {
                let sub = match nav.clip_view.piano_roll.edit_sub {
                    crate::state::EditSubMode::Navigate => "nav",
                    crate::state::EditSubMode::Selecting => "sel",
                    crate::state::EditSubMode::Moving => "mov",
                };
                spans.push(Span::styled(
                    format!(" [EDIT:{}]", sub),
                    Style::default().fg(theme::amber_val()).add_modifier(Modifier::BOLD)));
            }
        }
    }

    // Which band the step grid's cursor is in, and whether a knob is being
    // held — the same thing the piano roll says about its edit mode, and for
    // the same reason: a locked control that does not announce itself is a
    // keyboard that has stopped working.
    if nav.clip_view.clip_tab == ClipTab::Sequencer && has_sequencer {
        let view = &nav.clip_view.sequencer;
        if let Some(track) = nav.current_track() {
            spans.push(Span::styled(
                format!(" {} \u{00B7} seq", track.name.to_uppercase()),
                theme::normal(),
            ));
        }
        spans.push(Span::styled(
            format!(" [SEQ:{}{}]", view.band.label(), if view.locked { " hold" } else { "" }),
            Style::default().fg(theme::amber_val()).add_modifier(Modifier::BOLD),
        ));
    }

    // Which pad the keys are editing, for the step grid's reason: the pad
    // cursor moves when a key is *played*, so the strip has to say where it
    // went, and a held knob that does not announce itself is a keyboard
    // that has stopped working.
    if nav.clip_view.clip_tab == ClipTab::Pads {
        if let Some(pads) = nav.current_track().and_then(|t| t.sampler.as_deref()) {
            // Source before trim before hold, in the order the modes take
            // the keys: naming a mode that is not answering any of them is
            // worse than naming none.
            let source = nav
                .sampler_source
                .as_deref()
                .filter(|mode| mode.track_idx == nav.track_cursor);
            let mode = if let Some(source) = source {
                if source.is_armed() { " rec" } else { " source" }
            } else if nav.clip_view.sampler.trim.is_some() {
                " trim"
            } else if nav.clip_view.sampler.root_learn {
                " root?"
            } else if nav.clip_view.sampler.locked {
                " hold"
            } else {
                ""
            };
            // Which unit the keys are in, as well as which mode: in keys
            // mode a key is not a sound, and a chip that still said `PAD`
            // would be naming the one thing that has changed.
            let (word, what) = match pads.mode {
                phosphor_app::sampler::MapMode::Pads => {
                    ("PAD", phosphor_app::sampler::SamplerState::pad_label(pads.cursor))
                }
                phosphor_app::sampler::MapMode::Keys => (
                    "KEY",
                    match pads.cursor_zone() {
                        Some(i) => pads.zones[i].span_label(),
                        // Not a span, because there is no zone here — the
                        // key the caret is on, and the word for what that
                        // is.
                        None => format!(
                            "{} bare",
                            phosphor_app::sampler::SamplerState::pad_label(pads.cursor),
                        ),
                    },
                ),
            };
            spans.push(Span::styled(
                format!(" [{word}:{what}{mode}]"),
                Style::default().fg(theme::amber_val()).add_modifier(Modifier::BOLD),
            ));
        }
    }

    frame.render_widget(Paragraph::new(fit_line(Line::from(spans), usize::from(area.width))), area);
}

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
            (Some(ext), _) => super::device::external::render(frame, cols[2], nav, ext),
            (_, Some(dream)) => super::device::dream::render(frame, cols[2], nav, dream),
            (None, None) => super::device::inst::render(frame, cols[2], nav, hits),
        },
        ClipTab::Settings => render_settings(frame, cols[2], nav),
        // An audio track has no notes: its clip view is the recording's.
        ClipTab::PianoRoll if nav.clip_view_is_audio() => {
            render_audio_panel(frame, cols[2], nav);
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

// ── FX Menu Overlay ──

// ── Space Menu Overlay ──

#[cfg(test)]
mod tests {
    use super::*;

    /// The DX7's voice names come from the ROM and run to ten characters —
    /// longer than any other instrument's patch names, and long enough to fall
    /// off the end of the panel if the layout is ever tightened.
    #[test]
    fn every_dx7_voice_name_fits_the_fx_panel() {
        // A selector row is " \u{25B6} " plus the parameter name padded to 8,
        // plus a space; whatever is left is the label's.
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for voice in 0..phosphor_dsp::dx7::VOICE_COUNT {
            let name = phosphor_dsp::dx7::voice_name(voice);
            assert!(name.chars().count() <= room,
                "voice {voice} {name:?} needs {} of the {room} columns the panel leaves",
                name.chars().count());
        }
        for bank in phosphor_dsp::dx7::BANK_NAMES {
            assert!(bank.chars().count() <= room, "bank {bank:?} does not fit");
        }
        // The parameter names have to fit their own column too, or the label
        // is pushed right and the assertion above stops meaning anything.
        for name in phosphor_dsp::dx7::PARAM_NAMES {
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The Juno's factory names run to twenty characters — MYSTERIOUS
    /// INVENTION — and a player refers to a patch by its number, so the panel
    /// label is the number and as much of the name as fits. This is the test
    /// that keeps the abbreviating honest: every label carries its number and
    /// none of them runs off the end.
    #[test]
    fn every_juno_patch_label_fits_the_fx_panel() {
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..phosphor_dsp::juno::PATCH_COUNT {
            let label = phosphor_dsp::juno::PATCH_LABELS[index];
            assert!(label.chars().count() <= room,
                "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
                label.chars().count());
            let number = phosphor_dsp::juno::PATCH_NUMBERS[index];
            assert!(label.starts_with(number),
                "patch {index} {label:?} does not lead with its number {number:?}");
        }
        // Every other switch on the panel shares that column.
        for index in 0..phosphor_dsp::juno::PARAM_COUNT {
            if let Some(label) = phosphor_dsp::juno::discrete_label(index, 0.5) {
                assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
            }
            let name = phosphor_dsp::juno::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The Juno-106's labels lead with their group, bank and patch, `A11`,
    /// and every switch position on its panel shares the same column.
    #[test]
    fn every_juno106_label_fits_the_fx_panel() {
        use phosphor_dsp::juno::j106;
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;
        for (label, number) in j106::PATCH_LABELS.iter().zip(j106::PATCH_NUMBERS) {
            assert!(label.chars().count() <= room, "{label:?} needs more than the {room} columns the panel leaves");
            assert!(label.starts_with(number), "{label:?} does not lead with its number {number:?}");
        }
        for (index, name) in j106::PARAM_NAMES.iter().enumerate() {
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
            let mut knob = 0.0;
            while let Some(label) = j106::discrete_label(index, knob) {
                assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
                let next = j106::step_discrete(index, knob, true);
                if next == knob {
                    break;
                }
                knob = next;
            }
        }
    }

    /// The CS-80's patch labels and every switch word on both channels fit
    /// the column, and every name its eight.
    #[test]
    fn every_cs80_label_fits_the_fx_panel() {
        use phosphor_dsp::cs80;
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;
        for label in cs80::PATCH_LABELS {
            assert!(label.chars().count() <= room, "{label:?} needs more than the {room} columns the panel leaves");
        }
        for (index, name) in cs80::PARAM_NAMES.iter().enumerate() {
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
            let mut knob = 0.0;
            while let Some(label) = cs80::discrete_label(index, knob) {
                assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
                let next = cs80::step_discrete(index, knob, true);
                if next == knob {
                    break;
                }
                knob = next;
            }
        }
    }

    /// The wavetable synth's patch names, its tables' names and every
    /// switch word — a matrix slot's every source and destination included
    /// — fit the column, and every control's name its eight.
    #[test]
    fn every_wavetable_label_fits_the_fx_panel() {
        use phosphor_dsp::wavetable::{self, panel};
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;
        for name in wavetable::bank::PATCH_NAMES {
            assert!(name.chars().count() <= room, "{name:?} needs more than the {room} columns the panel leaves");
        }
        for (index, name) in wavetable::PARAM_NAMES.iter().enumerate() {
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
            let mut knob = 0.0;
            while let Some(label) = wavetable::discrete_label(index, knob) {
                assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
                let next = panel::step_discrete(index, knob, true);
                if next == knob {
                    break;
                }
                knob = next;
            }
        }
    }

    /// The Rhodes has no factory patch numbers to lead with — the instrument
    /// has no patch memory at all — so its bank is named after the pianos it
    /// is, and every one of those names has to fit the column on its own.
    #[test]
    fn every_rhodes_patch_name_fits_the_fx_panel() {
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..phosphor_dsp::rhodes::PATCH_COUNT {
            let name = phosphor_dsp::rhodes::PATCH_NAMES[index];
            assert!(name.chars().count() <= room,
                "patch {index} {name:?} needs {} of the {room} columns the panel leaves",
                name.chars().count());
        }
        for index in 0..phosphor_dsp::rhodes::PARAM_COUNT {
            for position in [0.0, 0.3, 0.6, 1.0] {
                if let Some(label) = phosphor_dsp::rhodes::discrete_label(index, position) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            let name = phosphor_dsp::rhodes::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The Little Phatty's bank is a hundred patches of our own, named rather
    /// than numbered for the same reason the Rhodes' is: the numbers on the
    /// hardware belong to Moog's factory set, which is not what this is.
    #[test]
    fn every_little_phatty_patch_name_fits_the_fx_panel() {
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..phosphor_dsp::phatty::PATCH_COUNT {
            let name = phosphor_dsp::phatty::PATCH_NAMES[index];
            assert!(name.chars().count() <= room,
                "patch {index} {name:?} needs {} of the {room} columns the panel leaves",
                name.chars().count());
        }
        // Forty-one controls, eighteen of them selectors, and every one of
        // those prints a word in the same column.
        for index in 0..phosphor_dsp::phatty::PARAM_COUNT {
            for position in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0] {
                if let Some(label) = phosphor_dsp::phatty::discrete_label(index, position) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            let name = phosphor_dsp::phatty::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The phosphor synth carries 229 patches across four sets, which is more
    /// than any other instrument here and the reason its labels lead with a
    /// slot code: at that size a name on its own does not tell a player where
    /// in the bank they are standing. The microKORG set's names are Korg's
    /// own and run to eighteen characters — Techstep Ring Bass — so the label
    /// is `A42 TechRing` and the full name survives in `PATCH_NAMES`.
    ///
    /// Its panel is also the widest in the project: 67 controls, 25 of them
    /// selectors, and every one of those prints a word in the same column.
    #[test]
    fn every_phosphor_panel_label_fits_the_fx_panel() {
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..phosphor_dsp::synth::PATCH_COUNT {
            let label = phosphor_dsp::synth::PATCH_LABELS[index];
            assert!(label.chars().count() <= room,
                "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
                label.chars().count());
            let slot = phosphor_dsp::synth::PATCH_SLOTS[index];
            let short: String = slot.chars().filter(|c| *c != '.').collect();
            assert!(label.starts_with(&short),
                "patch {index} {label:?} does not lead with its slot {slot:?}");
            assert!(label.chars().count() > short.chars().count() + 1,
                "patch {index} {label:?} is a slot with no name after it");
            assert!(!phosphor_dsp::synth::PATCH_NAMES[index].is_empty(),
                "patch {index} has no full name");
        }
        for name in phosphor_dsp::synth::BANK_NAMES {
            assert!(name.chars().count() <= room, "set name {name:?} does not fit");
        }
        for index in 0..phosphor_dsp::synth::PARAM_COUNT {
            for position in [0.0, 0.3, 0.6, 1.0] {
                if let Some(label) = phosphor_dsp::synth::discrete_label(index, position) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            let name = phosphor_dsp::synth::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The Jupiter's panel grew from sixteen controls to thirty-two, seven of
    /// them switches that print a word rather than a bar. Every one of those
    /// words, and every parameter name, has to fit the column it is given.
    ///
    /// Its factory names run to twenty characters — MUSIC OF THE SPHERES —
    /// and a player refers to a patch by its number, so the panel label is the
    /// number and as much of the name as fits, exactly as on the Juno. This is
    /// what keeps the abbreviating honest: every label carries its number,
    /// none of them runs off the end, and the full name survives in
    /// `PATCH_NAMES` for anything with room to print it.
    #[test]
    fn every_jupiter_panel_label_fits_the_fx_panel() {
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..phosphor_dsp::jupiter::PATCH_COUNT {
            let label = phosphor_dsp::jupiter::PATCH_LABELS[index];
            assert!(label.chars().count() <= room,
                "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
                label.chars().count());
            let number = phosphor_dsp::jupiter::PATCH_NUMBERS[index];
            assert!(label.starts_with(number),
                "patch {index} {label:?} does not lead with its number {number:?}");
            // A label that is only its number would fit and say nothing, and
            // the full name has to survive somewhere for a caller with room
            // to print it. Twenty characters is the longest Roland gave any
            // of them: MUSIC OF THE SPHERES, which the label shortens to
            // SPHERES rather than to a run of initials.
            assert!(label.len() > number.len() + 1,
                "patch {index} {label:?} is a number with no name after it");
            let name = phosphor_dsp::jupiter::PATCH_NAMES[index];
            assert!(!name.is_empty() && name.chars().count() <= 20,
                "patch {index} name {name:?} is not a factory name");
        }
        for index in 0..phosphor_dsp::jupiter::PARAM_COUNT {
            for position in [0.0, 0.3, 0.6, 1.0] {
                if let Some(label) = phosphor_dsp::jupiter::discrete_label(index, position) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            let name = phosphor_dsp::jupiter::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The TEO-5 is the widest panel in the rack — 147 controls, 88 of them
    /// selectors, 48 of which are the modulation matrix — and its sixty-five
    /// destination names and 256 program names all have to fit the same
    /// twelve columns.
    #[test]
    fn every_teo_five_panel_label_fits_the_fx_panel() {
        use phosphor_dsp::teo5;
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..teo5::PROGRAM_COUNT {
            let label = teo5::program_label(index);
            assert!(
                label.chars().count() <= room,
                "program {index} {label:?} needs {} of the {room} columns the panel leaves",
                label.chars().count()
            );
            let name = teo5::program_name(index);
            assert!(!name.is_empty() && name.chars().count() <= 20,
                "program {index} name {name:?} is not a factory name");
            assert!(name.starts_with(label),
                "program {index} label {label:?} is not the front of its name {name:?}");
        }

        let mut params = vec![0.0f32; teo5::PARAM_COUNT];
        for index in 0..teo5::PARAM_COUNT {
            for position in [0.0f32, 0.3, 0.6, 1.0] {
                params[index] = position;
                if let Some(label) = teo5::discrete_label(&params, index) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            params[index] = 0.0;
            let name = teo5::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }

    /// The Prophet-6 is the widest panel in the rack — 84 controls, 44 of
    /// them selectors — and the only one whose preset names come out of a ROM
    /// rather than being written by hand, so nothing stops one of Sequential's
    /// twenty-character names from running off the end except this.
    #[test]
    fn every_prophet_six_panel_label_fits_the_fx_panel() {
        use phosphor_dsp::prophet6;
        const LABEL_COLUMN: usize = 12;
        let room = FX_PANEL_W as usize - LABEL_COLUMN;

        for index in 0..prophet6::PROGRAM_COUNT {
            let label = prophet6::program_label(index);
            assert!(
                label.chars().count() <= room,
                "program {index} {label:?} needs {} of the {room} columns the panel leaves",
                label.chars().count()
            );
            let name = prophet6::program_name(index);
            assert!(!name.is_empty() && name.chars().count() <= 20,
                "program {index} name {name:?} is not a factory name");
            assert!(name.starts_with(label),
                "program {index} label {label:?} is not the front of its name {name:?}");
        }

        let mut params = vec![0.0f32; prophet6::PARAM_COUNT];
        for index in 0..prophet6::PARAM_COUNT {
            for position in [0.0f32, 0.3, 0.6, 1.0] {
                params[index] = position;
                if let Some(label) = prophet6::discrete_label(&params, index) {
                    assert!(label.chars().count() <= room,
                        "switch label {label:?} does not fit");
                }
            }
            params[index] = 0.0;
            let name = prophet6::PARAM_NAMES[index];
            assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        }
    }
}
