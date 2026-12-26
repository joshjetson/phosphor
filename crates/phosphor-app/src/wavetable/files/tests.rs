use super::*;

fn points(n: usize) -> Vec<f32> {
    (0..n).map(|i| (i as f32 * 0.013).sin()).collect()
}

/// The frame size is found by the rules in their order: the chunk, the
/// name, whole frames of 2048, a single cycle, and otherwise a question.
#[test]
fn frame_count_detection() {
    let frames = |c: Contents| match c {
        Contents::Frames { frame, smooth, points } => Some((frame, smooth, points.len() / frame)),
        Contents::AskFrameSize { .. } => None,
    };
    assert_eq!(frames(detect(points(4096), "x", Some("<!>1024 00000000"))), Some((1024, false, 4)));
    assert_eq!(frames(detect(points(4096), "pad-WT512", None)), Some((512, true, 8)));
    assert_eq!(frames(detect(points(2048 * 5), "x", None)), Some((2048, true, 5)));
    assert_eq!(frames(detect(points(600), "akwf", None)), Some((600, true, 1)));
    assert_eq!(frames(detect(points(4095), "x", None)), Some((4095, true, 1)));
    assert_eq!(frames(detect(points(6000), "x", None)), None, "6000 points were given a size");
    assert_eq!(frames(detect(points(4096 + 1), "x", None)), None);
}

/// A table written and read back plays the same: the file's frames are its
/// cycles point for point, and the table built from them matches the one
/// written to within float rounding, with the blend kept.
#[test]
fn serum_format_round_trips() {
    let source = build_table("src", &points(2048 * 3), 2048, false).unwrap();
    let bytes = table_bytes(&source);
    let wav = riff::read(&bytes).unwrap();
    assert_eq!(wav.samples, source.cycles(), "the file's frames are not the table's cycles");
    let Contents::Frames { points, frame, smooth } = detect(wav.samples, "src", wav.clm.as_deref()) else {
        panic!("the written file was not read as frames");
    };
    assert_eq!((frame, smooth), (2048, false));
    let back = build_table("src", &points, frame, smooth).unwrap();
    assert_eq!(back.frames(), 3);
    let worst = back.cycles().iter().zip(source.cycles()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(worst < 1e-5, "the round trip strays {worst}");
    // The same bytes always build the same table: what identity rests on.
    let again = build_table("src", &points, frame, smooth).unwrap();
    assert_eq!(again.id(), back.id());
}

/// A table keeps whole frames only, the first 256; less than a frame is no
/// table.
#[test]
fn whole_frames_and_no_more_than_256() {
    assert_eq!(build_table("x", &points(2048 * 2 + 100), 2048, true).unwrap().frames(), 2);
    assert_eq!(build_table("x", &points(8 * 300), 8, true).unwrap().frames(), 256);
    assert!(build_table("x", &points(100), 2048, true).is_none());
}
