//! UI rendering: overlays.

use super::*;

/// One help topic, as a reference card.
///
/// Scrolled rather than sized to fit: the topics are as long as they need to
/// be — the step sequencer's is forty lines — and a card that is trimmed to
/// the terminal is a card that silently stops telling the truth on a short
/// one.
pub(super) fn render_help_card(frame: &mut Frame, nav: &NavState, topic: &HelpTopic) -> Rect {
    let area = frame.area();
    let height = phosphor_app::state::help_box_height(area.height, topic.body.len());
    let width = area.width.clamp(20, 72).min(area.width);
    let x = (area.width.saturating_sub(width)) / 2;
    let y = area.height.saturating_sub(height + 1);
    let card = Rect::new(x, y, width, height);

    frame.render_widget(Clear, card);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(
                format!(" help \u{00b7} {} ", topic.title),
                theme::amber_bright().add_modifier(Modifier::BOLD),
            )),
        card,
    );

    let inner = Rect::new(card.x + 2, card.y + 1, card.width.saturating_sub(4), card.height.saturating_sub(2));
    let rows = inner.height.saturating_sub(1) as usize;
    let scroll = nav.space_menu.scroll.min(topic.body.len().saturating_sub(rows.max(1)));

    let lines: Vec<Line> = topic
        .body
        .iter()
        .skip(scroll)
        .take(rows)
        .map(|line| fit_line(help_line(*line, inner.width as usize), inner.width as usize))
        .collect();
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(inner.x, inner.y, inner.width, rows as u16),
    );

    // The footer: how to get out, and how much is left.
    let more = topic.body.len().saturating_sub(scroll + rows);
    let mut footer = vec![
        Span::styled("esc", theme::amber()),
        Span::styled(" back  ", theme::muted()),
    ];
    if topic.body.len() > rows {
        footer.push(Span::styled("j/k", theme::amber()));
        footer.push(Span::styled(" scroll  ", theme::muted()));
        footer.push(Span::styled(
            if more > 0 { format!("\u{2193} {more} more") } else { "\u{2193} end".to_string() },
            theme::dim(),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(footer)),
        Rect::new(inner.x, inner.y + rows as u16, inner.width, 1),
    );
    card
}

/// The "what's new" card, shown once after an update.
///
/// Built on the help card's shape — a centred, bordered, scrollable box in the
/// same overlay colours — because it is the same kind of thing: a body too long
/// to size to the terminal, read with `j`/`k` and closed with Esc. The entries
/// and their wrapped lines come from [`WhatsNewCard::lines`], the same flatten
/// the scroll clamp measures, so the keys and the drawing agree about the bottom.
pub(super) fn render_whats_new(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let card = &nav.whats_new;
    let area = frame.area();
    let width = card_box_width(area.width);
    let inner_width = card_inner_width(area.width);
    let lines = card.lines(inner_width);
    let height = card_box_height(area.height, lines.len());
    let x = (area.width.saturating_sub(width)) / 2;
    let y = area.height.saturating_sub(height + 1);
    let rect = Rect::new(x, y, width, height);
    hits.add(rect, Target::Sheet);

    frame.render_widget(Clear, rect);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(
                " what's new ",
                theme::amber_bright().add_modifier(Modifier::BOLD),
            )),
        rect,
    );

    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    let rows = inner.height.saturating_sub(1) as usize;
    let scroll = card.scroll.min(lines.len().saturating_sub(rows.max(1)));

    let body: Vec<Line> = lines
        .iter()
        .skip(scroll)
        .take(rows)
        .map(|line| whats_new_line(line, inner.width as usize))
        .collect();
    frame.render_widget(
        Paragraph::new(body),
        Rect::new(inner.x, inner.y, inner.width, rows as u16),
    );

    // The footer: how to get out, and how much is left below the window.
    let more = lines.len().saturating_sub(scroll + rows);
    let keys: &[(&str, &str)] = if lines.len() > rows {
        &[("esc/enter", " close  "), ("j/k", " scroll  ")]
    } else {
        &[("esc/enter", " close  ")]
    };
    let footer_line = Rect::new(inner.x, inner.y + rows as u16, inner.width, 1);
    super::hit::footer_keys(hits, footer_line, keys);
    let mut footer: Vec<Span> = keys
        .iter()
        .flat_map(|(key, words)| [Span::styled(*key, theme::amber()), Span::styled(*words, theme::muted())])
        .collect();
    if lines.len() > rows {
        footer.push(Span::styled(
            if more > 0 { format!("\u{2193} {more} more") } else { "\u{2193} end".to_string() },
            theme::dim(),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(footer)), footer_line);
}

/// One line of the what's-new card.
fn whats_new_line(line: &WhatsNewLine, _width: usize) -> Line<'static> {
    match line {
        WhatsNewLine::Version { version, title } => Line::from(vec![
            Span::styled(
                format!("v{version}"),
                theme::amber_bright().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  {title}"),
                Style::default().fg(theme::highlight_val()).add_modifier(Modifier::BOLD),
            ),
        ]),
        WhatsNewLine::Body(text) => Line::from(Span::styled(text.clone(), theme::normal())),
        WhatsNewLine::Gap => Line::from(""),
    }
}

/// One line of a card.
fn help_line(line: HelpLine, width: usize) -> Line<'static> {
    match line {
        HelpLine::Heading(text) => Line::from(Span::styled(
            text.to_string(),
            theme::amber_bright().add_modifier(Modifier::BOLD),
        )),
        HelpLine::Key(keys, action) => {
            // The keys in their own column, so a card reads as a table even
            // though it is a list of lines.
            let column = 16.min(width.saturating_sub(4));
            Line::from(vec![
                Span::styled(format!("  {keys:<column$}"), theme::normal()),
                Span::styled(action.to_string(), theme::muted()),
            ])
        }
        HelpLine::Note(text) => Line::from(Span::styled(format!("  {text}"), theme::dim())),
        HelpLine::Gap => Line::from(""),
    }
}

/// The insert menu's last row: the way into the installed effect plugins.
fn plugins_row(here: bool) -> Line<'static> {
    let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
    Line::from(vec![
        Span::styled(if here { "\u{25B6} " } else { "  " }, style),
        Span::styled("plugins \u{203a}", style),
    ])
}

pub(super) fn render_confirm_modal(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    let msg = &nav.confirm_modal.message;
    let mw = (msg.len() as u16 + 6).min(area.width.saturating_sub(4)).max(30);
    let mh = 4u16;
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(Style::default().fg(theme::rec_active_val()))
        .title(Span::styled(" confirm ", Style::default().fg(theme::rec_active_val()).add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw - 4, mh - 2);
    let lines = vec![
        Line::from(Span::styled(msg.as_str(), theme::normal())),
    ];
    // A question wider than a small terminal goes onto the box's second
    // line rather than losing its y/n off the edge.
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: true }), inner);

    // The two answers as buttons on the bottom edge, for the mouse: each
    // presses its key. Everywhere else on the screen a click is ignored,
    // so a stray one never answers.
    let y = my + mh - 1;
    let mut x = (mx + mw).saturating_sub(2);
    for (key, word, style) in [('n', "no", theme::normal()), ('y', "yes", theme::amber_bright().add_modifier(Modifier::BOLD))] {
        let label = format!(" {key} {word} ");
        let w = label.chars().count() as u16;
        x = x.saturating_sub(w);
        let button = Rect::new(x, y, w, 1).intersection(menu_area);
        frame.render_widget(Paragraph::new(Span::styled(label, style.bg(theme::overlay_bg()))), button);
        hits.add(button, Target::Answer(key));
        x = x.saturating_sub(1);
    }
}

pub(super) fn render_input_modal(frame: &mut Frame, nav: &NavState) {
    let area = frame.area();
    let mw = 50u16.min(area.width.saturating_sub(4));
    let mh = 5u16;
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);

    // The bars the roll's clip covers, for its prompt's title.
    let roll_range = nav.roll_bars().map(|bars| bars.range()).unwrap_or((1, 1));
    let roll_title = format!(" go to bar {}-{} ", roll_range.0, roll_range.1);
    // A ruler value says whose it is before it is typed: the song's own at
    // bar 1, a change from a later bar anywhere else.
    let ruler_title;
    let title = match nav.input_modal.kind {
        InputModalKind::RollBar => roll_title.as_str(),
        InputModalKind::SaveAs => " save project ",
        InputModalKind::Open => " open project ",
        InputModalKind::PresetName => " name preset ",
        InputModalKind::KitName => " name drum kit ",
        InputModalKind::RenameTrack => " rename track ",
        InputModalKind::ProgressionName => " name progression ",
        InputModalKind::SamplePath => " load sample ",
        InputModalKind::ChopPath => " chop a recording ",
        InputModalKind::ImportPath => " import audio or midi ",
        InputModalKind::RulerValue => {
            ruler_title = crate::state::ruler::value_title(&nav.tempo, nav.ruler.row, nav.ruler.cursor);
            ruler_title.as_str()
        }
        InputModalKind::LoopTempo => " the loop's own tempo ",
        InputModalKind::SectionName => " name section ",
        InputModalKind::ControlValue => " type a value ",
        InputModalKind::CircleName => " name circle ",
        InputModalKind::LoopPath => " a loop for a circle ",
        InputModalKind::TablePath => " import a wavetable ",
        InputModalKind::FrameSize => " points a frame ",
        InputModalKind::TableName => " write the table to your library ",
        InputModalKind::SendAmount { .. } => " send amount ",
    };
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw - 4, mh - 2);

    let prompt = match nav.input_modal.kind {
        InputModalKind::SaveAs => "name: ",
        InputModalKind::Open => "path: ",
        InputModalKind::PresetName | InputModalKind::KitName => "name: ",
        InputModalKind::RenameTrack => "name: ",
        InputModalKind::ProgressionName => "name: ",
        InputModalKind::SamplePath
        | InputModalKind::ChopPath
        | InputModalKind::ImportPath
        | InputModalKind::LoopPath
        | InputModalKind::TablePath => "path: ",
        InputModalKind::FrameSize => "points: ",
        InputModalKind::RollBar => "bar: ",
        InputModalKind::CircleName | InputModalKind::TableName => "name: ",
        InputModalKind::RulerValue => match nav.ruler.row {
            crate::state::ruler::RulerRow::Tempo => "bpm: ",
            crate::state::ruler::RulerRow::Chords => "chord: ",
            _ => "time sig: ",
        },
        InputModalKind::LoopTempo => "bpm: ",
        InputModalKind::SectionName => "name: ",
        InputModalKind::ControlValue => "value: ",
        InputModalKind::SendAmount { .. } => "percent: ",
    };

    // The field, as characters rather than bytes: a path can contain any of
    // them, and slicing one down the middle of a multi-byte character is a
    // panic in the middle of somebody's filename.
    let buf: Vec<char> = nav.input_modal.value().chars().collect();
    let cursor_pos = nav.input_modal.cursor.min(buf.len());
    // The name Enter would use if the field is left as it is, drawn dim
    // after the cursor. It is a suggestion, not text: typing replaces it
    // rather than landing after it.
    let placeholder = nav.input_modal.placeholder();

    // Scrolled to keep the cursor — and what follows it — in view. The
    // application directory is an absolute path on a machine whose home
    // directory can be any length, so the field is routinely longer than the
    // box it is drawn in, and what scrolls off must not be the part being
    // typed.
    let field_w = (inner.width as usize).saturating_sub(prompt.chars().count()).max(1);
    let after_cursor = buf.len() - cursor_pos + placeholder.chars().count() + 1;
    let mut skipped = 0usize;
    if cursor_pos + after_cursor > field_w {
        skipped = (cursor_pos + after_cursor + 1).saturating_sub(field_w);
    }
    let elided = skipped > 0;
    let skipped = skipped.min(cursor_pos);

    let before: String = buf[skipped..cursor_pos].iter().collect();
    let cursor_char = buf.get(cursor_pos).copied().unwrap_or('\u{2588}').to_string();
    let rest: String = buf.get(cursor_pos + 1..).unwrap_or(&[]).iter().collect();

    let mut field: Vec<Span> = vec![Span::styled(prompt, theme::dim())];
    if elided {
        field.push(Span::styled("\u{2026}", theme::dim()));
    }
    field.push(Span::styled(before, theme::amber_bright().add_modifier(Modifier::BOLD)));
    field.push(Span::styled(
        cursor_char,
        Style::default().fg(theme::overlay_bg()).bg(theme::amber_bright_val()),
    ));
    field.push(Span::styled(rest, theme::amber_bright().add_modifier(Modifier::BOLD)));
    field.push(Span::styled(placeholder, theme::dim()));

    // Where the answer is going, when the prompt is about a file. It takes
    // the blank line rather than a line of its own, so the box is the same
    // height it has always been.
    let hint = nav.input_modal.hint();
    let folder = if hint.is_empty() {
        Line::from("")
    } else {
        Line::from(vec![
            Span::styled("into ", theme::muted()),
            Span::styled(
                phosphor_app::state::elide_left(hint, (inner.width as usize).saturating_sub(5)),
                theme::dim(),
            ),
        ])
    };

    let lines = vec![
        Line::from(field),
        folder,
        Line::from(vec![
            Span::styled("  enter", theme::dim()),
            Span::styled(" confirm  ", theme::muted()),
            Span::styled("esc", theme::dim()),
            Span::styled(" cancel", theme::muted()),
        ]),
    ];

    frame.render_widget(Paragraph::new(lines), inner);
}

/// The file picker: one folder, listed.
///
/// The preset browser's box and the preset browser's keys — see
/// [`render_preset_modal`] — because it is the same kind of thing: a list
/// with a cursor in it and one answer. What it adds is a header naming the
/// folder, a filter line for what has been typed, and a footer that names
/// the way out to a typed path, which is the one thing a list cannot do.
pub(super) fn render_file_picker(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let picker = &nav.file_picker;
    let area = frame.area();
    // Wide enough for the footer and for the sentence an empty folder
    // shows, which are the two longest lines in the box: a hint that is cut
    // off is a hint that has to be guessed at.
    // On a narrow screen the box takes the width it needs for the longest
    // footer (fifty-six columns) before it keeps a margin.
    let mw = 64u16.min(area.width.saturating_sub(4)).max(60.min(area.width));
    // As tall as the folder needs and no taller, up to what the terminal
    // has: five lines of frame — two borders, the header, the filter line
    // and the footer — around however much list there is. A box of twenty
    // rows over a folder holding three is a lot of empty screen.
    let rows = phosphor_app::state::picker_list_rows(area.height);
    // The export picker's here row is a row like the others.
    let shown = picker.row_count().min(rows);
    // On a save — a session or an export — the files are context rather
    // than a menu: what is already in this folder, so a name can avoid them
    // or be taken from one.
    let saving = picker.purpose.names_a_file();
    // ...and the name line has taken the line that usually carries the
    // sentence an empty folder shows, so the box grows by one to keep it.
    let body = shown + usize::from(saving && picker.visible_count() == 0);
    let mh = (body as u16 + 5).min(phosphor_app::state::picker_box_height(area.height));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    frame.render_widget(
        Block::default()
            .style(Style::default().bg(theme::overlay_bg()))
            .borders(ratatui::widgets::Borders::ALL)
            .border_style(theme::border_style())
            .title(Span::styled(
                format!(" {} ", picker.purpose.title()),
                theme::amber_bright().add_modifier(Modifier::BOLD),
            )),
        menu_area,
    );

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));

    let mut lines: Vec<Line> = vec![Line::from(Span::styled(
        picker.header(inner.width as usize),
        theme::muted(),
    ))];

    // The projects are drawn dim to say they are context. The folders are
    // not: walking is still what the list is for.
    let visible = picker.visible();
    // The export picker's here row comes first; the entries follow it.
    let head = usize::from(picker.here_row);
    for offset in (picker.scroll..picker.row_count()).take(rows) {
        hits.line(inner, lines.len(), Target::Row(List::Files, offset));
        let here = picker.cursor == offset;
        let marker = if here { "\u{25B6} " } else { "  " };
        let Some(entry) = offset.checked_sub(head).and_then(|i| visible.get(i)) else {
            let typed = picker.name.trim();
            let words = if typed.is_empty() {
                "export here \u{00b7} type a name".to_string()
            } else {
                format!("export here as {typed}{}", picker.name_suffix())
            };
            let style = if here { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::amber() };
            lines.push(Line::from(vec![Span::styled(marker, style), Span::styled(words, style)]));
            continue;
        };
        let style = if here {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        } else if entry.is_dir {
            theme::amber()
        } else if saving {
            theme::dim()
        } else {
            theme::normal()
        };
        let name = if entry.is_dir { format!("{}/", entry.name) } else { entry.name.clone() };
        let mut row = vec![Span::styled(marker, style), Span::styled(name, style)];
        // A pinned row is not where it appears to be — it is beside the
        // session file rather than in this folder — so it says so.
        if entry.pinned {
            row.push(Span::styled("  this session's takes", theme::dim()));
        }
        // A song's saved versions are not a place to open a song from but
        // a way back to an older one, and say so.
        if entry.older_saves {
            row.push(Span::styled(" \u{2014} older saves", theme::dim()));
        }
        lines.push(Line::from(row));
    }

    // One line for whichever of the two has something to say: what has been
    // typed, or why there is nothing under it. They cannot both be
    // interesting at once — a filter with matches needs no explanation.
    //
    // A save takes that line for the name, always: it is the answer, and an
    // answer that comes and goes with what happens to be in the folder is
    // one nobody can trust. The field is the input modal's — the block
    // cursor, and the extension dim after it so that what is typed lands
    // before the `.phos` rather than after it, which is the mistake that
    // produced files called `untitled`.
    if saving {
        // An empty folder still has something to say, and on a save it says
        // it where the list would have been.
        if let Some(words) = picker.empty_words() {
            lines.push(Line::from(Span::styled(format!("  {words}"), theme::dim())));
        }
        // A suggested name (the open session's, offered for a one-key
        // overwrite) is drawn dim: it reads as "enter to keep this, type to
        // replace it" rather than as something already typed.
        let name_style = if picker.name_suggested {
            theme::dim()
        } else {
            theme::amber_bright().add_modifier(Modifier::BOLD)
        };
        lines.push(Line::from(vec![
            Span::styled("  name ", theme::muted()),
            Span::styled(picker.name.as_str(), name_style),
            Span::styled(
                "\u{2588}",
                Style::default().fg(theme::overlay_bg()).bg(theme::amber_bright_val()),
            ),
            Span::styled(picker.name_suffix(), theme::dim()),
        ]));
    } else if let Some(words) = picker.empty_words() {
        lines.push(Line::from(Span::styled(format!("  {words}"), theme::dim())));
    } else if !picker.filter.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("  find ", theme::muted()),
            Span::styled(picker.filter.as_str(), theme::amber_bright()),
            Span::styled(
                format!("  {} of {}", picker.visible_count(), picker.entries.len()),
                theme::dim(),
            ),
        ]));
    } else {
        lines.push(Line::from(""));
    }

    // The footer says which of the picker's two states it is in: `j`/`k`
    // walk the list until something is typed, and are letters after that —
    // so the keys that move change, and the line has to change with them.
    // The words come from the picker itself, which is what the key handler
    // asks too, so the line cannot describe a state the keys are not in.
    lines.push(keys_line(hits, inner, lines.len(), picker.footer()));
    lines.truncate(inner.height as usize);

    frame.render_widget(Paragraph::new(lines), inner);
}

/// A box's line of keys and their words, as line `row` of its text in
/// `inner` past a two-cell indent — each key a button where it is drawn.
fn keys_line(hits: &mut HitMap, inner: Rect, row: usize, pairs: &[(&'static str, &'static str)]) -> Line<'static> {
    // Only whole keys: a pair that would be cut off is left out, with
    // those after it — the footers put the way out ahead of the extras.
    let room = usize::from(inner.width.saturating_sub(2));
    let mut used = 0;
    let fit = pairs
        .iter()
        .take_while(|(key, what)| {
            used += key.chars().count() + what.trim_end().chars().count();
            let fits = used <= room;
            used += what.chars().count() - what.trim_end().chars().count();
            fits
        })
        .count();
    let pairs = &pairs[..fit];
    if let Some(row) = u16::try_from(row).ok().filter(|&row| row < inner.height) {
        let line = Rect { x: inner.x + 2, y: inner.y + row, width: inner.width.saturating_sub(2), height: 1 };
        super::hit::footer_keys(hits, line, pairs);
    }
    let mut keys = vec![Span::styled("  ", theme::dim())];
    for (key, what) in pairs {
        keys.push(Span::styled(*key, theme::dim()));
        keys.push(Span::styled(*what, theme::muted()));
    }
    Line::from(keys)
}

/// The preset box's keys, said once for its footer and the bottom bar —
/// the way out before `d`, so a narrow bar keeps it.
pub(super) const PRESET_KEYS: &[(&str, &str)] =
    &[("j/k", " nav  "), ("enter", " save/load  "), ("esc", " close  "), ("d", " delete")];

pub(super) fn render_preset_modal(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let pm = &nav.preset_modal;
    let area = frame.area();
    let mw = 46u16.min(area.width.saturating_sub(4));

    // The save row plus one line per preset, then the hint line if there is
    // one, a blank, and the footer. Capped to the terminal, so a full bank
    // scrolls inside the modal rather than drawing off the bottom.
    // On a sampler, one more footer line says what the kit rows do — they
    // are the one place in this list where Enter does not load a preset. An
    // empty bank is said beside its own save row there instead of under the
    // list, where it would read as being about the kits.
    let kit_footer = pm.kits.is_some();
    let hint = pm.error.is_some() || (pm.entries.is_empty() && !kit_footer);
    let content = pm.item_count() + usize::from(hint) + 2 + usize::from(kit_footer);
    // Never larger than the terminal: a modal taller than the buffer it is
    // drawn into is an index past the end of the buffer.
    let mh = (content.min(u16::MAX as usize) as u16 + 2).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let title = match pm.instrument {
        Some(inst) => format!(" presets \u{2014} {} ", inst.label()),
        None => " presets ".to_string(),
    };
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(title, theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw.saturating_sub(4), mh.saturating_sub(2));
    // Reserve the blank line, the footer, and the hint line if it is showing.
    let reserved = 2 + u16::from(hint) + u16::from(kit_footer);
    let list_rows = inner.height.saturating_sub(reserved).max(1) as usize;

    // Scroll the list so the cursor stays on screen in a long bank.
    let first = pm.cursor.saturating_sub(list_rows.saturating_sub(1));

    let row_style = |selected: bool| -> (Style, &'static str) {
        if selected {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else {
            (theme::normal(), "  ")
        }
    };

    let mut lines: Vec<Line> = Vec::new();
    for row in first..pm.item_count() {
        if lines.len() >= list_rows { break; }
        hits.line(inner, lines.len(), Target::Row(List::Presets, row));
        let (style, indicator) = row_style(pm.cursor == row);
        let mut spans = vec![Span::styled(indicator, style)];
        match pm.row_at(row) {
            PresetRow::Save => {
                spans.push(Span::styled("[ save current panel ]", style));
                if kit_footer && pm.entries.is_empty() && pm.error.is_none() {
                    spans.push(Span::styled("  no presets yet", theme::dim()));
                }
            }
            PresetRow::Preset(i) => spans.push(Span::styled(pm.entries[i].as_str(), style)),
            PresetRow::SaveKit => {
                spans.push(Span::styled("[ save pads as a drum kit ]", style));
                if pm.kits.as_ref().is_some_and(Vec::is_empty) {
                    spans.push(Span::styled("  no kits yet", theme::dim()));
                }
            }
            PresetRow::Kit(i) => {
                let name = pm.kits.as_ref().and_then(|k| k.get(i)).map_or("", String::as_str);
                spans.push(Span::styled(name, style));
                spans.push(Span::styled("  drum kit", theme::dim()));
            }
        }
        lines.push(Line::from(spans));
    }

    if let Some(err) = &pm.error {
        lines.push(Line::from(Span::styled(
            err.as_str(),
            Style::default().fg(theme::rec_active_val()),
        )));
    } else if hint {
        lines.push(Line::from(Span::styled(
            "  no saved presets yet",
            theme::dim(),
        )));
    }

    lines.push(Line::from(""));
    lines.push(keys_line(hits, inner, lines.len(), PRESET_KEYS));
    if kit_footer {
        lines.push(Line::from(vec![
            Span::styled("  drum kit: ", theme::muted()),
            Span::styled("enter", theme::dim()),
            Span::styled(" opens it on the pads", theme::muted()),
        ]));
    }

    frame.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn render_fx_menu(frame: &mut Frame, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    // Position menu near center
    let mw = 28u16;
    // Every row and the border, so a new effect never pushes the plugins
    // row out of the box.
    let mh = (nav.fx_menu.item_count() as u16 + 2).min(area.height);
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    // Background
    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" add fx ", theme::amber_bright()));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 1, my + 1, mw - 2, mh.saturating_sub(2));

    let mut items: Vec<(std::borrow::Cow<'static, str>, bool)> =
        FxType::ALL.iter().map(|f| (f.label(), false)).collect();
    for m in crate::state::MidiFxType::ALL.iter().take(nav.fx_menu.midi_count()) {
        items.push((m.menu_label().into(), false));
    }

    // A screen too short for every row shows a window of them with the
    // cursor's among them: the smallest one is a row short of the whole
    // list, the plugins row included.
    let first = super::knobs::window_start(items.len() + 1, usize::from(inner.height), nav.fx_menu.cursor);
    let mut lines: Vec<Line> = Vec::new();
    for (i, (label, active)) in items.iter().enumerate().skip(first) {
        hits.line(inner, lines.len(), Target::Row(List::FxMenu, i));
        let is_cur = nav.fx_menu.cursor == i;
        let indicator = if is_cur { "\u{25B6} " } else { "  " };
        let check = if *active { "\u{25CF} " } else { "  " };
        let s = if is_cur { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() };
        lines.push(Line::from(vec![
            Span::styled(indicator, s),
            Span::styled(check, if *active { theme::amber() } else { theme::dim() }),
            Span::styled(label.clone(), s),
        ]));
    }
    hits.line(inner, lines.len(), Target::Row(List::FxMenu, items.len()));
    lines.push(plugins_row(nav.fx_menu.on_plugins_row()));

    frame.render_widget(Paragraph::new(lines), inner);
}

/// The progression editor: one row per chord — root, quality, slash bass —
/// with the cursor's column underlined and the working name in the title.
pub(super) fn render_prog_editor(frame: &mut Frame, nav: &NavState) {
    use phosphor_core::midi_fx::{NOTE_NAMES, QUALITIES};
    let ed = &nav.prog_editor;
    let area = frame.area();
    let mw = 44u16.min(area.width.saturating_sub(4));
    let mh = (ed.chords.len() as u16 + 8).min(area.height.saturating_sub(2));
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(
            format!(" progression \u{00b7} {} ", ed.name),
            theme::amber_bright(),
        ));
    frame.render_widget(block, menu_area);
    let inner = Rect::new(mx + 1, my + 1, mw - 2, mh - 2);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        "  key   root  quality  bass",
        theme::muted(),
    )));
    for (i, c) in ed.chords.iter().enumerate() {
        let here = ed.row == i;
        let cell = |col: usize, text: String| -> Span<'static> {
            let mut style = if here {
                theme::amber_bright().add_modifier(Modifier::BOLD)
            } else {
                theme::normal()
            };
            if here && ed.col == col {
                style = style.add_modifier(Modifier::UNDERLINED);
            }
            Span::styled(text, style)
        };
        let white = ["C", "D", "E", "F", "G", "A", "B"][i.min(6)];
        let quality = if c.quality == phosphor_core::midi_fx::LEARNED_QUALITY {
            "learned"
        } else {
            QUALITIES[usize::from(c.quality).min(QUALITIES.len() - 1)].0
        };
        let bass = if c.bass < 0 {
            "\u{2013}".to_string()
        } else {
            NOTE_NAMES[(c.bass as usize) % 12].to_string()
        };
        lines.push(Line::from(vec![
            Span::styled(if here { " \u{25B6} " } else { "   " }, theme::amber()),
            Span::styled(format!("{white:<5}"), theme::dim()),
            cell(0, format!("{:<6}", NOTE_NAMES[(c.root as usize) % 12])),
            cell(1, format!("{quality:<9}")),
            cell(2, bass),
        ]));
    }
    lines.push(Line::from(""));
    if ed.learn_armed {
        lines.push(Line::from(Span::styled(
            "  \u{25CF} listening \u{2014} play a chord and lift",
            theme::amber_bright(),
        )));
    }
    lines.push(Line::from(Span::styled(
        "  j/k chord \u{00b7} tab column \u{00b7} h/l turn \u{00b7} r learn",
        theme::dim(),
    )));
    lines.push(Line::from(Span::styled(
        "  a add \u{00b7} d remove \u{00b7} [ ] library \u{00b7} n name",
        theme::dim(),
    )));
    lines.push(Line::from(Span::styled(
        "  enter \u{2014} use it \u{00b7} s \u{2014} save \u{00b7} esc \u{2014} close",
        theme::dim(),
    )));
    lines.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(lines), inner);
}

pub(super) fn render_quantize_modal(frame: &mut Frame, nav: &NavState) {
    let area = frame.area();
    let mw = 36u16.min(area.width.saturating_sub(4));
    let mh = 9u16;
    let mx = (area.width.saturating_sub(mw)) / 2;
    let my = (area.height.saturating_sub(mh)) / 2;
    let menu_area = Rect::new(mx, my, mw, mh);

    frame.render_widget(Clear, menu_area);
    let block = Block::default()
        .style(Style::default().bg(theme::overlay_bg()))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme::border_style())
        .title(Span::styled(" quantize ", theme::amber_bright().add_modifier(Modifier::BOLD)));
    frame.render_widget(block, menu_area);

    let inner = Rect::new(mx + 2, my + 1, mw - 4, mh - 2);
    let qm = &nav.quantize_modal;

    let row_style = |idx: usize| -> (Style, &'static str) {
        if qm.cursor == idx {
            (theme::amber_bright().add_modifier(Modifier::BOLD), "\u{25B6} ")
        } else {
            (theme::normal(), "  ")
        }
    };

    let (s0, ind0) = row_style(0);
    let (s1, ind1) = row_style(1);
    let (s2, ind2) = row_style(2);

    let lines = vec![
        Line::from(vec![
            Span::styled(ind0, s0),
            Span::styled("grid      ", theme::dim()),
            Span::styled(format!("\u{25C0} {} \u{25B6}", qm.grid.label()), s0),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(ind1, s1),
            Span::styled("strength  ", theme::dim()),
            Span::styled(format!("\u{25C0} {}% \u{25B6}", qm.strength), s1),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled(ind2, s2),
            Span::styled(
                "[ apply ]",
                if qm.cursor == 2 { theme::amber_bright().add_modifier(Modifier::BOLD) } else { theme::normal() },
            ),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("  j/k", theme::dim()),
            Span::styled(" nav  ", theme::muted()),
            Span::styled("h/l", theme::dim()),
            Span::styled(" adjust  ", theme::muted()),
            Span::styled("enter", theme::dim()),
            Span::styled(" apply", theme::muted()),
        ]),
    ];

    frame.render_widget(Paragraph::new(lines), inner);
}

// ── Separator + Helpers ──


