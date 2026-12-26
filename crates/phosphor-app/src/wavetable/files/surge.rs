//! The `.wt` files some synths keep their tables in, read only: a twelve
//! byte header — `vawt`, the frame size (32 bits), the frame count (16) and
//! flags (16) — then every frame's points, 32-bit float, or 16-bit integer
//! where the flags say so.
//!
//! The integer points' scale (a full or a 15-bit range, by another flag)
//! does not matter here: every table is brought to one loudness when it is
//! built, so only the shape of the points is read.

/// The flag that says the points are 16-bit integers.
const INT16: u64 = 0x4;

/// A `.wt` file's points and its frame size.
///
/// # Errors
///
/// Words for a player when the bytes are not such a file, or are cut short.
pub fn read(bytes: &[u8]) -> Result<(Vec<f32>, usize), String> {
    if bytes.get(0..4) != Some(b"vawt") {
        return Err("not a .wt wavetable".into());
    }
    let word = |at: usize, len: usize| bytes.get(at..at + len).map(|s| s.iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b)));
    let size = word(4, 4).ok_or("the .wt header is short")? as usize;
    let count = word(8, 2).ok_or("the .wt header is short")? as usize;
    let flags = word(10, 2).ok_or("the .wt header is short")?;
    if size < 2 || count == 0 {
        return Err("the .wt file holds no frames".into());
    }
    let wide = if flags & INT16 != 0 { 2 } else { 4 };
    // The header's sizes multiplied checked: a nonsense header would
    // overflow on a 32-bit machine.
    let end = size.checked_mul(count).and_then(|n| n.checked_mul(wide)).and_then(|n| n.checked_add(12)).ok_or("the .wt header names an impossible size")?;
    let body = bytes.get(12..end).ok_or("the .wt file is cut short")?;
    let points = if wide == 2 {
        body.as_chunks::<2>().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32768.0).collect()
    } else {
        body.as_chunks::<4>().0.iter().map(|&b| f32::from_le_bytes(b)).collect()
    };
    Ok((points, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: u32, count: u16, flags: u16, body: &[u8]) -> Vec<u8> {
        let mut b = b"vawt".to_vec();
        b.extend_from_slice(&size.to_le_bytes());
        b.extend_from_slice(&count.to_le_bytes());
        b.extend_from_slice(&flags.to_le_bytes());
        b.extend_from_slice(body);
        b
    }

    /// Float and 16-bit files, with and without the loop flag, read as
    /// their points and frame size; a short or foreign file is refused.
    #[test]
    fn reads_wt_header_files() {
        let floats: Vec<u8> = (0..8).flat_map(|i| (i as f32 / 8.0).to_le_bytes()).collect();
        let (points, size) = read(&file(4, 2, 0x2, &floats)).unwrap();
        assert_eq!((points.len(), size), (8, 4));
        assert_eq!(points[3], 3.0 / 8.0);
        let ints: Vec<u8> = (0..4i16).flat_map(|i| (i * 8192).to_le_bytes()).collect();
        let (points, size) = read(&file(4, 1, INT16 as u16, &ints)).unwrap();
        assert_eq!((points, size), (vec![0.0, 0.25, 0.5, 0.75], 4));
        assert!(read(&file(4, 2, 0, &floats[..12])).is_err(), "a short file was read");
        assert!(read(b"RIFF....").is_err());
    }
}
