//! UI rendering — phosphor solarized-dark aesthetic.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::TransportSnapshot;

use crate::state::*;
use crate::theme;

mod add_browser;
mod fx_browser;
mod audio_panel;
mod clip_gain;
use audio_panel::*;
mod audio_setup;
mod bottom_bar;
mod wavetable_hints;
use bottom_bar::*;
mod cells;
use cells::*;
mod mode_tag;
mod motion;
pub(crate) use mode_tag::mode_tag;
use mode_tag::Where;
mod deck_strip;
use deck_strip::*;
mod export;
mod favourites;
mod library;
pub(crate) mod hit;
use hit::{BracePart, Control, Edge, HitMap, KeyRoom, List, Target, ViewTab};
mod hit_tips;
mod clip_view;
use clip_view::*;
mod context_menu;
mod side_picker;
mod source_picker;
pub(crate) mod piano_roll;
use piano_roll::render_piano_roll;
mod roll_lane;
pub(crate) mod roll_overview;
mod overlays;
mod pattern_field;
use overlays::*;
mod tour;
mod device;
pub(crate) use device::curve::PlotMap;
mod space_menu;
use space_menu::render_space_menu;
pub(crate) mod fx;
mod keyboard;
mod keyboard_px;
mod key_glow;
mod note_card;
mod note_inspector;
mod pitch_view;
mod note_lanes;
pub(crate) use note_lanes::keys_recently_held;
// The tests measure the roll against it; the layout reads it through
// `roll_grid_cells`.
#[cfg(test)]
pub(crate) use note_inspector::inspector_width as note_inspector_width;
pub(crate) mod kit;
mod knobs;
mod lanes;
mod lane_pixels;
mod fade_marks;
mod roll_pixels;
use lanes::*;
pub(crate) use lanes::{brace_shown, span_columns};
mod lfo;
mod midi_fx_panel;
mod chordulator_panel;
mod tonnetz_panel;
mod wingman_panel;
mod midi_map;
use midi_map::*;
mod versions;
mod history;
mod practice;
pub(crate) mod playground;
mod sampler;
pub(crate) use sampler::{band_pad_at, wave_column, wave_frame};
pub(crate) use params::{selector_label, value_text};
pub(crate) mod meters;
mod params;
mod plugin_browser;
mod plugin_panel;
mod presets;
pub(crate) use plugin_panel::{missing_lines, missing_reason, missing_style, plugin_fx_hint, plugin_value_text};
mod sequencer;
mod sequencer_labels;
use sequencer::*;
pub(crate) use sequencer_labels::lane_label;
mod ruler;
use ruler::*;
pub(crate) mod transport;
use transport::{render_top_bar, transport_rows};
mod master_panel;
pub(crate) mod mixer;
mod track_hints;
mod strip_panel;
mod tracks;
use tracks::*;
mod envelope_lane;
mod take_lanes;
mod envelope_picker;
pub(crate) use envelope_lane::readout as envelope_readout;
mod track_header;
use track_header::{header_width, render_header};

const TRACK_H: u16 = 3;
const FX_PANEL_W: u16 = 24;

/// The smallest window the layout is drawn into. Smaller, and the screen
/// asks for more room instead.
const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

/// How many track rows the tracks pane has room for on a screen this tall:
/// what the top bar, the ruler, the bottom bar and the deck's line leave,
/// shared with the clip view when it is open — which keeps its tab line and
/// eight rows, and gives the tracks half the rest, or five tracks' worth
/// when there is room for that. At least one, whatever the size.
pub(crate) fn track_rows(nav: &NavState, height: u16) -> usize {
    let fixed = transport_rows(height)
        + strip_height(nav, height)
        + ruler_rows(nav, height)
        + u16::from(nav.deck_strip.is_some())
        + 1;
    let room = height.saturating_sub(fixed);
    let room = if nav.lower_pane_shown() {
        let five = phosphor_app::state::MAX_VISIBLE_TRACKS as u16 * TRACK_H;
        (room / 2).max(five).min(room.saturating_sub(9))
    } else {
        room
    };
    usize::from((room / TRACK_H).max(1))
}

/// What a window too small to draw Phosphor in shows: a request for room,
/// clipped to whatever there is.
fn render_too_small(frame: &mut Frame, area: Rect) {
    if area.is_empty() {
        return;
    }
    frame.render_widget(Clear, area);
    let text = format!("Make the window bigger: Phosphor needs {MIN_WIDTH}×{MIN_HEIGHT}");
    let middle = Rect { y: area.y + area.height.saturating_sub(1) / 2, height: 1, ..area };
    frame.render_widget(
        Paragraph::new(text).style(theme::bg()).alignment(Alignment::Center),
        middle,
    );
}

/// `line` cut to `width` cells, ending in `…` where it was cut, in the
/// style of the text it cut — the styled twin of
/// [`phosphor_app::state::elide_right`], which does the cutting. A line a
/// widget simply clipped read as a word that stopped (`lea`, `quanti`), not
/// as a line with more to say.
fn fit_line(line: Line<'_>, width: usize) -> Line<'_> {
    if line.width() <= width {
        return line;
    }
    if width == 0 {
        return Line::default();
    }
    let mut room = width;
    let mut spans = Vec::new();
    for span in line.spans {
        let len = span.content.chars().count();
        if len < room {
            room -= len;
            spans.push(span);
            continue;
        }
        // The span the edge falls in: cut it with room for the `…`, or —
        // when it would end exactly at the edge — mark it anyway, since
        // more follows it.
        let text = phosphor_app::state::elide_right(&format!("{}\u{2026}", span.content), room);
        spans.push(Span::styled(text, span.style));
        break;
    }
    Line { spans, ..line }
}

/// Rendering context for a single track row. Bundles all the per-track
/// state needed by render_header and render_clips so we don't pass 9 args.
struct TrackCtx<'a> {
    track: &'a TrackState,
    index: usize,
    is_cursor: bool,
    is_selected: bool,
    is_dimmed: bool,
    vu_level: f32,
    nav: &'a NavState,
    /// Which clips are linked, counted once a frame for every row.
    links: &'a phosphor_app::state::LinkCensus,
    /// The group of the clip the cursor holds, whose copies are marked.
    held_link: Option<u32>,
}

/// [`draw`] for a test, which has no mouse to keep a map for.
#[cfg(test)]
pub(crate) fn render(
    frame: &mut Frame,
    transport: &TransportSnapshot,
    nav: &NavState,
    status: Option<&str>,
) {
    draw(frame, transport, nav, status, &mut HitMap::default());
}

/// Draw a frame, registering everything clickable in `hits` as it is
/// drawn — the map the mouse reads (see [`hit`]).
///
/// `status` is the transient message for the bottom bar — a save path, a
/// deletion, a refusal — or `None` when the last one has expired. It is
/// passed in rather than read off `NavState` because it belongs to the app,
/// not to the navigation state.
pub(crate) fn draw(
    frame: &mut Frame,
    transport: &TransportSnapshot,
    nav: &NavState,
    status: Option<&str>,
    hits: &mut HitMap,
) {
    hits.clear();
    crate::pixels::begin();
    let area = frame.area();
    crate::debug_log::log("RENDER", &format!(
        "area={}x{} tracks={} clip_view={} pane={:?}",
        area.width, area.height, nav.tracks.len(), nav.clip_view_visible, nav.focused_pane,
    ));
    // A terminal can report no size at all — some ptys do before they are
    // given one — or be dragged down to a sliver. Below the smallest size the
    // layout is built for, say so instead of drawing; the next frame with
    // room draws everything again.
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        render_too_small(frame, area);
        return;
    }
    frame.render_widget(Clear, area);
    frame.render_widget(Block::default().style(theme::bg()), area);

    // The practice room and the playground take the whole screen under the
    // top bar: the drill or the circles are the thing being looked at, and
    // the transport strip above still says where the song is.
    // The mixer too: every strip side by side, its meters as tall as the
    // screen allows.
    if nav.practice.open || nav.playground_screen.open || nav.mixer.open {
        let chunks = room_rows(nav, area);
        render_top_bar(frame, chunks[0], nav, transport, hits);
        if nav.practice.open {
            practice::render_practice(frame, chunks[1], nav, hits);
        } else if nav.playground_screen.open {
            playground::render_playground(frame, chunks[1], nav, hits);
        } else {
            mixer::render(frame, chunks[1], nav, hits);
        }
        if let Some(text) = nav.deck_strip.as_deref() {
            render_deck_strip(frame, chunks[2], text);
        }
        render_bottom_bar(frame, chunks[3], nav, status, hits);
        // The playground's and the mixer's pickers and questions open over
        // them.
        if !nav.practice.open {
            overlays(frame, transport, nav, hits);
        }
        return;
    }

    let chunks = panes(nav, area);
    let mut ci = 0;
    render_top_bar(frame, chunks[ci], nav, transport, hits); ci += 1;
    render_ruler_strip(frame, chunks[ci], nav, transport, hits); ci += 1;
    render_ruler(frame, chunks[ci], nav, transport, hits); ci += 1;
    render_tracks(frame, chunks[ci], nav, transport, hits); ci += 1;

    if let Some(scope) = nav.motion.scope.as_deref() {
        motion::scope::render(frame, chunks[ci], chunks[ci + 1], scope);
        ci += 2;
    } else if nav.clip_view_visible {
        render_clip_view_tabs(frame, chunks[ci], nav, hits); ci += 1;
        render_clip_view(frame, chunks[ci], nav, transport, hits); ci += 1;
    } else {
        tracks::render_empty_song(frame, chunks[ci], nav, hits);
        ci += 1;
    }
    if let Some(text) = nav.deck_strip.as_deref() {
        render_deck_strip(frame, chunks[ci], text);
    }
    ci += 1;
    render_bottom_bar(frame, chunks[ci], nav, status, hits);
    overlays(frame, transport, nav, hits);
}

/// A room's rows, top to bottom — the practice room's, the playground's:
/// the top bar, the room, the deck's line and the bottom bar.
fn room_rows(nav: &NavState, area: Rect) -> std::rc::Rc<[Rect]> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(8),
            Constraint::Length(u16::from(nav.deck_strip.is_some())),
            Constraint::Length(1),
        ])
        .split(area)
}

/// How the playground lays its circles out on a `w` × `h` screen: what
/// its keys step by, the same the drawing uses.
pub(crate) fn playground_shape(nav: &NavState, w: u16, h: u16) -> playground::Shape {
    let room = room_rows(nav, Rect::new(0, 0, w, h))[1];
    playground::shape(playground::body(nav, room), nav)
}

/// The screen's rows, top to bottom: the transport, the ruler's strip,
/// the ruler, the tracks, the clip view's tabs and its body (or the space
/// they would take), the deck's line and the bottom bar.
fn panes(nav: &NavState, area: Rect) -> std::rc::Rc<[Rect]> {
    // The front end sizes `track_rows` from the screen each frame; a frame
    // drawn without it (a test's, the first) still fits the rows it has.
    let actual_track_count = nav.pane_rows().len().min(track_rows(nav, area.height));
    let tracks_h = (actual_track_count as u16) * TRACK_H;

    let strip_h = strip_height(nav, area.height);
    let mut constraints = vec![
        Constraint::Length(transport_rows(area.height)), // the transport (buffer 1)
        Constraint::Length(strip_h), // the ruler's tempo and signature rows, while it is open
        Constraint::Length(ruler_rows(nav, area.height)), // ruler: the sections over the bars
        Constraint::Length(tracks_h), // tracks (buffer 2) — sized to actual content
    ];

    if nav.lower_pane_shown() {
        constraints.push(Constraint::Length(1)); // clip view tabs (buffer 3 header)
        constraints.push(Constraint::Min(8));    // clip view content (buffer 3)
    } else {
        constraints.push(Constraint::Min(0));
    }

    constraints.push(Constraint::Length(u16::from(nav.deck_strip.is_some()))); // the deck's line
    constraints.push(Constraint::Length(1)); // bottom bar

    Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area)
}

/// How many pitch rows the piano roll draws on a `w` × `h` screen — what
/// the keys' scrolling has to agree with, or the cursor walks out of the
/// drawn rows before the view follows it (or the view scrolls with the
/// cursor still in sight).
pub(crate) fn piano_rows(nav: &NavState, w: u16, h: u16) -> u8 {
    if w < MIN_WIDTH || h < MIN_HEIGHT || !nav.clip_view_visible {
        return 1;
    }
    let body = panes(nav, Rect::new(0, 0, w, h))[5];
    let focused = nav.focused_pane == Pane::ClipView && nav.clip_view.focus == ClipViewFocus::PianoRoll;
    let lane_open = nav.clip_view.piano_roll.automation_open && nav.active_clip().is_some();
    roll_lane::roll_rows(usize::from(body.height), focused, lane_open).clamp(1, 127) as u8
}

/// How many cells wide the roll's note grid is on a screen this size: the
/// clip view less the effect panel and its separator, the note inspector
/// on a wide screen, and the keys' column — what the renderer is given,
/// so the keys scroll the window the screen shows.
pub(crate) fn roll_grid_cells(nav: &NavState, w: u16, h: u16) -> usize {
    if w < MIN_WIDTH || h < MIN_HEIGHT {
        return 0;
    }
    let body = panes(nav, Rect::new(0, 0, w, h))[5];
    let side = note_inspector::inspector_width(body.width);
    let kit = nav.active_clip_track().is_some_and(|t| t.drum_kit().is_some());
    usize::from(body.width.saturating_sub(FX_PANEL_W + 1 + side)).saturating_sub(piano_roll::key_width(kit) + 1)
}

/// Whatever is open over the panes, each covering what it hides in the
/// hit map: a click never reaches through an overlay.
fn overlays(frame: &mut Frame, transport: &TransportSnapshot, nav: &NavState, hits: &mut HitMap) {
    let area = frame.area();
    // Overlays. The what's-new card is checked first: it is shown at startup,
    // before the player has touched anything, and takes the screen until it is
    // dismissed — nothing else can be open beneath it.
    //
    // The export panel sits under its own questions and its picker, which
    // draw over it from the chain below.
    //
    // Each covers what it hides in the hit map. A panel or a question
    // ignores a click outside its keys, so a stray click never answers it;
    // the Space menu lays its own cover, which backs out as Esc does.
    let mod_box = matches!(
        nav.wavetable_mod.mode,
        phosphor_app::wavetable::gesture::Mode::Choosing { .. } | phosphor_app::wavetable::gesture::Mode::List(_)
    );
    let panel = !nav.whats_new.open && (nav.export.open || nav.audio_setup.open || nav.lfo.open.is_some() || mod_box);
    if panel {
        hits.cover(area, Target::Cover);
    }
    if nav.export.open && !nav.whats_new.open {
        export::render_export(frame, nav, hits);
    }
    if nav.audio_setup.open && !nav.whats_new.open {
        audio_setup::render_audio_setup(frame, nav, hits);
    }
    // The LFO panel, under the questions it raises.
    if let Some(open) = nav.lfo.open.filter(|_| !nav.whats_new.open) {
        lfo::render_lfo_panel(frame, nav, open, transport, hits);
    }
    // The wavetable synth's source list and routings list, over its panel.
    if !nav.whats_new.open {
        device::modulation::render_sources(frame, nav, hits);
        device::modulation::render_routings(frame, nav, hits);
        device::curve::render_editor(frame, nav, hits);
        device::table_editor::render_editor(frame, nav, hits);
    }
    // Each modal lays its cover first, so anything it registers itself
    // lies above it.
    let cover = |hits: &mut HitMap| hits.cover(area, Target::Cover);
    if nav.whats_new.open {
        // A click off the card puts it away, as Esc does; the card itself
        // is read with the wheel, as with the arrows, and its keys click.
        hits.cover(area, Target::Dismiss);
        render_whats_new(frame, nav, hits);
    } else if nav.tour.is_open() {
        tour::render_tour(frame, nav, hits);
    } else if let Some(menu) = nav.context_menu.as_ref() {
        context_menu::render_context_menu(frame, menu, hits);
    } else if let Some(picker) = nav.side_picker.as_ref() {
        side_picker::render(frame, nav, picker, hits);
    } else if let Some(picker) = nav.audio_setup.computer.picker.as_ref() {
        source_picker::render(frame, picker, hits);
    } else if let Some(picker) = nav.automation.picker.as_ref() {
        envelope_picker::render(frame, nav, picker, hits);
    } else if nav.confirm_modal.open {
        cover(hits);
        render_confirm_modal(frame, nav, hits);
    } else if let Some(open) = nav.note_card.as_ref() {
        cover(hits);
        note_card::render_note_card(frame, nav, open, hits);
    } else if nav.input_modal.open {
        cover(hits);
        render_input_modal(frame, nav);
    } else if nav.file_picker.open {
        cover(hits);
        render_file_picker(frame, nav, hits);
    } else if nav.prog_editor.open {
        cover(hits);
        render_prog_editor(frame, nav, hits);
    } else if let Some(pick) = nav.ruler.stamp.as_ref() {
        cover(hits);
        render_stamp_list(frame, pick);
    } else if let Some(browser) = nav.plugin_browser().filter(|_| !nav.space_menu.open) {
        // A step down inside the effects browser, drawn over its sheet.
        fx_browser::render(frame, nav, hits);
        cover(hits);
        plugin_browser::render(frame, nav, browser, hits);
    } else if nav.instrument_modal.open {
        cover(hits);
        add_browser::render(frame, nav, hits);
    } else if nav.preset_modal.open {
        cover(hits);
        presets::render(frame, nav, hits);
    } else if nav.favourites_view.open {
        cover(hits);
        favourites::render(frame, nav, hits);
    } else if nav.library.open {
        cover(hits);
        library::render(frame, nav, hits);
    } else if nav.midi_learn.list_open {
        cover(hits);
        render_midi_map(frame, nav, hits);
    } else if nav.space_menu.open {
        render_space_menu(frame, nav, hits);
    } else if nav.versions.open {
        cover(hits);
        versions::render_versions(frame, nav, hits);
    } else if nav.history.open {
        cover(hits);
        history::render_history(frame, nav, hits);
    } else if nav.fx_menu.open {
        cover(hits);
        fx_browser::render(frame, nav, hits);
    }
}

// ── Top Bar ──

