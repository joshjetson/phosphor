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

/// A WAV header naming samples of no bits — which once read its audio in
/// chunks of nothing and panicked — or of a width this does not read, is
/// refused in words.
#[test]
fn a_wav_of_no_bits_is_refused() {
    let mut bytes = riff::write(&points(64), 64, true);
    let fmt = bytes.windows(4).position(|w| w == b"fmt ").unwrap();
    for bits in [0u16, 12, 64, 255] {
        bytes[fmt + 8 + 14..fmt + 8 + 16].copy_from_slice(&bits.to_le_bytes());
        let said = riff::read(&bytes).expect_err("a WAV of odd bits was read");
        assert!(said.contains(&format!("{bits}-bit")) && said.contains("save it as"), "{said}");
    }
}

/// A seeded run of numbers, the same every time.
fn noise(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

/// No input crashes a reader: every cut of a good WAV and `.wt`, each with
/// bytes overwritten at random, and pure garbage, read through the WAV and
/// `.wt` readers and — as files called `.wav`, `.wt` and `.mp3` — through
/// the whole import, give a table or words, never a panic.
#[test]
fn no_input_crashes_a_reader() {
    let wav = riff::write(&points(2048 * 2), 2048, true);
    let mut wt = b"vawt".to_vec();
    wt.extend_from_slice(&64u32.to_le_bytes());
    wt.extend_from_slice(&2u16.to_le_bytes());
    wt.extend_from_slice(&0u16.to_le_bytes());
    wt.extend(points(128).iter().flat_map(|p| p.to_le_bytes()));
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut inputs: Vec<Vec<u8>> = Vec::new();
    for good in [&wav, &wt] {
        for cut in (0..good.len()).step_by(7).chain([good.len()]) {
            let mut bytes = good[..cut].to_vec();
            inputs.push(bytes.clone());
            for _ in 0..3 {
                if !bytes.is_empty() {
                    let at = (noise(&mut seed) as usize) % bytes.len();
                    bytes[at] = noise(&mut seed) as u8;
                }
            }
            inputs.push(bytes);
        }
    }
    for len in [0usize, 1, 4, 12, 44, 300, 5000] {
        inputs.push((0..len).map(|_| noise(&mut seed) as u8).collect());
    }
    // Garbage that starts as each kind of file starts.
    for head in [&b"RIFF\xff\xff\xff\xffWAVE"[..], b"vawt\xff\xff\xff\xff\xff\xff\x00\x00", b"ID3\x04\x00", b"\xff\xfb\x90\x00"] {
        let mut bytes = head.to_vec();
        bytes.extend((0..400).map(|_| noise(&mut seed) as u8));
        inputs.push(bytes);
    }
    let dir = std::env::temp_dir().join(format!("phosphor-wt-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, bytes) in inputs.iter().enumerate() {
        let _ = riff::read(bytes);
        let _ = surge::read(bytes);
        // The whole import only for a sample of them: it builds tables.
        if i % 9 == 0 {
            for ext in ["wav", "wt", "mp3"] {
                let path = dir.join(format!("input{i}.{ext}"));
                std::fs::write(&path, bytes).unwrap();
                let _ = crate::wavetable::user::import(&path, None, 0, &crate::wavetable::user::Building::default());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
