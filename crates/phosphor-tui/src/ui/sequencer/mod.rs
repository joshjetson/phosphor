//! UI rendering: the step grid.
//!
//! # What is on the screen
//!
//! A drum machine's face. Eight lanes, one row each, sixteen buttons across —
//! the kick above the snare above the hats — with the step numbers over the
//! top and a light that chases across every lane as the pattern plays.
//!
//! Below it, three bands of controls that `j`/`k` walks down into:
//!
//! * **step** — what the step under the cursor plays: one pitch control,
//!   chord, voicing, gate. On a kit it is the lane's panel instead, because a
//!   drum step says only *when*;
//! * **pattern** — the child instrument, length, rate, swing, the velocities,
//!   mode and key;
//! * **slots** — the eight patterns, what is queued, and the chain.
//!
//! Everything here reads. Not one function in this module changes a pattern —
//! the keys do that, and only by naming a [`SeqOp`](phosphor_app::sequencer::ops::SeqOp).
//! The lanes and what sits over them are [`grid`]'s; the bands under them
//! are [`panels`]'; this file gathers what they read and lays them out.
//!
//! # What this replaced, and why
//!
//! One lane at a time, with the other seven behind it as dimmed ghosts and a
//! one-glyph-per-step map underneath. The first person to use it wrote one
//! step and watched three marks appear — the step, its ghost, and its dot on
//! the map — and could not tell which of them they had asked for. Lanes as
//! rows are what a step sequencer looks like; a hit is now exactly one mark,
//! on the row named after the sound it plays.
//!
//! # Fitting
//!
//! Eight rows of lanes and a ruler is eleven of the terminal's lines, and an
//! eighty-by-twenty-four terminal with four tracks on it has eight. So the
//! sections are laid out in priority order: the lanes and the band with the
//! cursor on it are never dropped, and below eleven rows the grid falls back
//! to the lane being written with the sound strip above it standing in for
//! the rows. The steps themselves never shrink below two columns — a pattern
//! is paged rather than squeezed.

use super::*;
use super::knobs::{register, window, window_spots, Knob, LaidOut, Panel};

use phosphor_app::sequencer::{chords, SequencerState};
use phosphor_dsp::drum_rack::DrumKit;

use super::sequencer_labels::{drum_label, lane_label};
use phosphor_core::pattern::{
    Chord, Lane, Mode, PatternBlock, Rate, Step, SwitchQuant, Voicing, LANES, MAX_STEPS, SLOTS,
    STEP_COUNTS,
};

mod grid;
mod panels;
#[cfg(test)]
mod tests;

use grid::{coaching_line, geometry, grid_lines, header_line, lane_strip, ruler_line};
use panels::{pattern_rows, readout_line, slots_line, step_rows};

/// The letter a slot is called by.
fn slot_letter(slot: u8) -> char {
    (b'A' + slot.min(SLOTS as u8 - 1)) as char
}

/// Everything the sections read, gathered once.
struct Seq<'a> {
    state: &'a SequencerState,
    view: &'a SequencerView,
    /// The clip view is focused and this is the tab it is showing.
    focused: bool,
    width: usize,
    /// Which step the audio thread is on, when this track's pattern is running
    /// *and* the slot being looked at is the one playing.
    playhead: Option<usize>,
    /// The queued switch's slot and how many steps away it lands, worked
    /// out from the transport and the song's bars when the panel is built.
    countdown: Option<(u8, i64)>,
    colour: Color,
    /// The instrument the sequencer drives, for the child knob.
    child: Option<InstrumentType>,
    /// The drum machine it plays, which names the rows.
    kit: Option<DrumKit>,
    /// How many lanes get a row. Eight is the machine's face; fewer is a
    /// terminal too short for it, and the rows scroll under the cursor.
    lane_window: usize,
    /// How many clips are sitting on the track — a running pattern and a clip
    /// of the same part is the doubled-notes trap.
    clips: usize,
}

impl Seq<'_> {
    fn steps(&self) -> usize {
        self.state.pattern().step_count()
    }

    fn band(&self) -> SeqBand {
        self.view.band
    }

    /// Whether a band has the cursor *and* the view has the keyboard.
    fn on(&self, band: SeqBand) -> bool {
        self.focused && self.view.band == band
    }

    fn lane(&self) -> &Lane {
        self.state.lane()
    }

    /// Whether this is a kit, in which case a lane is a sound and the grid is
    /// eight of them stacked up.
    fn is_kit(&self) -> bool {
        !self.state.pattern().lanes[0].is_pitched()
    }

    /// The lanes that get a row, in the order they are drawn.
    ///
    /// All eight, on a kit and on a keyboard alike. On a kit that is the
    /// machine's face — a step written on the snare row is visibly on the
    /// snare. On a melodic pattern the same eight rows are how a chord gets
    /// layered: a seventh on one row and the ninth above it on the next,
    /// which is a thing the engine has always played and the view used to
    /// hide. Fewer rows only when the terminal is too short for eight, and
    /// then they scroll under the cursor.
    fn lane_rows(&self) -> Vec<usize> {
        let window = self.lane_window.clamp(1, LANES);
        // The cursor stays inside the window, roughly in the middle of it, so
        // that walking down the kit scrolls the rows rather than losing them.
        let start = self
            .state
            .lane_cursor()
            .saturating_sub(window / 2)
            .min(LANES - window);
        (start..start + window).collect()
    }

    /// Whether the strip has to stand in for rows that are not on the screen.
    fn shows_every_lane(&self) -> bool {
        self.lane_window >= LANES
    }

    /// Whether the pattern under the editor has anything on it at all.
    fn is_empty(&self) -> bool {
        self.state
            .pattern()
            .lanes
            .iter()
            .all(|lane| lane.steps.iter().all(|step| !step.on))
    }

    fn step(&self) -> &Step {
        self.state.step()
    }

    /// The shared knob panel, told where this view's cursor is standing.
    /// The knobs are drawn in the column the grid's lane labels use.
    fn panel(&self, band: SeqBand) -> Panel {
        Panel {
            cursor: self.view.knob,
            active: self.on(band),
            locked: self.view.locked,
            focused: self.focused,
            colour: self.colour,
            width: self.width,
            indent: LABEL_W + 4,
        }
    }

    fn knob_rows(&self, title: &str, knobs: &[Knob], band: SeqBand) -> LaidOut {
        self.panel(band).rows(title, knobs)
    }
}

/// The lane label column: a cursor mark, two characters of name, and a mute
/// or solo mark. Narrow, because every column it takes is a column the steps
/// do not get.
const LABEL_W: usize = 4;

/// Draw the step grid.
///
/// The lanes come first and are never dropped: a drum machine that is not
/// showing its lanes is not showing anything. Everything else is fitted
/// around them in priority order, and the band with the cursor on it is
/// always drawn — a panel too tall for its space scrolls to the row being
/// used rather than being cut off at the bottom.
pub(super) fn render_sequencer(
    frame: &mut Frame,
    area: Rect,
    nav: &NavState,
    snap: &TransportSnapshot,
    hits: &mut HitMap,
) {
    let (width, height) = (area.width as usize, area.height as usize);
    if width == 0 || height == 0 {
        return;
    }

    let Some(track) = nav.current_track() else { return };
    let Some(state) = track.sequencer.as_deref() else {
        frame.render_widget(
            Paragraph::new(Span::styled("  no sequencer on this track", theme::dim())),
            area,
        );
        return;
    };

    let mut seq = Seq {
        state,
        view: &nav.clip_view.sequencer,
        focused: nav.focused_pane == Pane::ClipView
            && nav.clip_view.focus == ClipViewFocus::PianoRoll
            && nav.clip_view.clip_tab == ClipTab::Sequencer,
        width,
        // The light belongs to the pattern that is sounding. Drawing it on a
        // slot that is only being looked at would be a chase running through
        // a pattern nobody can hear.
        playhead: nav
            .sequencer_playhead(nav.track_cursor)
            .filter(|_| state.is_playing() && state.live_slot() == state.selected_slot())
            .map(|step| step.min(MAX_STEPS - 1)),
        countdown: state.countdown(snap.position_ticks, &nav.tempo),
        colour: theme::track_color(track.color_index),
        child: track.instrument_type,
        kit: track.drum_kit(),
        lane_window: LANES,
        clips: track.clips.len(),
    };
    // Eight rows for eight sounds as soon as there is room for them: that is
    // the face of the machine, and with it there is no need for the strip.
    // Below that the rows scroll — three lanes of a kit still shows the kick
    // against the hat, which one lane never can.
    //
    // The four are the header, the ruler, the step panel and the slots; the
    // fifth, when the rows do not all fit, is the strip that stands in for
    // them, and the sixth is the chord readout a melodic pattern carries.
    let fixed = if seq.is_kit() { 5 } else { 6 };
    seq.lane_window = if height >= LANES + fixed - 1 {
        LANES
    } else {
        height.saturating_sub(fixed).clamp(1, LANES)
    };
    let seq = seq;

    let geometry = geometry(&seq);
    let grid = grid_lines(&seq, geometry);
    let (step_panel, step_cursor_row, step_spots) = step_rows(&seq);
    let (pattern_panel, pattern_cursor_row, pattern_spots) = pattern_rows(&seq);

    // header, strip, ruler, grid, coaching, step, readout, pattern, slots
    const HEADER: usize = 0;
    const STRIP: usize = 1;
    const RULER: usize = 2;
    const GRID: usize = 3;
    const COACH: usize = 4;
    const STEP: usize = 5;
    const READOUT: usize = 6;
    const PATTERN: usize = 7;
    const SLOTS: usize = 8;

    let coaching = seq.is_empty();
    let readout = !seq.is_kit();
    let mut show = [
        1,
        usize::from(!seq.shows_every_lane()),
        1,
        grid.len(),
        usize::from(coaching),
        1,
        usize::from(readout),
        1,
        1,
    ];
    let sum = |show: &[usize; 9]| show.iter().sum::<usize>();

    // Too little room: give up the sections a player can do without, in the
    // order they can be done without, and never the band being used.
    //
    // The pattern's settings go first — they are set once and read rarely.
    // The chord readout outlives them, because on a keyboard it is the only
    // thing that says what a step is actually playing. The ruler goes last
    // of all: numbered steps are half of what makes a grid readable as
    // positions rather than as a wall of blocks.
    let band = seq.band();
    for &index in &[PATTERN, READOUT, COACH, SLOTS, STEP, STRIP, RULER] {
        if sum(&show) <= height {
            break;
        }
        let essential = (index == STEP && band == SeqBand::Step)
            || (index == PATTERN && band == SeqBand::Pattern)
            || (index == SLOTS && band == SeqBand::Slots);
        if !essential {
            show[index] = 0;
        }
    }

    // Room to spare: the rest of the panel being used first, then the other.
    let mut extras: Vec<(usize, usize)> = Vec::new();
    if band == SeqBand::Step {
        extras.push((STEP, step_panel.len()));
    } else if band == SeqBand::Pattern {
        extras.push((PATTERN, pattern_panel.len()));
    }
    extras.push((STEP, step_panel.len()));
    extras.push((PATTERN, pattern_panel.len()));
    for (index, wanted) in extras {
        if show[index] == 0 || show[index] >= wanted {
            continue;
        }
        let spare = height.saturating_sub(sum(&show));
        show[index] += spare.min(wanted - show[index]);
    }

    // Where a click finds each step's number on the ruler, each lane's
    // name and each of its steps.
    let grid_y = area.y + (show[HEADER] + show[STRIP] + show[RULER]) as u16;
    if show[RULER] > 0 && grid_y > area.y {
        for step in geometry.first..geometry.first + geometry.count {
            if let Some(x) = geometry.x_of(step) {
                let w = geometry.cell.saturating_sub(1).max(1) as u16;
                hits.add(Rect::new(area.x + x as u16, grid_y - 1, w, 1).intersection(area), Target::SeqStep(step));
            }
        }
    }
    for (row, &lane) in seq.lane_rows().iter().take(show[GRID]).enumerate() {
        let y = grid_y + row as u16;
        if y >= area.bottom() {
            break;
        }
        hits.add(Rect::new(area.x, y, LABEL_W as u16, 1), Target::SeqLane(lane));
        for step in geometry.first..geometry.first + geometry.count {
            if let Some(x) = geometry.x_of(step) {
                let w = geometry.cell.saturating_sub(1).max(1) as u16;
                hits.add(Rect::new(area.x + x as u16, y, w, 1), Target::Step(lane, step));
            }
        }
    }

    let mut lines: Vec<Line> = Vec::new();
    if show[HEADER] > 0 {
        lines.push(fit_line(header_line(&seq), seq.width));
    }
    if show[STRIP] > 0 {
        lines.push(lane_strip(&seq));
    }
    if show[RULER] > 0 {
        lines.push(ruler_line(&seq, geometry));
    }
    lines.extend(grid.into_iter().take(show[GRID]));
    if show[COACH] > 0 {
        lines.push(coaching_line(&seq));
    }
    // Each panel's knobs where its window of rows lands, for the clicks.
    let mut panel = |lines: &mut Vec<Line<'static>>, rows: Vec<Line<'static>>, spots, count, cursor, band| {
        let shown = window_spots(spots, rows.len(), count, cursor);
        let top = Rect { y: area.y + lines.len() as u16, height: count as u16, ..area }.intersection(area);
        register(hits, top, &shown, |knob| Control::Seq(band, knob));
        lines.extend(window(rows, count, cursor));
    };
    panel(&mut lines, step_panel, step_spots, show[STEP], step_cursor_row, SeqBand::Step);
    if show[READOUT] > 0 {
        lines.push(readout_line(&seq));
    }
    panel(&mut lines, pattern_panel, pattern_spots, show[PATTERN], pattern_cursor_row, SeqBand::Pattern);
    let slots_at = (show[SLOTS] > 0).then(|| {
        lines.push(slots_line(&seq));
        lines.len() - 1
    });

    lines.truncate(height);
    frame.render_widget(Paragraph::new(lines), area);
    // Each slot's letter a click picks, as h/l walk the slots; a double
    // click queues it, as Enter does.
    if let Some(y) = slots_at.and_then(|y| u16::try_from(y).ok()).filter(|&y| y < area.height) {
        for slot in 0..SLOTS {
            let x = area.x + (LABEL_W + 4 + slot * 3) as u16;
            hits.add(Rect::new(x, area.y + y, 2, 1).intersection(area), Target::Row(crate::ui::hit::List::Slots, slot));
        }
    }
}
