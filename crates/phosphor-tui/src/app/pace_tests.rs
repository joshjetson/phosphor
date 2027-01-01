//! The redraw decision, with time made up: each sign makes a frame, rest
//! makes none past the heat and the safety frame, and due moments land.

use super::*;

const MS: Duration = Duration::from_millis(1);

/// A pace that drew its first frame at `t0`, long enough ago to be at rest.
fn resting(t0: Instant) -> Pace {
    let mut pace = Pace::default();
    assert!(pace.wants_frame(t0, Signs::default()), "the first pass always draws");
    pace.drew(t0, true);
    pace
}

/// Step through `span` at the pace's own waits from `start`, with `signs`
/// each pass; answers the frames drawn.
fn run(pace: &mut Pace, start: Instant, span: Duration, signs: impl Fn(Instant) -> Signs, moved: bool) -> u64 {
    let before = pace.drawn;
    let mut now = start;
    while now < start + span {
        if pace.wants_frame(now, signs(now)) {
            pace.drew(now, moved);
        }
        now += pace.wait(now).max(MS);
    }
    pace.drawn - before
}

#[test]
fn rest_draws_only_the_safety_frame() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    // The first frame heats the screen; past the heat, ten seconds of rest.
    let rest = t0 + HOT_FOR + 10 * MS;
    run(&mut pace, t0, HOT_FOR + 10 * MS, |_| Signs::default(), false);
    let frames = run(&mut pace, rest, Duration::from_secs(10), |_| Signs::default(), false);
    assert!((9..=11).contains(&frames), "ten seconds at rest drew {frames} frames, not one a second");
}

#[test]
fn rest_waits_long_and_never_past_the_safety_frame() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    // The heat spent, a safety frame drawn: a long wait, no frame.
    let cool = t0 + HOT_FOR + 10 * MS;
    assert!(pace.wants_frame(cool, Signs::default()), "the safety frame was skipped");
    pace.drew(cool, false);
    let later = cool + 50 * MS;
    assert!(!pace.wants_frame(later, Signs::default()));
    assert_eq!(pace.wait(later), IDLE_TURN);
    // Just before the next safety frame, the wait ends on it.
    let near = cool + SAFETY - 20 * MS;
    assert!(!pace.wants_frame(near, Signs::default()));
    assert_eq!(pace.wait(near), 20 * MS);
    assert!(pace.wants_frame(cool + SAFETY, Signs::default()), "the safety frame was skipped");
}

#[test]
fn each_sign_draws_and_keeps_drawing_for_the_heat() {
    let signs = [
        Signs { input: true, ..Signs::default() },
        Signs { moving: true, ..Signs::default() },
        Signs { changed: true, ..Signs::default() },
    ];
    for sign in signs {
        let t0 = Instant::now();
        let mut pace = resting(t0);
        let at = t0 + Duration::from_secs(3);
        // At rest first: no frame.
        pace.drew(at - 500 * MS, false);
        assert!(!pace.wants_frame(at - 400 * MS, Signs::default()));
        assert!(pace.wants_frame(at, sign), "{sign:?} drew nothing");
        pace.drew(at, false);
        assert_eq!(pace.wait(at), FRAME);
        // Still at the full rate to the end of the heat, with nothing new...
        let last = at + HOT_FOR - 50 * MS;
        assert!(pace.wants_frame(last, Signs::default()));
        pace.drew(last, false);
        // ...and at rest once the heat is spent.
        let after = at + HOT_FOR + 10 * MS;
        assert!(!pace.wants_frame(after, Signs::default()), "{sign:?} never cooled");
    }
}

#[test]
fn a_screen_that_moved_keeps_itself_drawn() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    // A warning blinking every half second: each frame differs from the last.
    let frames = run(&mut pace, t0, Duration::from_secs(5), |_| Signs::default(), true);
    assert!(frames > 250, "a moving screen fell off the full rate: {frames} frames in 5 s");
}

#[test]
fn playing_draws_every_frame() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    let playing = |_| Signs { moving: true, ..Signs::default() };
    let frames = run(&mut pace, t0 + Duration::from_secs(5), Duration::from_secs(1), playing, false);
    let every = (Duration::from_secs(1).as_millis() / FRAME.as_millis()) as u64;
    assert!(frames + 1 >= every, "playing drew {frames} frames in a second, not {every}");
}

#[test]
fn busy_work_gets_fast_passes_without_frames() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    let at = t0 + Duration::from_secs(3);
    pace.drew(at - 100 * MS, false);
    let busy = Signs { busy: true, ..Signs::default() };
    assert!(!pace.wants_frame(at, busy), "busy work drew a frame");
    assert_eq!(pace.wait(at), FRAME);
}

#[test]
fn a_timer_wakes_the_loop_on_its_moment_without_a_frame() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    let rest = t0 + HOT_FOR + 10 * MS;
    pace.drew(rest, false);
    let wake = rest + 40 * MS;
    let signs = Signs { wake: Some(wake), ..Signs::default() };
    assert!(!pace.wants_frame(rest + 10 * MS, signs), "a timer drew a frame by itself");
    assert_eq!(pace.wait(rest + 10 * MS), 30 * MS, "the rest's wait overshot the timer");
    // Run out and not yet acted on: no wait of nothing, no spinning.
    assert!(!pace.wants_frame(wake + 5 * MS, signs));
    assert_eq!(pace.wait(wake + 5 * MS), IDLE_TURN);
}

#[test]
fn a_due_moment_gets_one_frame() {
    let t0 = Instant::now();
    let mut pace = resting(t0);
    let rest = t0 + HOT_FOR + 10 * MS;
    pace.drew(rest, false);
    let due = rest + 300 * MS;
    let signs = Signs { due: Some(due), ..Signs::default() };
    assert!(!pace.wants_frame(rest + 10 * MS, signs));
    assert!(pace.wait(rest + 10 * MS) <= IDLE_TURN);
    assert_eq!(pace.wait(due - 5 * MS), 5 * MS, "the wait overshot the due moment");
    assert!(pace.wants_frame(due, signs), "the due moment drew nothing");
    pace.drew(due, false);
    // Once drawn, the same moment asks for nothing more.
    assert!(!pace.wants_frame(due + 10 * MS, signs));
}
