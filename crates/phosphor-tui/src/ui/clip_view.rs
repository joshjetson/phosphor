//! UI rendering: clip view.

use super::*;

pub(super) fn render_clip_view_tabs(frame: &mut Frame, area: Rect, nav: &NavState) {
    let focused = nav.focused_pane == Pane::ClipView;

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
        spans.push(Span::styled(format!("[{}]", tab.label()), s));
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
        spans.push(Span::styled(format!("[{label}]"), s));
        spans.push(Span::styled(" ", theme::bg()));
    }

    if let Some(t) = nav.active_clip_track() {
        let total_clips = t.clips.len();
        if let Some(c) = nav.active_clip() {
            let clip_num = nav.clip_view_target.map(|(_, ci)| ci + 1).unwrap_or(c.number);
            spans.push(Span::styled(
                format!(" {} \u{00B7} clip {}/{}", t.name.to_uppercase(), clip_num, total_clips),
                theme::normal()));
            // A looped clip's roll is one time round; the header says how
            // long that is and how often the span plays it.
            if let Some(period) = c.loop_ticks {
                let words = crate::state::span_words(&nav.tempo, c.start_tick, c.start_tick + period);
                spans.push(Span::styled(format!(" \u{00B7} loop {words} {}", c.repeats_words()), theme::normal()));
            }
            // A linked clip says how many places an edit here lands in.
            if let Some((t, i)) = nav.clip_view_target {
                let copies = nav.link_copies(t, i).len();
                if copies > 0 {
                    spans.push(Span::styled(format!(" \u{00B7} linked \u{00d7}{}", copies + 1), theme::normal()));
                }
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

pub(super) fn render_clip_view(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(FX_PANEL_W), // FX panel
            Constraint::Length(1),          // separator
            Constraint::Min(10),           // piano roll / clip content
        ])
        .split(area);

    render_fx_panel(frame, cols[0], nav);

    let sep: Vec<Line> = (0..area.height)
        .map(|_| Line::from(Span::styled("\u{2502}", theme::border_style())))
        .collect();
    frame.render_widget(Paragraph::new(sep), cols[1]);

    match nav.clip_view.clip_tab {
        ClipTab::InstConfig => render_inst_config(frame, cols[2], nav),
        ClipTab::Settings => render_settings(frame, cols[2], nav),
        // An audio track has no notes: its clip view is the recording's.
        ClipTab::PianoRoll if nav.clip_view_is_audio() => {
            render_audio_panel(frame, cols[2], nav);
        }
        ClipTab::PianoRoll => {
            // The note inspector, on a screen wide enough to spare it.
            let side = super::note_inspector::inspector_width(area.width);
            let roll = Rect { width: cols[2].width.saturating_sub(side), ..cols[2] };
            render_piano_roll(frame, roll, nav, snap);
            if side > 0 {
                super::note_inspector::render(frame, Rect { x: roll.right(), width: side, ..cols[2] }, nav);
            }
        }
        ClipTab::Sequencer => render_sequencer(frame, cols[2], nav, snap),
        ClipTab::Pads => sampler::render_pads(frame, cols[2], nav),
        ClipTab::Fx => fx::render_fx_panel(frame, cols[2], nav),
    }
}

pub(super) fn render_fx_panel(frame: &mut Frame, area: Rect, nav: &NavState) {
    let h = area.height as usize;
    let w = area.width as usize;
    if h == 0 || w == 0 { return; }

    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::FxPanel;

    let mut lines: Vec<Line> = Vec::new();

    // Synth tab: the same parameters the [inst] tab draws, in the width this
    // column has. How each one reads is `params`' answer, not this panel's —
    // two panels showing the same control differently is how one of them
    // ends up wrong.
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
        } else if values.is_empty() {
            let audio = nav.current_track().is_some_and(|t| t.is_audio());
            let word = if audio { "  audio track \u{b7} no instrument" } else { "  (no instrument)" };
            lines.push(Line::from(Span::styled(word, theme::dim())));
        } else {
            let names = phosphor_app::param_names::panel_names(instrument);
            let count = values.len().min(names.len());

            let visible_rows = h.saturating_sub(2);
            let cursor = nav.clip_view.synth_param_cursor;
            let scroll_offset = if cursor >= visible_rows {
                cursor - visible_rows + 1
            } else {
                0
            };

            let reading_w = params::reading_width(w);
            for (i, &val) in values[..count].iter().enumerate().skip(scroll_offset).take(visible_rows) {
                let is_cur = focused && cursor == i;
                let name = params::control_name(&names, instrument, values, i);
                let name = name.as_str();

                let indicator = if is_cur { "\u{25B6}" } else { " " };
                let name_s = if is_cur { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
                let dim_s = if is_cur { theme::amber() } else { theme::dim() };

                if let Some(label) = params::selector_label(nav, instrument, values, i) {
                    lines.push(Line::from(vec![
                        Span::styled(format!(" {indicator} "), name_s),
                        Span::styled(format!("{name:<8}"), name_s),
                        Span::styled(format!(" {label}"), dim_s),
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
        fx::render_fx_chain(frame, area, nav, focused);
        return;
    }

    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
}

/// The instrument's real panel, in the room the right pane affords.
///
/// # What this replaced
///
/// A mock-up. The tab drew `LFO rate / depth / wave / target`, `Filter type /
/// cutoff / reso` and so on — four sections of plausible-looking controls at
/// a hard-coded `0%`, wired to nothing, answering `j`/`k` and `h`/`l` with
/// silence. The real panel, the patch selector included, was in the narrow
/// column on the left; a player who pressed Tab to reach their instrument
/// found the fake one and typed into it.
///
/// It is the same panel as the left strip and the same cursor: what changes
/// is the width. Eighty-four controls do not fit in a column twenty-four
/// wide, and they do fit in three columns of a hundred, which is the whole
/// reason this tab is worth having.
pub(super) fn render_inst_config(frame: &mut Frame, area: Rect, nav: &NavState) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 { return; }

    let focused = nav.focused_pane == Pane::ClipView
        && nav.clip_view.focus == ClipViewFocus::PianoRoll
        && nav.clip_view.clip_tab == ClipTab::InstConfig;

    let Some(track) = nav.tracks.get(nav.track_cursor) else {
        frame.render_widget(Paragraph::new(Span::styled("  select a track", theme::dim())), area);
        return;
    };
    // The panel draws whatever is in the track's plugin slot. Normally that
    // is the track's own instrument; while source mode has the slot on loan
    // it is the instrument a pad is being recorded from, and the header below
    // says so — see `NavState::panel`.
    let view = nav.panel();
    let instrument = view.as_ref().map(|v| v.instrument);
    let values: &[f32] = view.as_ref().map_or(&[], |v| v.params);
    let live = view.as_ref().and_then(|v| v.plugin);
    if let Some(reason) = instrument.and_then(InstrumentType::plugin).and_then(|id| crate::ui::missing_reason(id, live)) {
        frame.render_widget(Paragraph::new(crate::ui::missing_lines(&reason, area.width as usize)), area);
        return;
    }
    let names = phosphor_app::param_names::panel_names(instrument);
    let count = values.len().min(names.len());
    if count == 0 {
        frame.render_widget(
            Paragraph::new(Span::styled("  this track has no instrument on it", theme::dim())),
            area,
        );
        return;
    }

    // A sampler in a plugin slot with no `SamplerState` behind it is a
    // sequencer's child: eighty-eight empty pads and no `[pads]` tab to put
    // sounds on them. The two globals below are real and do work; the kit is
    // what is missing, and it lives on a track of its own. The same sentence
    // the child knob flashes — see `App::say_if_child_needs_its_own_track`.
    // Source mode never reaches this: a sampler cannot be recorded from
    // itself, so the borrowed instrument is never the sampler.
    let orphaned_sampler =
        instrument == Some(InstrumentType::Sampler) && track.sampler.is_none();

    // One control per cell, filled down each column and then across, so the
    // panel reads in the order the instrument lists it.
    let cell_w = INST_CELL_W.min(w);
    let columns = (w / cell_w).max(1);
    let kit_note = params::user_kit_note(nav);
    let header_lines = 1 + usize::from(orphaned_sampler) + usize::from(kit_note.is_some());
    let rows = h.saturating_sub(header_lines).max(1);
    let per_page = columns * rows;
    let cursor = nav.clip_view.synth_param_cursor.min(count.saturating_sub(1));
    let pages = count.div_ceil(per_page);
    let page = cursor / per_page;
    let first = page * per_page;

    let mut lines: Vec<Line> =
        vec![fit_line(inst_header(nav, track, instrument, count, page, pages, focused), w)];
    if orphaned_sampler {
        lines.push(Line::from(Span::styled(
            "  the sampler needs its own track for pads \u{00b7} these two are all this one has",
            theme::muted(),
        )));
    }
    if let Some(note) = kit_note {
        lines.push(Line::from(Span::styled(note, theme::muted())));
    }

    for row in 0..rows {
        let mut spans: Vec<Span> = Vec::new();
        for column in 0..columns {
            let index = first + column * rows + row;
            if index >= count {
                continue;
            }
            spans.extend(inst_cell(
                nav,
                instrument,
                values,
                index,
                &params::control_name(&names, instrument, values, index),
                focused && index == cursor,
                cell_w,
            ));
        }
        if spans.is_empty() {
            break;
        }
        lines.push(Line::from(spans));
    }

    frame.render_widget(Paragraph::new(lines), area);
}

/// How wide one control's cell is: the name, its value, and a space to keep
/// two columns of them apart.
///
/// Twenty-six is chosen so that the pane an eighty-column terminal leaves —
/// fifty-five — holds two of them rather than one, and a hundred-and-twenty
/// column one holds three. Every selector label in the project fits the
/// fourteen columns that leaves for a value; the panel tests pin that.
const INST_CELL_W: usize = 26;

/// The line over the panel: whose controls these are, and which page of them.
///
/// In source mode it says *why* they are somebody else's — "source for pad
/// C4" — because the alternative is a player finding a DX7's eighty-four
/// controls on a track called `smplr` with nothing on the screen to explain
/// it. The pad is named because the panel goes back to that pad when the
/// mode ends.
fn inst_header(
    nav: &NavState,
    track: &TrackState,
    instrument: Option<InstrumentType>,
    count: usize,
    page: usize,
    pages: usize,
    focused: bool,
) -> Line<'static> {
    let name = instrument.map_or("no instrument".into(), InstrumentType::label);
    let mut spans = vec![
        Span::styled(
            format!(" {name} "),
            if focused {
                theme::amber_bright().add_modifier(Modifier::BOLD)
            } else {
                theme::normal().add_modifier(Modifier::BOLD)
            },
        ),
    ];
    if let Some(mode) = nav.panel_source() {
        spans.push(Span::styled(
            format!(
                "\u{00B7} source for pad {} ",
                phosphor_app::sampler::SamplerState::pad_label(mode.pad),
            ),
            theme::amber(),
        ));
    }
    spans.push(Span::styled(
        format!("\u{00B7} {} controls ", count),
        theme::dim(),
    ));
    if pages > 1 {
        spans.push(Span::styled(format!("\u{00B7} page {}/{pages} ", page + 1), theme::muted()));
    }
    spans.push(Span::styled(
        format!("\u{00B7} {} ", track.name.to_lowercase()),
        theme::dim(),
    ));
    Line::from(spans)
}

/// One control: `▶ cutoff   ██████░░░░ 61%`, or a selector's word instead of
/// the bar.
fn inst_cell(
    nav: &NavState,
    instrument: Option<InstrumentType>,
    values: &[f32],
    index: usize,
    name: &str,
    selected: bool,
    cell_w: usize,
) -> Vec<Span<'static>> {
    let name_style = if selected {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else {
        theme::normal()
    };
    let value_style = if selected { theme::amber() } else { theme::dim() };
    let indicator = if selected { "\u{25B6}" } else { " " };

    // `name` is 8 wide on every instrument — the panels all pin it — leaving
    // the rest of the cell for the value.
    const NAME_W: usize = 8;
    const GUTTER: usize = 3; // indicator and its spaces
    let value_w = cell_w.saturating_sub(NAME_W + GUTTER + 1);

    let mark = super::lfo::Mark::on_panel(nav, index);
    let mut spans = vec![
        Span::styled(format!("{indicator} "), name_style),
        Span::styled(format!("{} ", mark.name(name, NAME_W)), name_style),
    ];

    if let Some(label) = params::selector_label(nav, instrument, values, index) {
        let text: String = label.chars().take(value_w).collect();
        spans.push(Span::styled(
            format!("{text:<value_w$}"),
            if selected {
                theme::amber_bright()
            } else {
                theme::muted()
            },
        ));
    } else {
        // The bar keeps one width whatever its reading — `50%`, `full` and
        // `800ms` used to give three different bars in one column.
        let reading_w = params::reading_width(cell_w);
        let reading = params::fit_reading(
            &params::value_text(instrument, values, index, nav.panel().and_then(|v| v.plugin)),
            reading_w,
        );
        let bar_w = value_w.saturating_sub(reading_w.max(reading.chars().count()) + 1).min(12);
        let value = values.get(index).copied().unwrap_or(0.0);
        spans.push(Span::styled(
            params::bar(value, bar_w, mark.swing),
            if selected { theme::amber() } else { theme::muted() },
        ));
        let pad = value_w.saturating_sub(bar_w + reading.chars().count() + 1);
        spans.push(Span::styled(
            format!(" {reading}{:pad$}", "", pad = pad),
            value_style,
        ));
    }
    spans.push(Span::styled(" ", theme::bg()));
    spans
}

pub(super) fn render_piano_roll(frame: &mut Frame, area: Rect, nav: &NavState, snap: &TransportSnapshot) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 { return; }
    crate::debug_log::log("PIANO", &format!("w={w} h={h} note_w={}", w.saturating_sub(7)));

    let track = match nav.active_clip_track() {
        Some(t) => t,
        None => {
            frame.render_widget(Paragraph::new(Span::styled("  select a track", theme::dim())), area);
            return;
        }
    };
    let clip = nav.active_clip();
    let notes = clip.map(|c| c.notes.as_slice()).unwrap_or(&[]);
    // A looped clip's roll is one time round: edits there play in every
    // repeat.
    let clip_len = clip.map(|c| c.content_ticks().max(1)).unwrap_or(1);
    let tc = theme::track_color(track.color_index);
    let glow = super::key_glow::KeyGlow::of(nav, track, clip, snap);

    let pr = &nav.clip_view.piano_roll;
    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    let in_col_mode = focused; // columns always visible when piano roll is focused
    let in_row_mode = focused && pr.focus == PianoRollFocus::Row;
    // A drum track's keys are its kit's sounds, named — `kick 3`, `BD` —
    // in a wider column than a note name needs.
    let kit = track.drum_kit();
    let key_w = if kit.is_some() { 9 } else { 6 };
    let note_w = w.saturating_sub(key_w + 1);

    // Column geometry — based on actual clip length
    // Each column = 1 beat (quarter note = PPQ ticks)
    let ppq = phosphor_core::transport::Transport::PPQ;
    let total_beats = if let Some(c) = clip {
        ((c.content_ticks() as f64) / ppq as f64).ceil() as usize
    } else {
        16
    }.max(1);

    // column_count is grid-scaled (e.g. 32 for 16 beats at 1/8 grid)
    let column_count = pr.column_count.max(1);

    // Visible columns limited by screen width (min 3 chars per column)
    let max_visible = (note_w / 3).max(1).min(column_count);
    let scroll_offset = pr.scroll_x.min(column_count.saturating_sub(max_visible));
    let visible_cols = max_visible.min(column_count - scroll_offset);
    // Use the full note_w for column width calculation to avoid a gap at the right
    // where notes render but no column grid exists. Integer col_w * visible_cols
    // must equal note_w, so we shrink note_w to the largest multiple.
    let col_w = if note_w > 0 && visible_cols > 0 { note_w / visible_cols } else { 1 };
    let note_w = col_w * visible_cols; // trim to exact column boundary

    let mut lines: Vec<Line> = Vec::new();

    // Column number header row (only when in column/row mode)
    if in_col_mode && h > 1 {
        let mut hdr_spans: Vec<Span> = Vec::new();
        // Show recording indicator — or, in edit mode, the cursor note's
        // velocity, which is otherwise a byte with no face. A note left to
        // chance shows its chance instead: the rarer and stranger fact, and
        // the gutter holds one (the velocity is still its brightness).
        let kw = key_w - 1;
        if snap.recording {
            hdr_spans.push(Span::styled(format!("{:>kw$}", "\u{25CF}REC"), Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD)));
            hdr_spans.push(Span::styled(" ", theme::bg()));
        } else if pr.edit_mode {
            let label = match notes.get(pr.edit_cursor) {
                Some(n) if n.chance < phosphor_core::chance::ALWAYS => format!("{:>4}%", n.chance),
                Some(n) => format!("v{:>4}", n.velocity),
                None => String::new(),
            };
            hdr_spans.push(Span::styled(format!("{label:>kw$}"), theme::amber()));
            hdr_spans.push(Span::styled(" ", theme::bg()));
        } else {
            hdr_spans.push(Span::styled(" ".repeat(key_w), theme::bg()));
        }
        hdr_spans.push(Span::styled("\u{2502}", theme::border_style()));
        for c in 0..visible_cols {
            let abs_col = c + scroll_offset; // absolute column index
            let col_num = abs_col + 1; // 1-based display
            let is_sel = abs_col == pr.column;
            let s = if is_sel {
                theme::amber_bright().add_modifier(Modifier::BOLD)
            } else {
                theme::dim()
            };
            hdr_spans.push(Span::styled(format!("{:<w$}", col_num, w = col_w), s));
        }
        lines.push(Line::from(hdr_spans));
    }

    // The automation lane, when open, takes a strip off the bottom: one
    // label row and a few bar rows. It shares the column grid above it to
    // the cell, so a point drawn in a column sits under the notes in it.
    let lane_open = pr.automation_open && clip.is_some();
    let lane_h = if lane_open { LANE_ROWS.min(h.saturating_sub(2)) } else { 0 };

    let rows_before_lane = h.saturating_sub(lane_h);
    let rows_for_notes = if in_col_mode && rows_before_lane > 1 {
        rows_before_lane - 1
    } else {
        rows_before_lane
    };

    // The gridlines, worked out once for every row: the subdivisions of the
    // grid, the song's beats over them and its bar lines heavier still —
    // asked of the tempo map at the clip's own place in the song, so a clip
    // in 3/4 or 7/8 shows its bars where they are.
    let clip_start = clip.map_or(0, |c| c.start_tick);
    let subs_per_beat = pr.grid.subdivisions_per_beat();
    let total_subs = (total_beats as f64 * subs_per_beat).round() as usize;
    let scroll_beat_frac = if column_count > 0 { scroll_offset as f64 / column_count as f64 } else { 0.0 };
    let visible_beat_frac = if column_count > 0 { visible_cols as f64 / column_count as f64 } else { 1.0 };
    let gridlines: Vec<(usize, char, Color)> = (1..total_subs)
        .filter_map(|s| {
            let abs_frac = s as f64 / total_subs as f64;
            let vis_frac = (abs_frac - scroll_beat_frac) / visible_beat_frac;
            if vis_frac <= 0.0 || vis_frac >= 1.0 {
                return None;
            }
            // Drawn 1 cell before the column boundary so the thin stroke
            // visually aligns with the left edge of notes at this position.
            let x = ((vis_frac * note_w as f64) as usize).saturating_sub(1);
            if x >= note_w {
                return None;
            }
            let tick = clip_start + (s as f64 * ppq as f64 / subs_per_beat).round() as i64;
            let at = nav.tempo.position(tick);
            Some(if at.tick_in_beat == 0 && at.beat == 0 {
                (x, '\u{2502}', theme::grid_major())
            } else if at.tick_in_beat == 0 {
                (x, '\u{2506}', theme::grid_minor())
            } else {
                (x, '\u{00B7}', theme::dim_color(theme::grid_minor(), 40))
            })
        })
        .collect();

    // The chord track under the roll: for each column, the chord in force
    // there — its tones and its scale as pitch-class masks, the song key's
    // scale where there is no chord — worked out once per frame, so a row
    // asks one bit per cell. Only on an instrument whose notes are pitches:
    // a drum kit's rows are sounds.
    let harmony: Vec<(u16, u16)> = if clip.is_some() && !nav.chord_map.nothing_to_follow() && track.follow_refusal().is_none() {
        let scroll_frac = if column_count > 0 { scroll_offset as f64 / column_count as f64 } else { 0.0 };
        let visible_frac = if column_count > 0 { visible_cols as f64 / column_count as f64 } else { 1.0 };
        (0..note_w)
            .map(|x| {
                let frac = scroll_frac + (x as f64 + 0.5) / note_w as f64 * visible_frac;
                let tick = clip_start + (frac * clip_len as f64) as i64;
                (nav.chord_map.at(tick).map_or(0, |c| c.tones), nav.chord_map.scale_at(tick))
            })
            .collect()
    } else {
        Vec::new()
    };

    // The rows the window holds, lowest first: every pitch, or folded, the
    // key's and the clip's own. Short at the top of the range, where the
    // rows above are drawn blank.
    let window: Vec<u8> = pr.window(rows_for_notes).collect();
    // Folded, a row outside the key holds a note — named in the warning
    // colour, so the out-of-key note is seen rather than hidden.
    let key_mask = nav.chords.key().filter(|_| pr.rows != phosphor_app::state::ALL_ROWS).map_or(0x0FFF, |k| k.mask());
    for row in 0..rows_for_notes {
        let Some(&note) = window.get(rows_for_notes - 1 - row) else {
            lines.push(Line::from(Span::styled(" ".repeat(w), theme::bg())));
            continue;
        };
        let is_cur = focused && note == pr.cursor_note;
        let black = is_black_key(note);

        let row_highlighted = pr.is_row_highlighted(note);

        let key_bg = if row_highlighted && is_cur {
            theme::selection_cursor_bg()
        } else if row_highlighted {
            theme::selection_bg()
        } else if is_cur {
            theme::piano_cursor_bg()
        } else if black {
            theme::piano_black_bg()
        } else {
            theme::piano_white_bg()
        };
        let key_fg = if key_mask & (1 << (note % 12)) == 0 {
            theme::rec_active_val()
        } else if is_cur {
            theme::amber_bright_val()
        } else if note % 12 == 0 {
            theme::normal_val()
        } else {
            theme::dim_val()
        };

        // A key whose note sounds lights up, over whatever it was.
        let (key_bg, key_fg) = glow.colours(note, tc).unwrap_or((key_bg, key_fg));
        let mut spans: Vec<Span> = Vec::new();
        let label = match kit {
            Some(kit) => super::sequencer_labels::key_label(note, kit, key_w - 1),
            None => phosphor_app::format::note_name(note),
        };
        spans.push(Span::styled(format!("{label:>kw$} ", kw = key_w - 1), Style::default().fg(key_fg).bg(key_bg)));
        spans.push(Span::styled("\u{2502}",
            if note % 12 == 0 { Style::default().fg(theme::grid_major()).bg(theme::bg_val()) }
            else { theme::border_style() }));
        let row_bg = if row_highlighted && is_cur {
            theme::selection_cursor_bg()
        } else if row_highlighted {
            theme::selection_bg()
        } else if is_cur {
            theme::piano_cursor_bg()
        } else if black {
            theme::piano_black_bg()
        } else {
            theme::piano_white_bg()
        };
        let mut gr = vec![(' ', Style::default().fg(theme::dim_color_val()).bg(row_bg)); note_w];

        for &(x, ch, fg) in &gridlines {
            gr[x] = (ch, Style::default().fg(fg).bg(row_bg));
        }
        if !is_cur && !row_highlighted {
            let class = 1u16 << (note % 12);
            for (cell, &(tones, scale)) in gr.iter_mut().zip(&harmony) {
                if tones & class != 0 {
                    cell.1 = cell.1.bg(theme::chord_tone_bg());
                } else if scale & class != 0 {
                    cell.1 = cell.1.bg(theme::scale_tone_bg());
                }
            }
        }

        // Highlight range (Shift+h/l selection) — adjusted for scroll
        if let Some((hl_start, hl_end)) = pr.highlight_range() {
            let vis_start = hl_start.saturating_sub(scroll_offset);
            let vis_end = (hl_end + 1).saturating_sub(scroll_offset);
            let hl_x_start = vis_start * col_w;
            let hl_x_end = (vis_end * col_w).min(note_w);
            let hl_bg = theme::selection_bg();
            for cell in gr.iter_mut().take(hl_x_end).skip(hl_x_start) {
                let fg = cell.1.fg.unwrap_or(theme::dim_val());
                cell.1 = Style::default().fg(fg).bg(hl_bg);
            }
        }

        // Column highlight (current column cursor) — adjusted for scroll
        if in_col_mode && pr.column >= scroll_offset && pr.column < scroll_offset + visible_cols {
            let vis_col = pr.column - scroll_offset;
            let col_start = vis_col * col_w;
            let col_end = (col_start + col_w).min(note_w);
            let col_bg = if in_row_mode && is_cur {
                theme::col_row_bg()
            } else if pr.is_highlighted(pr.column) {
                theme::selection_cursor_bg()
            } else {
                theme::col_highlight_bg()
            };
            for cell in gr.iter_mut().take(col_end).skip(col_start) {
                let fg = cell.1.fg.unwrap_or(theme::dim_val());
                cell.1 = Style::default().fg(fg).bg(col_bg);
            }
        }

        // Draw MIDI notes from the active clip — adjusted for scroll window
        let base_note_style = Style::default().fg(tc).bg(
            if is_cur { theme::piano_cursor_bg() } else { row_bg }
        ).add_modifier(Modifier::BOLD);
        // Scroll window as fraction of clip
        let scroll_frac = if column_count > 0 { scroll_offset as f64 / column_count as f64 } else { 0.0 };
        let visible_frac = if column_count > 0 { visible_cols as f64 / column_count as f64 } else { 1.0 };
        let in_edit = pr.edit_mode;
        // Ghosts first, so real notes paint over them: what the MIDI rack
        // will actually play, faint, behind what was played. A shaded block
        // rather than the full one, so a ghost can never be mistaken for a
        // note the cursor could land on.
        for g in nav.ghost_notes.iter().filter(|g| g.note == note) {
            let rel_start = (g.start_frac(clip_len) - scroll_frac) / visible_frac;
            let rel_end =
                ((g.end_tick() as f64 / clip_len as f64) - scroll_frac) / visible_frac;
            if rel_end <= 0.0 || rel_start >= 1.0 {
                continue;
            }
            let sx = (rel_start.max(0.0) * note_w as f64) as usize;
            let ex = ((rel_end * note_w as f64) as usize).max(sx + 1).min(note_w);
            let ghost_style = base_note_style.fg(theme::dim_color(tc, 30));
            for cell in gr.iter_mut().take(ex).skip(sx) {
                *cell = ('\u{2592}', ghost_style);
            }
        }
        for (ni, n) in notes.iter().enumerate() {
            if n.note == note {
                // Determine style based on edit mode state
                let note_style = if in_edit && ni == pr.edit_cursor {
                    // Edit cursor — bright highlight
                    Style::default().fg(Color::Rgb(255, 255, 255)).bg(theme::amber_val()).add_modifier(Modifier::BOLD)
                } else if in_edit && pr.edit_selected.contains(&ni) {
                    // Selected note — tinted highlight
                    Style::default().fg(Color::Rgb(255, 255, 200)).bg(Color::Rgb(80, 60, 20)).add_modifier(Modifier::BOLD)
                } else if n.muted {
                    // A muted note is still on the page but out of the mix:
                    // darker than the softest sounding note can ever be, so
                    // the eye separates "quiet" from "silenced".
                    base_note_style.fg(theme::dim_color(tc, 25)).add_modifier(Modifier::CROSSED_OUT)
                } else {
                    // Velocity is the note's brightness: a ghost note reads
                    // faint, an accent reads hot, and a clip's dynamics are
                    // visible at a glance instead of hiding in a byte. The
                    // floor keeps the quietest note findable on screen.
                    let brightness = 45 + (n.velocity as u16 * 55) / 127;
                    base_note_style.fg(theme::dim_color(tc, brightness))
                };
                // Map note position from clip-space to visible-window-space
                let rel_start = (n.start_frac(clip_len) - scroll_frac) / visible_frac;
                let rel_end =
                    ((n.end_tick() as f64 / clip_len as f64) - scroll_frac) / visible_frac;
                if rel_end <= 0.0 || rel_start >= 1.0 { continue; } // off-screen
                let sx = (rel_start.max(0.0) * note_w as f64) as usize;
                let ex = (rel_end * note_w as f64) as usize;
                let ex = ex.max(sx + 1).min(note_w);
                let note_len = ex - sx;
                // A note left to chance is drawn in a light shade, still at
                // its velocity's brightness: there, but not for certain. A
                // muted note keeps its solid, darkened, struck-through body.
                let body = if n.chance < phosphor_core::chance::ALWAYS && !n.muted { '\u{2591}' } else { '\u{2588}' };
                for (j, cell) in gr.iter_mut().take(ex).skip(sx).enumerate() {
                    if j == 0 || (note_len > 2 && j == note_len - 1) {
                        *cell = ('\u{2502}', Style::default().fg(row_bg).bg(note_style.fg.unwrap_or(tc)));
                    } else {
                        *cell = (body, note_style);
                    }
                }
            }
        }

        // Playhead — vertical line showing current transport position
        if snap.playing {
            if let Some(clip) = clip {
                // Round the loop with the repeats, on a looped clip.
                if let Some(pos) = clip.content_position(snap.position_ticks) {
                    let frac = pos as f64 / clip.content_ticks() as f64;
                    // Map to visible window
                    let rel = (frac - scroll_frac) / visible_frac;
                    if (0.0..1.0).contains(&rel) {
                        let x = (rel * note_w as f64) as usize;
                        if x < note_w {
                            let (ch, _) = gr[x];
                            gr[x] = (ch, Style::default().fg(theme::playhead_fg()).bg(theme::playhead_bg()));
                        }
                    }
                }
            }
        }

        // Merge grid cells into spans
        let mut text = String::new();
        let mut cur_s = Style::default().fg(theme::dim_val()).bg(row_bg);
        for (ch, s) in gr {
            if s == cur_s { text.push(ch); }
            else {
                if !text.is_empty() { spans.push(Span::styled(std::mem::take(&mut text), cur_s)); }
                cur_s = s; text.push(ch);
            }
        }
        if !text.is_empty() { spans.push(Span::styled(text, cur_s)); }

        lines.push(Line::from(spans));
    }

    if lane_open {
        append_automation_lane(
            &mut lines, clip.unwrap(), pr, key_w, note_w, col_w,
            visible_cols, scroll_offset, lane_h, focused, snap,
        );
    }

    frame.render_widget(Paragraph::new(lines), area);
}

/// How many rows the automation lane's bars get, below its one label row.
const LANE_ROWS: usize = 6;

/// Draw the automation lane under the note grid: a label row naming the
/// stream, then bar rows whose height is the controller value in each
/// column. Column geometry is passed in from the note grid so the two are
/// aligned to the cell.
#[allow(clippy::too_many_arguments)]
fn append_automation_lane(
    lines: &mut Vec<Line<'static>>,
    clip: &crate::state::Clip,
    pr: &crate::state::PianoRollState,
    key_w: usize,
    note_w: usize,
    col_w: usize,
    visible_cols: usize,
    scroll_offset: usize,
    lane_h: usize,
    focused: bool,
    snap: &TransportSnapshot,
) {
    let streams = clip.control_streams();
    if streams.is_empty() || lane_h == 0 {
        return;
    }
    let stream = streams[pr.automation_lane.min(streams.len() - 1)];
    let active = focused && pr.automation_focus;
    let col_count = pr.column_count.max(1);
    let bar_rows = lane_h.saturating_sub(1).max(1);

    // Label row: the stream name, and a hint at which of several it is.
    let name_style = if active {
        theme::amber_bright().add_modifier(Modifier::BOLD)
    } else {
        theme::dim()
    };
    let lane_hint = if streams.len() > 1 {
        format!("auto {} ({}/{})", stream.label(), pr.automation_lane.min(streams.len() - 1) + 1, streams.len())
    } else {
        format!("auto {}", stream.label())
    };
    lines.push(Line::from(vec![
        Span::styled(format!("{lane_hint:>kw$} ", kw = key_w.saturating_sub(1)), name_style),
        Span::styled("\u{2502}", theme::border_style()),
        Span::styled(
            if active { " jk draw \u{00b7} [ ] lane \u{00b7} d clear".to_string() } else { String::new() },
            theme::dim(),
        ),
    ]));

    // Per-column value, held from the last point — the same rule playback
    // and editing use, so the bars show what the instrument will hear.
    let values: Vec<Option<u8>> = (0..visible_cols)
        .map(|c| clip.control_value_at_column(stream, c + scroll_offset, col_count))
        .collect();

    let cursor_vis = pr.column.checked_sub(scroll_offset).filter(|&c| c < visible_cols);
    // Playhead column, for the same vertical line the note grid draws.
    let play_col = clip.content_position(snap.position_ticks).filter(|_| snap.playing).and_then(|pos| {
        let c = ((pos * col_count as i64) / clip.content_ticks()) as usize;
        c.checked_sub(scroll_offset).filter(|&c| c < visible_cols)
    });

    for r in 0..bar_rows {
        // Top row is the highest value band; bottom row the lowest.
        let band_hi = 127 - (r * 128 / bar_rows) as u8;
        let band_lo = 127u8.saturating_sub(((r + 1) * 128 / bar_rows) as u8);
        let mut cells: Vec<(char, Style)> = Vec::with_capacity(note_w);
        for (c, value) in values.iter().enumerate().take(visible_cols) {
            let is_cursor_col = cursor_vis == Some(c);
            let is_play_col = play_col == Some(c);
            let filled = value.is_some_and(|v| v >= band_lo);
            let at_top = value.is_some_and(|v| v >= band_lo && v <= band_hi);
            let (ch, fg) = if at_top {
                ('\u{2584}', theme::amber_bright_val()) // the value's own band: a cap
            } else if filled {
                ('\u{2588}', theme::amber_val())
            } else {
                (' ', theme::dim_val())
            };
            let bg = if is_play_col {
                theme::playhead_bg()
            } else if is_cursor_col && active {
                theme::col_highlight_bg()
            } else {
                theme::bg_val()
            };
            for _ in 0..col_w {
                cells.push((ch, Style::default().fg(fg).bg(bg)));
            }
        }
        // Pad to the note width so the lane's background reaches the edge.
        while cells.len() < note_w {
            cells.push((' ', Style::default().bg(theme::bg_val())));
        }

        let mut spans: Vec<Span> = Vec::with_capacity(note_w + 2);
        spans.push(Span::styled(" ".repeat(key_w), theme::bg()));
        spans.push(Span::styled("\u{2502}", theme::border_style()));
        // Merge equal cells into runs.
        let mut text = String::new();
        let mut cur = Style::default().bg(theme::bg_val());
        for (ch, s) in cells {
            if s == cur {
                text.push(ch);
            } else {
                if !text.is_empty() { spans.push(Span::styled(std::mem::take(&mut text), cur)); }
                cur = s;
                text.push(ch);
            }
        }
        if !text.is_empty() { spans.push(Span::styled(text, cur)); }
        lines.push(Line::from(spans));
    }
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
            Style::default().fg(Color::Rgb(255, 255, 255)).bg(theme::amber_val())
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
