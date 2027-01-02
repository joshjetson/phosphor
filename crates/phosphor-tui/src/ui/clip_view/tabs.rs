//! The clip view's strip of tabs: the side column's and the main area's,
//! and after them what the main area shows — the clip and where the roll
//! is, the step grid's band, the pad the keys edit.

use super::*;

pub(in crate::ui) fn render_clip_view_tabs(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    // A return, the master or a group has a rack and a page, no more.
    if nav.strip_view() {
        return crate::ui::strip_panel::render_tabs(frame, area, nav, hits);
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
