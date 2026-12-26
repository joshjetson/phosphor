//! Every control on every device drags: a sweep through the instruments,
//! the effects, the MIDI effects, a plugin's panel, the pads, the step
//! grid, the LFO and the track's strip, each in every view it has, at the
//! usual size and the smallest.
//!
//! For each control the cursor is put there as the keys would walk it, so
//! the page or the scroll that shows it is the one on screen; then the
//! frame must have registered it, a drag on it — up and down, and
//! sideways — must change the song, and one `u` must take the whole drag
//! back. A control the keys cannot turn at these settings either (a
//! delay's milliseconds while it is synced) is idle, not a failure. A
//! device added later that draws a control without registering it fails
//! here by name.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::plugins::Format;
use phosphor_app::state::{
    ClipTab, ClipViewFocus, FxPanelTab, FxType, FxView, InputModalKind, InstrumentType, MidiFxType, Pane, SeqBand, TrackElement,
};

use crate::app::App;
use crate::test_mouse::{app as song, click, double_click, frame_at, mouse};
use crate::test_plugins::tests::fixture_plugin_as;
use crate::test_support::press;
use crate::ui::hit::{Control, Target};

/// The sizes every view is swept at: the usual and the smallest.
const SIZES: [(u16, u16); 2] = [(120, 40), (60, 16)];

/// Everything a drag on a device or a strip could change, as text.
fn song_state(app: &App) -> String {
    let n = &app.nav;
    let source = n.sampler_source.as_deref().map(|m| format!("{:?}", m.params));
    let tracks: Vec<String> = n
        .tracks
        .iter()
        .map(|t| {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}",
                t.synth_params,
                t.fx_chain.iter().map(|f| (&f.params, f.bypass)).collect::<Vec<_>>(),
                t.midi_fx,
                t.sampler,
                t.sequencer,
                t.lfos,
                t.volume,
                t.pan,
                t.sends
            )
        })
        .collect();
    format!("{tracks:?}{source:?}{}", n.tempo_bpm)
}

/// How a control fared along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Drags,
    /// The frame drew the device with the cursor on the control, and
    /// registered nothing for it.
    Unregistered,
    /// Registered, but a drag either way changed nothing, where the keys
    /// do change it.
    Dead,
    /// Neither a drag nor the keys change it, at these settings.
    Idle,
    /// The drag changed the song, but one `u` did not take it all back.
    NotOneUndo,
    /// The drag turned it and left nothing on the undo stack: the keys it
    /// presses keep this one off it too.
    KeysKeepOffUndo,
}

impl Verdict {
    /// Whether the mouse does all the keys do here.
    fn fine(self) -> bool {
        matches!(self, Self::Drags | Self::Idle | Self::KeysKeepOffUndo)
    }
}

/// The two ways a control is dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    UpDown,
    Sideways,
}

/// Drag `target` up to `cells` cells along `axis` — up or right when
/// positive — as far as the screen has room, and let go.
fn drag_along(app: &mut App, (w, h): (u16, u16), target: Target, axis: Axis, cells: i32) -> bool {
    let Some(r) = app.mouse.hits.find(target) else { return false };
    let start = (i32::from(r.x + r.width / 2), i32::from(r.y));
    let step = match axis {
        Axis::UpDown => (0, -cells.signum()),
        Axis::Sideways => (cells.signum(), 0),
    };
    let fits = |(x, y): (i32, i32)| x >= 0 && y >= 0 && x < i32::from(w) && y < i32::from(h);
    let at = |(x, y): (i32, i32)| (x as u16, y as u16);
    if !fits((start.0 + step.0, start.1 + step.1)) {
        return false;
    }
    mouse(app, MouseEventKind::Down(MouseButton::Left), at(start), KeyModifiers::NONE);
    let mut now = start;
    for _ in 0..cells.abs() {
        let next = (now.0 + step.0, now.1 + step.1);
        if !fits(next) {
            break;
        }
        now = next;
        mouse(app, MouseEventKind::Drag(MouseButton::Left), at(now), KeyModifiers::NONE);
    }
    mouse(app, MouseEventKind::Up(MouseButton::Left), at(now), KeyModifiers::NONE);
    true
}

/// One control along one axis: registered where the one frame drawn with
/// the cursor on it put it, turned by a drag one way or the other, and the
/// drag one undo step. `Dead` here may yet be idle — see [`keys_turn`].
/// The map that frame made serves both drags: a value turning moves
/// nothing on the screen.
fn sweep_one(app: &mut App, size: (u16, u16), target: Target, axis: Axis) -> Verdict {
    frame_at(app, size.0, size.1);
    if app.mouse.hits.find(target).is_none() {
        return Verdict::Unregistered;
    }
    let before = song_state(app);
    for cells in [3, -3] {
        let steps = app.nav.undo_stack.done().len();
        // A press soon after the last one on the same control is a double
        // click's second half, but one that drags is a drag all the same.
        if !drag_along(app, size, target, axis, cells) {
            continue;
        }
        if song_state(app) != before {
            if app.nav.undo_stack.done().len() == steps {
                return Verdict::KeysKeepOffUndo;
            }
            app.perform_undo();
            return if song_state(app) == before { Verdict::Drags } else { Verdict::NotOneUndo };
        }
    }
    Verdict::Dead
}

/// A control no drag turned: whether the keys turn it, in `app` fresh with
/// the cursor on it — h and l, held first with Enter where its keys must
/// hold it. A track's level, pan and sends always have somewhere to go.
fn keys_turn(app: &mut App, target: Target) -> bool {
    if matches!(target, Target::Track(..)) {
        return true;
    }
    let before = song_state(app);
    let hold = matches!(target, Target::Control(Control::Pad(_) | Control::Seq(..)));
    for key in ['l', 'h'] {
        if hold {
            press(app, KeyCode::Enter);
        }
        for _ in 0..3 {
            press(app, KeyCode::Char(key));
        }
        if hold {
            press(app, KeyCode::Esc);
        }
        if song_state(app) != before {
            return true;
        }
    }
    false
}

/// What a sweep of one view found: each control's verdict along each axis.
struct Sweep {
    name: String,
    total: usize,
    found: Vec<(usize, Axis, Verdict)>,
}

impl Sweep {
    fn failed(&self) -> Vec<&(usize, Axis, Verdict)> {
        self.found.iter().filter(|f| !f.2.fine()).collect()
    }

    /// One row of the table: the view, its controls, and for each axis
    /// whether every control drags.
    fn line(&self) -> String {
        let axis = |axis: Axis| {
            let tried = self.found.iter().filter(|f| f.1 == axis).count();
            let bad: Vec<_> = self.found.iter().filter(|f| f.1 == axis && !f.2.fine()).map(|f| (f.0, f.2)).collect();
            match bad.len() {
                0 => "yes".to_string(),
                n if n == tried => format!("no {:?}", bad[0].1),
                n => format!("partial {n}/{tried} {:?}", &bad[..n.min(4)]),
            }
        };
        let count = |verdict: Verdict| self.found.iter().filter(|f| f.1 == Axis::UpDown && f.2 == verdict).count();
        let mut notes = String::new();
        if count(Verdict::Idle) > 0 {
            notes.push_str(&format!("  ({} idle, as the keys)", count(Verdict::Idle)));
        }
        if count(Verdict::KeysKeepOffUndo) > 0 {
            notes.push_str(&format!("  ({} off undo, as the keys)", count(Verdict::KeysKeepOffUndo)));
        }
        format!("{:<40} {:>3}  up/down {:<10} sideways {}{notes}", self.name, self.total, axis(Axis::UpDown), axis(Axis::Sideways))
    }
}

/// Sweep `count` controls of a view: for each, `setup` builds the app,
/// `place` puts the cursor on control `i` as the keys would, and `target`
/// names what a press on it should find.
fn sweep(
    name: &str,
    size: (u16, u16),
    setup: &dyn Fn() -> App,
    count: &dyn Fn(&App) -> usize,
    place: &dyn Fn(&mut App, usize),
    target: &dyn Fn(usize) -> Target,
) -> Sweep {
    let mut app = setup();
    let total = count(&app);
    let mut found = Vec::new();
    // Every control is dragged up and down. Sideways goes through the same
    // turn, so once a view proves it — but every time where across is a
    // control's own: a track's level, pan and sends, an EQ band.
    let across_each = total > 0 && matches!(target(0), Target::Track(..) | Target::Control(Control::EqBand(_)));
    for i in 0..total {
        let axes: &[Axis] = if i == 0 || across_each { &[Axis::UpDown, Axis::Sideways] } else { &[Axis::UpDown] };
        for &axis in axes {
            place(&mut app, i);
            let mut verdict = sweep_one(&mut app, size, target(i), axis);
            if verdict == Verdict::Dead {
                let mut fresh = setup();
                place(&mut fresh, i);
                if !keys_turn(&mut fresh, target(i)) {
                    verdict = Verdict::Idle;
                }
            }
            found.push((i, axis, verdict));
        }
    }
    Sweep { name: format!("{name} @{}x{}", size.0, size.1), total, found }
}

// ── The setups ──

/// A track playing `instrument`, its `[inst]` tab in front with the keys,
/// the face or the panel as `face` asks. `None` when it has no face.
fn inst(instrument: InstrumentType, face: bool) -> Option<App> {
    let mut app = song();
    app.create_instrument_track(instrument);
    app.nav.clip_view_visible = true;
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    app.nav.clip_view.synth_param_cursor = 0;
    if app.nav.face_here().is_some() != face {
        press(&mut app, KeyCode::Char('v'));
    }
    (app.nav.face_here().is_some() == face).then_some(app)
}

/// A track playing `instrument` with its clip-view `tab` in front.
fn tab(instrument: InstrumentType, tab: ClipTab) -> App {
    let mut app = inst(instrument, false).or_else(|| inst(instrument, true)).unwrap();
    app.nav.clip_view.clip_tab = tab;
    app
}

/// The same track, the narrow `[synth]` column beside the piano roll.
fn strip(instrument: InstrumentType) -> App {
    let mut app = tab(instrument, ClipTab::PianoRoll);
    app.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app
}

/// A synth track with `fx` in its chain, its panel or face open.
fn effect(fx: FxType, face: bool) -> Option<App> {
    let mut app = inst(InstrumentType::Synth, false)?;
    let outcome = app.nav.add_fx(fx);
    app.apply_fx_add(outcome);
    open_first_slot(&mut app);
    if app.nav.face_here().is_some() != face {
        press(&mut app, KeyCode::Char('v'));
    }
    (app.nav.face_here().is_some() == face).then_some(app)
}

/// A synth track with the MIDI effect `fx` in its rack, its panel open.
fn midi_effect(fx: MidiFxType) -> App {
    let mut app = inst(InstrumentType::Synth, false).unwrap();
    let track = app.nav.track_cursor;
    app.add_midi_fx(track, fx);
    open_first_slot(&mut app);
    assert!(app.nav.clip_view.fx.midi_slot.is_some());
    app
}

/// Enter on the rack's first slot.
fn open_first_slot(app: &mut App) {
    app.nav.clip_view.focus = ClipViewFocus::FxPanel;
    app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
    app.nav.clip_view.fx_cursor = 0;
    press(app, KeyCode::Enter);
    assert_eq!(app.nav.clip_view.clip_tab, ClipTab::Fx);
}

/// The EQ's panel, its third band (a bell) held as Enter holds it.
fn held_eq_band() -> App {
    let mut app = effect(FxType::Eq, false).unwrap();
    app.nav.clip_view.fx.band = 2;
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.clip_view.fx.locked);
    app
}

fn place_inst(app: &mut App, i: usize) {
    app.nav.clip_view.synth_param_cursor = i;
}

fn place_fx(app: &mut App, i: usize) {
    app.nav.clip_view.fx.band = i;
}

fn panel_len(app: &App) -> usize {
    app.nav.panel_len()
}

fn fx_len(app: &App) -> usize {
    app.nav.current_track().map_or(0, |t| t.fx_chain[0].params.len())
}

fn midi_len(app: &App) -> usize {
    app.nav.current_track().map_or(0, |t| t.midi_fx[0].fx_type.params().len())
}

fn inst_control(i: usize) -> Target {
    Target::Control(Control::Inst(i))
}

/// The organ's face: a drawbar is grabbed by its footage — the one cell of
/// it drawn at every size — and dragged along the bar; the rest are
/// controls as on any face.
fn organ_control(i: usize) -> Target {
    if phosphor_dsp::organ::Set::of(i).is_some() {
        Target::Drawbar { param: i, level: 0 }
    } else {
        inst_control(i)
    }
}

fn strip_control(i: usize) -> Target {
    Target::Control(Control::Strip(i))
}

fn fx_control(i: usize) -> Target {
    Target::Control(Control::Fx(i))
}

/// Every view of every instrument — panel, face, the narrow strip — and
/// a plugin instrument's, at `size`.
fn instrument_sweeps(size: (u16, u16)) -> Vec<Sweep> {
    let sine = fixture_plugin_as(Format::Clap, phosphor_test_plugin::SINE_ID, true);
    let mut out = Vec::new();
    for &instrument in InstrumentType::ALL.iter().chain(&[InstrumentType::Plugin(sine)]) {
        let label = instrument.label();
        for face in [false, true] {
            if inst(instrument, face).is_some() {
                let view = if face { "face" } else { "panel" };
                let setup = || inst(instrument, face).unwrap();
                let control: &dyn Fn(usize) -> Target =
                    if face && instrument == InstrumentType::B3 { &organ_control } else { &inst_control };
                out.push(sweep(&format!("{label} {view}"), size, &setup, &panel_len, &place_inst, control));
            }
        }
        out.push(sweep(&format!("{label} [synth] strip"), size, &|| strip(instrument), &panel_len, &place_inst, &strip_control));
    }
    out
}

/// Every effect and MIDI effect, a plugin effect, the pads, the step
/// grid, the LFO and the track's strip, at `size`.
fn other_sweeps(size: (u16, u16)) -> Vec<Sweep> {
    let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
    let mut out = Vec::new();
    for &fx in FxType::ALL.iter().chain(&[FxType::Plugin(gain)]) {
        for face in [false, true] {
            if effect(fx, face).is_none() {
                continue;
            }
            let name = format!("{} {}", fx.label(), if face { "face" } else { "panel" });
            let setup = || effect(fx, face).unwrap();
            match (fx, face) {
                (FxType::Eq, false) => {
                    let band = |i| Target::Control(Control::EqBand(i));
                    out.push(sweep(&format!("{name} bands"), size, &setup, &|_| FxView::TRIM + 1, &place_fx, &band));
                    let control = |i| Target::Control(Control::EqHeld(i));
                    let place = |app: &mut App, i| app.nav.clip_view.fx.control = i;
                    out.push(sweep(&format!("{name} held band"), size, &held_eq_band, &|_| FxView::CONTROLS, &place, &control));
                }
                (FxType::Eq, true) => {
                    let knob = |i| Target::Control(Control::EqKnob(i));
                    let place = |app: &mut App, i| app.nav.clip_view.fx.face_knob = i;
                    // Which band, its six controls, the trim.
                    out.push(sweep(&name, size, &setup, &|_| 8, &place, &knob));
                }
                _ => out.push(sweep(&name, size, &setup, &fx_len, &place_fx, &fx_control)),
            }
        }
    }
    for fx in MidiFxType::ALL {
        out.push(sweep(&format!("{} (midi) panel", fx.label()), size, &|| midi_effect(fx), &midi_len, &place_fx, &fx_control));
    }
    // The sampler's pad panel: the knobs the pad under the cursor offers.
    out.push(sweep(
        "sampler pads panel",
        size,
        &|| tab(InstrumentType::Sampler, ClipTab::Pads),
        &|app| app.sampler_knobs().len(),
        &|app, i| app.nav.clip_view.sampler.knob = i,
        &|i| Target::Control(Control::Pad(i)),
    ));
    // The step grid's two panels: the step's and the pattern's.
    for band in [SeqBand::Step, SeqBand::Pattern] {
        out.push(sweep(
            &format!("step grid {band:?} panel"),
            size,
            &|| {
                let mut app = tab(InstrumentType::Sequencer, ClipTab::Sequencer);
                app.nav.clip_view.sequencer.focus_band(band);
                app
            },
            &|app| {
                let track = app.nav.current_track().unwrap();
                crate::app::sequencer_keys::knobs_of(track.sequencer.as_deref().unwrap(), band).len()
            },
            &|app, i| app.nav.clip_view.sequencer.knob = i,
            &|i| Target::Control(Control::Seq(band, i)),
        ));
    }
    // The track header's level, pan and sends: laid out afresh on a small
    // screen, so swept at both sizes.
    let first = song().nav.track_cursor;
    let elements = [TrackElement::Volume, TrackElement::Pan, TrackElement::SendA, TrackElement::SendB];
    out.push(sweep(
        "track strip: fader pan sends",
        size,
        &|| {
            let mut app = song();
            app.nav.focused_pane = Pane::Tracks;
            app
        },
        &|_| elements.len(),
        &|_, _| {},
        &|i| Target::Track(first, elements[i]),
    ));
    // The two sends' return levels and the master's volume: the same
    // fader, on rows the pane may have to scroll to.
    let buses: Vec<usize> = song().nav.tracks.iter().enumerate().filter(|(_, t)| t.is_bus()).map(|(i, _)| i).collect();
    assert_eq!(buses.len(), 3, "the song has two sends and a master");
    out.push(sweep(
        "bus and master faders",
        size,
        &|| {
            let mut app = song();
            app.nav.focused_pane = Pane::Tracks;
            app
        },
        &|_| buses.len(),
        &|app, i| {
            app.nav.track_cursor = buses[i];
            app.nav.track_selected = true;
            app.nav.track_element = TrackElement::Volume;
            app.nav.keep_cursor_in_view();
        },
        &|i| Target::Track(buses[i], TrackElement::Volume),
    ));
    // A group's level, pan and sends: a strip of its own above the track
    // it holds.
    out.push(sweep(
        "group strip: fader pan sends",
        size,
        &|| {
            let mut app = song();
            let strip = crate::state::TrackState::new("group 1", 0, false, phosphor_core::project::TrackKind::Group, vec![]);
            app.build_group(strip, (first, first));
            assert!(app.nav.tracks[first].is_group());
            app.nav.focused_pane = Pane::Tracks;
            app
        },
        &|_| elements.len(),
        &|_, _| {},
        &|i| Target::Track(first, elements[i]),
    ));
    // The LFO's box, opened on the synth's cutoff: a box of its own five
    // rows that neither scrolls nor pages, so the usual size is enough.
    if size != SIZES[0] {
        return out;
    }
    out.push(sweep(
        "lfo box",
        size,
        &|| {
            let mut app = inst(InstrumentType::Synth, false).unwrap();
            app.nav.clip_view.synth_param_cursor = 2;
            press(&mut app, KeyCode::Char('~'));
            if app.nav.lfo.open.is_none() {
                press(&mut app, KeyCode::Char('~'));
            }
            assert!(app.nav.lfo.open.is_some());
            app
        },
        &|_| phosphor_app::lfo::panel::Row::ALL.len(),
        &|app, i| {
            if let Some(open) = app.nav.lfo.open.as_mut() {
                open.row = phosphor_app::lfo::panel::Row::ALL[i];
            }
        },
        &|i| Target::Control(Control::Lfo(i)),
    ));
    out
}

/// Print the table — seen with `--nocapture` — and fail on any control
/// the keys can turn and a drag cannot, naming it.
fn check(found: &[Sweep]) {
    let report: Vec<String> = found.iter().map(Sweep::line).collect();
    eprintln!("{}", report.join("\n"));
    let failed: Vec<String> = found.iter().filter(|s| !s.failed().is_empty()).map(|s| format!("{}: {:?}", s.name, s.failed())).collect();
    assert!(failed.is_empty(), "controls a drag cannot turn:\n{}", failed.join("\n"));
}

// Four ways, so the sweeps run side by side.

#[test]
fn every_instrument_control_drags_at_the_usual_size() {
    check(&instrument_sweeps(SIZES[0]));
}

#[test]
fn every_instrument_control_drags_at_the_smallest_size() {
    check(&instrument_sweeps(SIZES[1]));
}

#[test]
fn every_effect_pad_step_lfo_and_strip_control_drags_at_the_usual_size() {
    check(&other_sweeps(SIZES[0]));
}

#[test]
fn every_effect_pad_step_lfo_and_strip_control_drags_at_the_smallest_size() {
    check(&other_sweeps(SIZES[1]));
}

/// Press `target`, walk the pointer through `path` (cells from the press,
/// right and up positive), and let go.
fn drag_path(app: &mut App, target: Target, path: &[(i32, i32)]) {
    let r = app.mouse.hits.find(target).unwrap();
    let (x, y) = (i32::from(r.x + r.width / 2), i32::from(r.y));
    let cell = |(dx, dy): (i32, i32)| ((x + dx) as u16, (y - dy) as u16);
    mouse(app, MouseEventKind::Down(MouseButton::Left), cell((0, 0)), KeyModifiers::NONE);
    for &step in path {
        mouse(app, MouseEventKind::Drag(MouseButton::Left), cell(step), KeyModifiers::NONE);
    }
    mouse(app, MouseEventKind::Up(MouseButton::Left), cell(*path.last().unwrap()), KeyModifiers::NONE);
}

/// A drag turns by the way it starts and that way only: a diagonal three
/// up and three right is three steps, not six, and a drag up that drifts
/// sideways turns by the rows alone — as three presses of `l`.
#[test]
fn a_drag_turns_along_the_way_it_starts() {
    let setup = || {
        let mut app = inst(InstrumentType::Synth, false).unwrap();
        place_inst(&mut app, 2);
        frame_at(&mut app, 120, 40);
        app
    };
    let target = inst_control(2);
    let mut keyed = setup();
    for _ in 0..3 {
        press(&mut keyed, KeyCode::Char('l'));
    }
    let params = |app: &App| app.nav.current_track().unwrap().synth_params.clone();

    let mut diagonal = setup();
    drag_path(&mut diagonal, target, &[(1, 1), (2, 2), (3, 3)]);
    assert_eq!(params(&diagonal), params(&keyed), "a diagonal counted both ways");

    let mut drifting = setup();
    drag_path(&mut drifting, target, &[(0, 1), (-1, 2), (-2, 2), (-3, 3), (2, 3)]);
    assert_eq!(params(&drifting), params(&keyed), "sideways drift turned a drag up");

    // And a track's fader started sideways ignores the rows it strays over.
    let mut app = song();
    let track = app.nav.track_cursor;
    let fader = Target::Track(track, TrackElement::Volume);
    let level = app.nav.tracks[track].volume;
    drag_path(&mut app, fader, &[(1, 0), (2, 1), (3, -1)]);
    let mut straight = song();
    drag_path(&mut straight, fader, &[(1, 0), (2, 0), (3, 0)]);
    assert_eq!(app.nav.tracks[track].volume, straight.nav.tracks[track].volume);
    assert_ne!(app.nav.tracks[track].volume, level);
}

/// The EQ's band picker on its face is a knob too: a drag walks the bands
/// as h and l walk them.
#[test]
fn the_eq_faces_band_knob_drags_through_the_bands() {
    let mut app = effect(FxType::Eq, true).unwrap();
    app.nav.clip_view.fx.face_knob = 0;
    frame_at(&mut app, 120, 40);
    let band = app.nav.clip_view.fx.band;
    assert!(drag_along(&mut app, (120, 40), Target::Control(Control::EqKnob(0)), Axis::UpDown, 2));
    assert_eq!(app.nav.clip_view.fx.band, band + 2);
}

/// A band's double click holds it as Enter does, and its controls come up
/// under the chips; a click on one walks to it as j and k do, without
/// letting the band go, a drag turns it as h and l do, and a double click
/// types a value into it.
#[test]
fn a_held_eq_bands_controls_are_clicked_dragged_and_typed() {
    let mut app = effect(FxType::Eq, false).unwrap();
    frame_at(&mut app, 120, 40);
    double_click(&mut app, Target::Control(Control::EqBand(2)));
    assert!(app.nav.clip_view.fx.locked, "the double click did not hold the band");
    let mut keyed = held_eq_band();
    click(&mut app, Target::Control(Control::EqHeld(4)));
    assert!(app.nav.clip_view.fx.locked, "the click let go of the band");
    assert_eq!(app.nav.clip_view.fx.control, 4);
    while keyed.nav.clip_view.fx.control != 3 {
        let key = if keyed.nav.clip_view.fx.control < 3 { 'j' } else { 'k' };
        press(&mut keyed, KeyCode::Char(key));
    }
    // The Q, picked and turned two notches.
    click(&mut app, Target::Control(Control::EqHeld(3)));
    assert!(drag_along(&mut app, (120, 40), Target::Control(Control::EqHeld(3)), Axis::UpDown, 2));
    press(&mut keyed, KeyCode::Char('l'));
    press(&mut keyed, KeyCode::Char('l'));
    let params = |app: &App| app.nav.current_track().unwrap().fx_chain[0].params.clone();
    assert_eq!(params(&app), params(&keyed));
    assert_ne!(params(&app), params(&effect(FxType::Eq, false).unwrap()), "the drag turned nothing");
    assert!(app.nav.clip_view.fx.locked, "the drag let go of the band");

    std::thread::sleep(std::time::Duration::from_millis(450));
    double_click(&mut app, Target::Control(Control::EqHeld(1)));
    assert!(app.nav.input_modal.open && app.nav.input_modal.kind == InputModalKind::ControlValue);
    assert_eq!(app.nav.clip_view.fx.control, 1);
}

/// Every place on the playground is drawn and registered at the usual
/// size and the smallest — each circle and its cue mark, the add circle,
/// both decks' cue and stop, the crossfader, the mix, the top line's
/// three, and the add list's rows — and the crossfader drags.
#[test]
fn every_playground_place_is_registered_at_every_size() {
    use phosphor_app::playground::decks::Deck;
    use crate::ui::hit::Spot;
    for (w, h) in SIZES {
        let mut app = song();
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Char('a'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        frame_at(&mut app, w, h);
        let mut spots = vec![Spot::Circle(0), Spot::CircleCue(0), Spot::Port(0), Spot::Canvas, Spot::Add, Spot::Crossfader, Spot::Mix];
        spots.extend([Spot::Quantum, Spot::MixLength, Spot::CueRoute]);
        for deck in Deck::BOTH {
            spots.extend([Spot::DeckCue(deck), Spot::DeckStop(deck)]);
        }
        for spot in spots {
            assert!(app.mouse.hits.find(Target::Playground(spot)).is_some(), "{spot:?} is not on the {w}x{h} screen");
        }
        let fader = |app: &App| app.nav.playground.shown_crossfader();
        let before = fader(&app);
        assert!(drag_along(&mut app, (w, h), Target::Playground(Spot::Crossfader), Axis::Sideways, 3));
        assert!(fader(&app) > before, "a drag along the crossfader did not move it");
        press(&mut app, KeyCode::Char('a'));
        frame_at(&mut app, w, h);
        assert!(app.mouse.hits.find(Target::Playground(Spot::AddRow(0))).is_some(), "the add list is not on the {w}x{h} screen");
    }
}
