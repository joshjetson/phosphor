use super::*;

const BAR: i64 = 4 * PPQ;

fn tempo(tick: i64, bpm: f64, ramp: bool) -> TempoPoint {
    TempoPoint { tick, centibpm: (bpm * 100.0).round() as u32, ramp }
}

fn meter(tick: i64, num: u8, den: u8) -> MeterPoint {
    MeterPoint { tick, sig: Signature::new(num, den).unwrap() }
}

fn four_four() -> Vec<MeterPoint> {
    vec![meter(0, 4, 4)]
}

/// Feed `total` frames in `block`-sized pieces, the last one short.
fn feed(map: &TempoMap, total: u64, block: u64, rate: u32) -> (i64, u64) {
    let (mut pos, mut residual) = (0i64, 0u64);
    let mut fed = 0;
    while fed < total {
        let n = block.min(total - fed);
        (pos, residual) = map.advance(pos, residual, n, rate);
        fed += n;
    }
    (pos, residual)
}

// ── Tempo ──

/// A map with one tempo moves the playhead exactly as the transport always
/// has — the same numbers, block for block.
#[test]
fn one_tempo_advances_exactly_as_the_transport_does() {
    for bpm in [60.0, 120.0, 174.3] {
        let map = TempoMap::constant((bpm * 100.0) as u32);
        let transport = Transport::new(bpm);
        transport.play();
        let (mut pos, mut residual) = (0i64, 0u64);
        for block in [470u32, 64, 1024, 47, 512].iter().cycle().take(500) {
            transport.advance(*block, 44_100);
            (pos, residual) = map.advance(pos, residual, u64::from(*block), 44_100);
            assert_eq!(pos, transport.position_ticks(), "{bpm} bpm drifted from the transport");
        }
    }
}

/// A jump from 120 to 240 at bar 2: bar 1 takes two seconds, bar 2 one.
#[test]
fn a_jump_lands_on_the_tick_the_clock_says() {
    let map = TempoMap::new(vec![tempo(0, 120.0, false), tempo(BAR, 240.0, false)], four_four());
    for rate in [44_100u32, 48_000, 96_000] {
        for block in [64u64, 470, 512, 1024] {
            let (pos, _) = feed(&map, u64::from(rate) * 3, block, rate);
            assert_eq!(pos, 2 * BAR, "{rate} Hz, {block}-frame blocks");
        }
    }
    assert!((map.seconds_at(BAR) - 2.0).abs() < 1e-12);
    assert!((map.seconds_at(2 * BAR) - 3.0).abs() < 1e-12);
    assert_eq!(map.centibpm_at(BAR - 1), 12_000);
    assert_eq!(map.centibpm_at(BAR), 24_000);
}

/// However the frames are cut into blocks, the playhead ends on the same
/// tick with the same fraction — jumps and ramps alike. A render and the
/// live engine use different block sizes and must agree.
#[test]
fn block_size_never_changes_where_the_playhead_lands() {
    let map = TempoMap::new(
        vec![
            tempo(0, 97.31, false),
            tempo(BAR + 480, 174.3, true),
            tempo(3 * BAR, 61.0, false),
            tempo(3 * BAR + 120, 300.0, true),
            tempo(5 * BAR, 88.0, false),
        ],
        four_four(),
    );
    for rate in [44_100u32, 48_000] {
        let total = u64::from(rate) * 14 + 337;
        let whole = map.advance(0, 0, total, rate);
        for block in [1u64, 47, 64, 470, 512, 4096] {
            assert_eq!(feed(&map, total, block, rate), whole, "{block}-frame blocks at {rate} Hz");
        }
    }
}

/// A ramp played as its staircase takes, to well under a millisecond, the
/// time the ideal ramp takes: 60 to 120 over four beats is 4·ln 2 seconds.
#[test]
fn a_ramp_takes_the_time_the_ideal_ramp_takes() {
    let map = TempoMap::new(vec![tempo(0, 60.0, true), tempo(BAR, 120.0, false)], four_four());
    let ideal = 4.0 * std::f64::consts::LN_2;
    let got = map.seconds_at(BAR);
    assert!((got - ideal).abs() < 1e-3, "ramp took {got} s, the ideal ramp {ideal} s");
    // Halfway through, the tempo is halfway there.
    assert!((map.bpm_at(BAR / 2) - 90.0).abs() < 1.0, "{}", map.bpm_at(BAR / 2));
    assert_eq!(map.centibpm_at(BAR), 12_000);
}

/// The fewest frames that reach a tick — one fewer does not.
#[test]
fn frames_between_is_the_fewest_that_get_there() {
    let map = TempoMap::new(
        vec![tempo(0, 120.0, false), tempo(BAR, 133.0, true), tempo(3 * BAR, 90.5, false)],
        four_four(),
    );
    for (from, to) in [(0, BAR), (0, 4 * BAR + 7), (BAR / 3, 3 * BAR + 1), (2 * BAR, 2 * BAR + 1)] {
        let n = map.frames_between(from, to, 48_000);
        assert!(map.advance(from, 0, n, 48_000).0 >= to, "{from}..{to}: {n} frames fell short");
        assert!(map.advance(from, 0, n - 1, 48_000).0 < to, "{from}..{to}: {n} frames was not the fewest");
    }
    assert_eq!(map.frames_between(BAR, BAR, 48_000), 0);
    // One tempo: exactly the transport's own count.
    let plain = TempoMap::constant(12_000);
    let transport = Transport::new(120.0);
    assert_eq!(plain.frames_between(100, 9_999, 44_100), transport.frames_for_ticks(9_899, 44_100));
}

/// The carried fraction survives a step change: the fraction is of a tick,
/// not of a frame.
#[test]
fn the_residual_carries_across_a_change() {
    let map = TempoMap::new(vec![tempo(0, 120.0, false), tempo(1, 240.0, false)], four_four());
    // 22 frames at 120 bpm / 44.1 kHz is 0.958 of a tick: the playhead is
    // still on tick 0 with almost a whole tick carried.
    let (pos, residual) = map.advance(0, 0, 22, 44_100);
    assert_eq!(pos, 0);
    assert!(residual > 0);
    // One more frame crosses onto tick 1, where the tempo doubles.
    let (pos, _) = map.advance(pos, residual, 1, 44_100);
    assert_eq!(pos, 1);
}

// ── Building ──

/// Points out of order, two on one tick, one before the song and nothing on
/// tick 0: tidied into a map the lookups can trust.
#[test]
fn untidy_points_are_tidied() {
    let map = TempoMap::new(
        vec![tempo(2 * BAR, 90.0, false), tempo(-5, 80.0, false), tempo(BAR, 100.0, false), tempo(BAR, 110.0, false)],
        vec![meter(BAR, 3, 4)],
    );
    let ticks: Vec<_> = map.tempos().iter().map(|p| (p.tick, p.centibpm)).collect();
    assert_eq!(ticks, vec![(0, 11_000), (2 * BAR, 9_000)]);
    assert_eq!(map.meters()[0].tick, 0);
    assert_eq!(map.signature_at(0), Signature::new(3, 4).unwrap());

    let wild = TempoMap::new(vec![TempoPoint { tick: 0, centibpm: 5, ramp: false }], Vec::new());
    assert_eq!(wild.base_centibpm(), MIN_CENTIBPM);
    assert!(wild.is_plain());
}

// ── Bars ──

/// 4/4, then 3/4 from bar 2, then 7/8 from bar 4: every bar starts where it
/// should and every tick knows its bar.
#[test]
fn bars_follow_the_signatures() {
    let map = TempoMap::new(
        vec![tempo(0, 120.0, false)],
        vec![meter(0, 4, 4), meter(BAR, 3, 4), meter(BAR + 2 * 2880, 7, 8)],
    );
    let starts: Vec<_> = (0..6).map(|b| map.bar_start(b)).collect();
    assert_eq!(starts, vec![0, 3840, 6720, 9600, 12_960, 16_320]);
    for bar in -2..12 {
        let start = map.bar_start(bar);
        assert_eq!(map.bar_at(start), bar, "bar {bar} round trip");
        assert_eq!(map.bar_at(start + 1), bar);
        assert_eq!(map.bar_at_or_after(start), start);
        assert_eq!(map.bar_at_or_after(start + 1), map.bar_start(bar + 1));
        assert_eq!(map.next_bar_line(start), map.bar_start(bar + 1));
        assert_eq!(map.prev_bar_line(start), map.bar_start(bar - 1));
        assert_eq!(map.prev_bar_line(start + 1), start);
        assert!(map.is_bar_line(start) && !map.is_bar_line(start + 1));
    }
    let pos = map.position(9600 + 3 * 480 + 5);
    assert_eq!((pos.bar, pos.beat, pos.tick_in_beat), (3, 3, 5));
    assert_eq!(pos.sig.to_string(), "7/8");
}

/// A signature point that an earlier change left part-way into a bar cuts
/// that bar short and starts a fresh one; nothing moves.
#[test]
fn a_point_inside_a_bar_cuts_it_short() {
    let map = TempoMap::new(vec![tempo(0, 120.0, false)], vec![meter(0, 4, 4), meter(2 * BAR + 960, 7, 8)]);
    assert!(map.cuts_bar_short(1));
    assert!(!map.cuts_bar_short(0));
    assert_eq!(map.bar_start(2), 2 * BAR);
    assert_eq!(map.bar_start(3), 2 * BAR + 960, "the point starts bar 4");
    assert_eq!(map.bar_at(2 * BAR + 959), 2);
    let beat = map.beat_at(2 * BAR + 900);
    assert_eq!(beat.end, 2 * BAR + 960, "the short bar's beat stops at the point");
}

/// Quarter meters click every beat; eighth meters click their groups.
#[test]
fn the_click_follows_the_groups() {
    let mask = |num, den| Signature::new(num, den).unwrap().clicks();
    assert_eq!(mask(4, 4), 0b1111);
    assert_eq!(mask(3, 4), 0b111);
    assert_eq!(mask(6, 8), 0b1001);
    assert_eq!(mask(12, 8), 0b10_0100_1001);
    assert_eq!(mask(5, 8), 0b01001);
    assert_eq!(mask(7, 8), 0b0010101);
    assert_eq!(mask(8, 8), 0b0100_1001);
    assert_eq!(mask(11, 8), 0b001_0101_0101);
    assert_eq!(mask(2, 8), 0b1);
    assert_eq!(mask(32, 4), u32::MAX);

    let map = TempoMap::new(vec![tempo(0, 120.0, false)], vec![meter(0, 7, 8)]);
    let eighth = PPQ / 2;
    let clicks: Vec<_> = (0..7).map(|i| map.beat_at(i * eighth + 3).click).collect();
    use Accent::*;
    assert_eq!(clicks, vec![Some(Downbeat), None, Some(Beat), None, Some(Beat), None, None]);
    assert_eq!(map.beat_at(7 * eighth).click, Some(Downbeat), "bar 2 starts with the downbeat");
}

// ── Words ──

#[test]
fn typed_values_are_read_or_refused_in_words() {
    assert_eq!(Signature::parse(" 7/8 "), Ok(Signature { num: 7, den: 8 }));
    assert_eq!(Signature::parse("12 / 8"), Ok(Signature { num: 12, den: 8 }));
    for typed in ["3 4", "3-4", "3:4", " 3/4"] {
        assert_eq!(Signature::parse(typed), Ok(Signature { num: 3, den: 4 }), "{typed:?}");
    }
    for bad in ["7/9", "0/4", "33/4", "abc", "7", "/8", ""] {
        assert!(Signature::parse(bad).is_err(), "{bad:?} was accepted");
    }
    assert_eq!(parse_bpm("128"), Ok(12_800));
    assert_eq!(parse_bpm("128.5"), Ok(12_850));
    assert_eq!(parse_bpm("20"), Ok(2_000));
    assert_eq!(parse_bpm("999"), Ok(99_900));
    for bad in ["19.99", "1000", "fast", "", "NaN", "inf"] {
        assert!(parse_bpm(bad).is_err(), "{bad:?} was accepted");
    }
    assert_eq!(bpm_words(12_800), "128");
    assert_eq!(bpm_words(12_850), "128.5");
    assert_eq!(bpm_words(12_805), "128.05");
}

/// The clock and its inverse agree, through jumps and ramps.
#[test]
fn the_clock_reads_back_to_the_tick() {
    let map = TempoMap::new(
        vec![tempo(0, 120.0, false), tempo(BAR, 90.0, true), tempo(3 * BAR, 160.0, false)],
        four_four(),
    );
    for tick in [0, 1, 959, BAR, BAR + 777, 2 * BAR + 5, 3 * BAR, 9 * BAR + 3] {
        let back = map.tick_at_seconds(map.seconds_at(tick));
        assert!((back - tick).abs() <= 1, "{tick} read back as {back}");
    }
}

/// What a plugin is told: the bar it is in and that bar's signature, its
/// start in quarter notes, and the clock through the tempo changes.
#[test]
fn a_plugin_is_told_the_bar_the_signature_and_the_clock() {
    // Two bars of 4/4 at 120, then 7/8 at 60.
    let map = TempoMap::new(vec![tempo(0, 120.0, false), tempo(2 * BAR, 60.0, false)], vec![meter(0, 4, 4), meter(2 * BAR, 7, 8)]);
    let seven_eight = 7 * PPQ / 2;
    let tick = 2 * BAR + seven_eight + PPQ; // a beat into the second 7/8 bar
    let info = map.transport_at(tick, 60.0, true);
    assert_eq!((info.beats_per_bar, info.beat_unit), (7, 8));
    assert_eq!(info.bar, 3, "bars from zero: two of 4/4, one of 7/8, then this one");
    assert!((info.bar_beats - (2 * BAR + seven_eight) as f64 / PPQ as f64).abs() < 1e-9);
    assert!((info.seconds - (4.0 + 3.5 + 1.0)).abs() < 1e-6, "{}", info.seconds);
    assert!(info.playing && (info.tempo_bpm - 60.0).abs() < 1e-9);

    // A song of one tempo keeps its tempo in the transport, not the map.
    let plain = TempoMap::default().transport_at(4 * PPQ, 90.0, false);
    assert!((plain.seconds - 4.0 * 60.0 / 90.0).abs() < 1e-9);
    assert_eq!((plain.beats_per_bar, plain.beat_unit, plain.bar), (4, 4, 1));
}
