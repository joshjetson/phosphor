//! UI rendering: an audio track's clip view — where the piano roll is on
//! an instrument track. There are no notes to edit: what there is to see
//! is the input the track records and how loud it is, and for the clip
//! under the cursor its takes, its gain, its file and its waveform.

use super::*;

use phosphor_app::audio_track::setup::input_label;
use phosphor_app::state::audio_fade;

/// Rows the waveform takes when there is room for it.
const WAVE_ROWS: usize = 4;

pub(super) fn render_audio_panel(frame: &mut Frame, area: Rect, nav: &NavState, hits: &mut HitMap) {
    let (w, h) = (area.width as usize, area.height as usize);
    if w == 0 || h == 0 {
        return;
    }
    let Some(track) = nav.active_clip_track().or_else(|| nav.current_track()) else { return };
    let tc = theme::track_color(track.color_index);
    let mut lines: Vec<Line> = Vec::new();

    // The track: what it records, and whether it is heard.
    let monitoring = if track.monitor { "monitoring on" } else { "monitoring off" };
    let computer = &nav.audio_setup.computer;
    let records = if track.input.is_computer() {
        match computer.effective(&track.computer) {
            phosphor_core::computer_audio::Target::Everything => "all computer audio".to_string(),
            app => format!("{} (computer audio)", app.words()),
        }
    } else {
        input_label(track.input).to_string()
    };
    lines.push(Line::from(vec![
        Span::styled(format!(" {} ", track.name.to_uppercase()), Style::default().fg(tc).add_modifier(Modifier::BOLD)),
        Span::styled(
            format!("\u{b7} records {records} \u{b7} {monitoring}{}", if track.armed { " \u{b7} armed" } else { "" }),
            theme::normal(),
        ),
    ]));
    let trouble = if track.input.is_computer() {
        computer.trouble_for(&track.computer)
    } else {
        nav.audio_setup.missing_input(track.input).map(|why| {
            format!("{} records silence \u{b7} {why} \u{b7} Enter on the input picks another", input_label(track.input))
        })
    };
    match trouble {
        Some(why) => lines.push(Line::from(Span::styled(format!(" {why}"), Style::default().fg(theme::rec_active_val())))),
        None => lines.push(input_meter_line(track, nav, w)),
    }

    let clip = nav.active_clip().filter(|c| c.audio.is_some());
    // Where the waveform went, for a window's picture of it.
    let mut waveform = None;
    match clip.and_then(|c| Some((c, c.audio.as_ref()?))) {
        Some((clip, audio)) => {
            let take = audio.active_take();
            lines.push(Line::from(vec![
                Span::styled(format!(" clip {} ", clip.number), theme::amber_bright().add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!(
                        "\u{b7} take {} of {} \u{b7} gain {} \u{b7} {} beats",
                        audio.active + 1,
                        audio.takes.len(),
                        super::clip_gain::gain_label(audio.gain),
                        clip.length_ticks / phosphor_core::transport::Transport::PPQ,
                    ),
                    theme::normal(),
                ),
            ]));
            lines.push(sync_line(clip, audio, nav));
            let path = match take {
                Some(t) if t.path.as_os_str().is_empty() => "not on disk yet \u{b7} the next save writes it".to_string(),
                Some(t) => t.path.display().to_string(),
                None => String::new(),
            };
            lines.push(if audio.is_missing() {
                Line::from(Span::styled(
                    format!(" file missing: {path} \u{b7} put it back and open the song again"),
                    Style::default().fg(theme::rec_active_val()),
                ))
            } else {
                Line::from(Span::styled(format!(" {path}"), theme::dim()))
            });
            // Its fades, as the engine plays them.
            let index = nav.clip_view_target.map(|(_, c)| c);
            let fades = index.map_or((None, None), |c| audio_fade::drawn(&track.clips, c, &nav.tempo));
            if let Some(c) = index.filter(|_| audio.fades.any() || fades.1.is_some()) {
                lines.push(Line::from(Span::styled(format!(" {}", fades_words(&track.clips, c, nav)), theme::normal())));
            }
            let rows = WAVE_ROWS.min(h.saturating_sub(lines.len() + 1));
            if rows > 0 {
                let mut view = nav.timeline;
                view.fit(clip.start_tick, clip.start_tick + clip.length_ticks, &nav.tempo);
                let window = view.window(&nav.tempo);
                if crate::pixels::on() {
                    let rect = Rect { y: area.y + lines.len() as u16, height: rows as u16, ..area };
                    waveform = Some((rect, window, fades, clip, audio));
                }
                let dots = wave_dots(&window, clip, audio, w, rows, &nav.tempo, &fades);
                let curve = super::fade_marks::curve_dots(&window, &fades, w, rows);
                let (ink, amber) = (Style::default().fg(tc), Style::default().fg(theme::glow().playhead));
                for (row, marks) in dots.iter().zip(&curve) {
                    let spans: Vec<Span> = row
                        .iter()
                        .zip(marks)
                        .map(|(&bits, &mark)| {
                            let glyph = super::kit::plot::braille_char(bits | mark).to_string();
                            Span::styled(glyph, if mark != 0 { amber } else { ink })
                        })
                        .collect();
                    lines.push(Line::from(spans));
                }
            }
        }
        None => lines.push(Line::from(Span::styled(
            if track.armed { " no clip here yet \u{b7} R records" } else { " no clip here yet \u{b7} r arms, R records" },
            theme::dim(),
        ))),
    }

    // The keys this view answers, at the bottom when there is room: each a
    // button for its key on this tab.
    let keys_at = (lines.len() < h).then(|| {
        lines.push(Line::from(Span::styled(
            " [ ] take \u{b7} j/k gain \u{b7} r arm \u{b7} R record \u{b7} i monitoring \u{b7} spc+g audio setup \u{b7} w sync \u{b7} < > bpm \u{b7} enter pitch",
            theme::muted(),
        )));
        lines.len() - 1
    });
    lines.truncate(h);
    frame.render_widget(Paragraph::new(lines), area);
    if let Some(y) = keys_at.map(|y| area.y + y as u16) {
        // Where each key sits in the line above, one cell each.
        for (x, key) in [(1, '['), (3, ']'), (12, 'j'), (14, 'k'), (23, 'r'), (31, 'R'), (42, 'i'), (77, 'w'), (86, '<'), (88, '>')] {
            hits.add(Rect::new(area.x + x, y, 1, 1).intersection(area), Target::TabKey(ClipTab::PianoRoll, key));
        }
        // "enter pitch": the take editor, as Enter opens it.
        let enter = Target::Key(crossterm::event::KeyCode::Enter, crossterm::event::KeyModifiers::NONE);
        hits.add(Rect::new(area.x + 96, y, 11, 1).intersection(area), enter);
    }
    if let Some((rect, window, fades, clip, audio)) = waveform {
        super::lane_pixels::audio_clip(frame.buffer_mut(), rect.intersection(area), &window, clip, audio, &nav.tempo, &fades, tc);
    }
}

/// How the clip follows the tempo: its sync, the tempo it was made at, and
/// a "…" while its render is being made.
fn sync_line<'a>(clip: &Clip, audio: &phosphor_app::state::AudioClip, nav: &NavState) -> Line<'a> {
    use phosphor_app::stretch::SyncMode;
    let waiting = phosphor_app::stretch::follow::clip_is_pending(clip, &nav.tempo);
    let text = format!(
        " {}{}",
        phosphor_app::stretch::sync_words(audio.sync, audio.bpm),
        if waiting { " \u{b7} \u{2026}" } else { "" }
    );
    Line::from(Span::styled(text, if audio.sync == SyncMode::Off { theme::dim() } else { theme::normal() }))
}

/// The clip's two fades in a line: "fade in 1 beat linear · crossfade 1/8
/// equal power" — `f` held changes them.
fn fades_words(clips: &[Clip], idx: usize, nav: &NavState) -> String {
    use audio_fade::FadeEnd;
    let part = |end: FadeEnd| {
        let slot = audio_fade::slot(clips, idx, end);
        let fade = audio_fade::fade_of(clips, slot);
        let what = if slot.cross { "crossfade" } else { end.words() };
        let Some(clip) = clips.get(slot.clip).filter(|_| fade.is_on()) else { return format!("{what} off") };
        let span = match slot.end {
            FadeEnd::In => (clip.start_tick, clip.start_tick + fade.ticks),
            FadeEnd::Out => (clip.end_tick() - fade.ticks, clip.end_tick()),
        };
        format!("{what} {} {}", phosphor_app::state::span_words(&nav.tempo, span.0, span.1), fade.shape.name())
    };
    format!("{} \u{b7} {}", part(FadeEnd::In), part(FadeEnd::Out))
}


/// The track's input level, as wide as the panel allows, red after a clip.
/// With no input to read, why not, in words.
fn input_meter_line<'a>(track: &TrackState, nav: &NavState, w: usize) -> Line<'a> {
    // The computer's sound has its own capture, started by arming.
    if track.input.is_computer() && nav.audio_setup.computer.open.is_none() {
        let why = if track.armed { "R starts it" } else { "arming the track starts it" };
        return Line::from(Span::styled(format!(" not recording the computer yet \u{b7} {why}"), theme::dim()));
    }
    if nav.audio_setup.input.is_none() && !track.input.is_computer() {
        let why = nav.audio_setup.no_input.as_deref().unwrap_or("arming the track opens it");
        return Line::from(Span::styled(format!(" no input \u{b7} {why}"), theme::dim()));
    }
    let level = track.handle.as_ref().map_or(0.0, |h| h.input_vu.get().0);
    let clipped = nav.audio_setup.clipped(track.mixer_id.unwrap_or(usize::MAX));
    super::kit::meter::input_line(" input ", level, w.saturating_sub(8).min(40) as u16, clipped)
}
